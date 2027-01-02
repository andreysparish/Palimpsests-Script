"""`pscript-docx-text [--at-most <bytes>] <file.docx> <text file>`: a Word document as text.

What is read: the document's main part, the one the file itself names as
its document, paragraph by paragraph, with the rows of its tables. What
is not, and is said in the text: text a run marks as hidden, which is
counted; text a tracked change took out or moved away; the code of a
field, as against what it shows; headers, footers, notes, comments,
pictures, and how anything looks. What a file says twice, once for
programs that can show it one way and once for those that cannot, is
read both times: which a person is shown depends on their program, and
the model is not to be shown less. What is in the text
may still not be what a person sees on the page: text hidden by a style
and not by its own run, letters in the colour of the page, or too small
to read, are text like any other.

The file is a ZIP archive with XML in it. Two parts of it are opened: the
one that says which part the document is, and that part. Each must be
stored or deflated, as Word writes them: other ways of packing are
refused, since some are unpacked whole before any of it can be counted.
No more of the document's part is read than `PART_AT_MOST` bytes, as it
comes. A part with a document type declaration in it is refused: that is
where XML can be made to grow without end, or to name other files.
"""

from __future__ import annotations

import zipfile
import zlib
from pathlib import Path
from xml.parsers import expat  # nosec B406: a document type declaration ends the reading, see `_parse`

from ._text import CannotConvert, Text, TooLong, run

# The part that says which part is the document, and the most of it that is read.
RELS = "_rels/.rels"
RELS_AT_MOST = 1 << 20
# The most of the document's part that is read, as it is after unpacking.
PART_AT_MOST = 64 << 20
# The most entries an archive may list, and the deepest its XML may go.
ENTRIES_AT_MOST = 10_000
DEPTH_AT_MOST = 256
# No more of a paragraph than this is held: it is far more than a line of the text is.
HELD_AT_MOST = 1 << 20

# The two names the same elements have: as Word writes them, and as the standard's strict form does.
WORDS = frozenset(
    (
        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
        "http://purl.oclc.org/ooxml/wordprocessingml/main",
    )
)
MATHS = frozenset(
    (
        "http://schemas.openxmlformats.org/officeDocument/2006/math",
        "http://purl.oclc.org/ooxml/officeDocument/math",
    )
)
DOCUMENT = (
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument",
)
# What is inside these is not the document's text as it stands: taken out, moved away, or what was before a change.
PASSED_OVER = frozenset(("del", "moveFrom", "rPrChange", "pPrChange"))
RELATIONSHIP = "http://schemas.openxmlformats.org/package/2006/relationships Relationship"


class _Reader:
    """The document's part, taken as it comes: paragraphs and rows of tables into the text.

    Where the parts of a document stand in each other is counted the same
    way going in and coming out, whatever is hidden: only whether text is
    kept depends on that. So nothing a file does to one count can put the
    others out.
    """

    def __init__(self, text: Text) -> None:
        self.text = text
        self.paragraphs = 0
        self.tables = 0
        self.hidden = 0  # runs of text marked as not to be shown
        self._path: list[tuple[bool, str]] = []  # what this is inside of: whether a word's or a formula's, and its name
        self._held: list[str] = []  # the line being read
        self._size = 0
        self._given = False  # whether the beginning of it, too long to hold, is in the text already
        self._in_text = 0  # how deep in `w:t` or `m:t`
        self._runs: list[bool] = []  # the runs this is inside of, and whether each is hidden
        self._fields: list[bool] = []  # the fields this is inside of, and whether each is still at its code
        self._passed_over = 0  # how deep in what is not the text as it stands
        self._open = 0  # how deep in paragraphs
        self._cells = 0  # how deep in cells of tables

    def _shown(self) -> bool:
        """Whether text that stands here is the document's as a person is shown it."""
        # Hidden is what the run it stands in says of itself. A run within a hidden run is shown or not by
        # its own word: programs differ on it, and a model is not to be shown less than a person may be.
        hidden = bool(self._runs) and self._runs[-1]
        return self._open > 0 and not (self._passed_over or hidden or any(self._fields))

    def start(self, name: str, attrs: dict[str, str]) -> None:
        space, _, local = name.rpartition(" ")
        if not self._path and (space not in WORDS or local != "document"):
            raise CannotConvert("not a Word document: what it names as its document is not one")
        if len(self._path) >= DEPTH_AT_MOST:
            raise CannotConvert("its XML goes deeper than any document's")
        words = space in WORDS
        self._path.append((words or space in MATHS, local))
        if not words:
            if space in MATHS and local == "r":
                self._runs.append(False)
            elif space in MATHS and local == "t":
                self._in_text += 1
            return
        if local in PASSED_OVER:
            self._passed_over += 1
        elif local == "r":
            self._runs.append(False)
        elif local == "t":
            self._in_text += 1
        elif local == "p":
            # A paragraph within a paragraph (a box of text) begins a line of its own.
            if self._held and not self._cells:
                self._flush()
            self._open += 1
        elif local == "tbl":
            # A table within a paragraph (in a box of text) begins a line of its own.
            if self._held and not self._cells:
                self._flush()
            self.tables += self._cells == 0
        elif local == "tc":
            self._cells += 1
        elif local == "vanish":
            self._vanish(attrs)
        elif local == "fldChar":
            kind = next((value for key, value in attrs.items() if key.endswith(" fldCharType")), "")
            if kind == "begin":
                self._fields.append(True)
            elif kind == "separate" and self._fields:
                self._fields[-1] = False
            elif kind == "end" and self._fields:
                self._fields.pop()
        elif not self._shown():
            return
        elif local in ("br", "cr"):
            self._break()
        elif local == "tab":
            self._keep(" ")
        elif local == "noBreakHyphen":
            self._keep("-")
        elif local == "sym":
            # A letter of a font of signs: which, cannot be said here.
            self._keep("\ufffd")

    def _vanish(self, attrs: dict[str, str]) -> None:
        """A mark that text is hidden: a run's own only, as the run stands now."""
        # Straight in the properties that are straight in a run: not a paragraph's end, a box's, or a style's.
        own = len(self._path) >= 3 and self._path[-2] == (True, "rPr") and self._path[-3] == (True, "r")
        if not own:
            return
        value = next((value for key, value in attrs.items() if key.endswith(" val")), "true")
        # Hidden, unless it is said not to be.
        if value.lower() not in ("false", "0", "off"):
            self.hidden += not self._runs[-1]
            self._runs[-1] = True

    def end(self, name: str) -> None:
        _, local = self._path.pop()
        space = name.rpartition(" ")[0]
        if space not in WORDS:
            if space in MATHS and local == "r":
                self._runs.pop()
            elif space in MATHS and local == "t":
                self._in_text -= 1
            return
        if local in PASSED_OVER:
            self._passed_over -= 1
        elif local == "r":
            self._runs.pop()
        elif local == "t":
            self._in_text -= 1
        elif local == "p":
            self._open -= 1
            self.paragraphs += 1
            if self._cells:
                # Within a cell the paragraphs are parts of one row.
                self._keep(" ")
            else:
                self._flush()
        elif local == "tc":
            self._cells -= 1
            if self._held and self._held[-1] == " ":
                self._held.pop()
                self._size -= 1
            self._keep(" | ")
        elif local == "tr" and self._cells == 0:
            self._flush()

    def data(self, text: str) -> None:
        if self._in_text and self._shown():
            # An end of line within the letters is a blank, as it is on the page.
            self._keep(text.replace("\r\n", " ").replace("\n", " ").replace("\r", " "))

    def _break(self) -> None:
        """A line broken within a paragraph: a line of the text ends, but a row stays a line."""
        if self._cells:
            self._keep(" ")
        else:
            self._flush(more=True)

    def _keep(self, text: str) -> None:
        if self._given:
            # More of a line whose beginning was longer than a line of the text is.
            return
        if self.text.full:
            # Nothing more is kept: what is left is only counted, a line for each paragraph or row.
            self._held, self._size = ["x"], 1
            return
        if text.isspace() and (not self._held or self._held[-1].isspace()):
            # Blanks after blanks, or before anything: not held, however many.
            return
        self._held.append(text)
        self._size += len(text)
        if self._size > HELD_AT_MOST:
            self._flush()
            self._given = True

    def _flush(self, more: bool = False) -> None:
        """What is held becomes a line. `more`: the paragraph goes on after it."""
        held = "".join(self._held).rstrip(" |")
        # A paragraph with nothing in it is no line.
        if held.strip() and not self._given:
            self.text.add(held)
        self._held, self._size = [], 0
        self._given = False

    def finish(self) -> None:
        """At the document's end: nothing that was held is left unsaid."""
        self._flush()


def _refuse(*_: object) -> None:
    raise CannotConvert("its XML has a document type declaration: not read")


def _parse(
    archive: zipfile.ZipFile,
    name: str,
    at_most: int,
    start,
    end=None,
    data=None,
    kind: str = "a Word document",
    which: str | None = None,
) -> int:
    """Read one part of the archive as XML, as it comes, and no more of it than so many bytes.

    `kind`: what the file is to be, for what is said when it is not. `which`: what the part is to the
    file. How many bytes of it were read is handed back.
    """
    # There once, under that very name: which of two a program would show is not to be guessed.
    found = [info for info in archive.infolist() if info.filename == name]
    if len(found) != 1:
        if which is None:
            which = "what names its document" if name == RELS else "the part it names as its document"
        raise CannotConvert(f"not {kind}: {which} is not there, or is there twice")
    info = found[0]
    if info.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
        raise CannotConvert(f"a part of it is packed in a way the parts of {kind} are not: not read")
    parser = expat.ParserCreate(namespace_separator=" ")
    parser.buffer_text = True
    parser.StartElementHandler = start
    if end is not None:
        parser.EndElementHandler = end
    if data is not None:
        parser.CharacterDataHandler = data
    parser.StartDoctypeDeclHandler = _refuse
    parser.EntityDeclHandler = _refuse
    read = 0
    with archive.open(info) as part:
        while chunk := part.read(1 << 16):
            read += len(chunk)
            if read > at_most:
                raise TooLong(f"a part of it is more than {at_most} bytes unpacked")
            parser.Parse(chunk, False)
        parser.Parse(b"", True)
    return read


def _main_part(archive: zipfile.ZipFile, kind: str = "a Word document") -> str:
    """The part the file names as its document: what a program that shows the file shows."""
    found: list[str] = []

    def start(name: str, attrs: dict[str, str]) -> None:
        if name == RELATIONSHIP and attrs.get("Type") in DOCUMENT:
            if attrs.get("TargetMode", "").lower() == "external":
                raise CannotConvert("its document is said to be somewhere else: not read")
            found.append(attrs.get("Target", ""))

    _parse(archive, RELS, RELS_AT_MOST, start, kind=kind)
    if len(found) != 1 or not found[0]:
        raise CannotConvert(f"not {kind}: it does not name one part as its document")
    # Named from the top of the archive, with or without the stroke; nothing that climbs out of it.
    parts = [part for part in found[0].split("/") if part not in ("", ".")]
    if ".." in parts or "\\" in found[0]:
        raise CannotConvert(f"not {kind}: its document is named as no part is")
    return "/".join(parts)


def convert(source: Path, at_most: int) -> str:
    size = source.stat().st_size
    head = [
        "# Document",
        "",
        f"The text of a Word document (.docx) of {size} byte(s), a paragraph or a row of a table to a line. "
        "Not in it: text marked as hidden (counted at the end), what a tracked change took out, headers, footers, "
        "notes, comments, pictures, and how anything looks. In it like any other text: what cannot be seen on the "
        "page for its colour or size, or is hidden by a style. What the file says twice, for programs of two "
        "kinds, is here twice.",
    ]
    reader = _Reader(Text(at_most, head))
    try:
        with zipfile.ZipFile(source) as archive:
            if len(archive.infolist()) > ENTRIES_AT_MOST:
                raise CannotConvert("an archive of more entries than any document has")
            _parse(archive, _main_part(archive), PART_AT_MOST, reader.start, reader.end, reader.data)
        reader.finish()
    except expat.ExpatError as error:
        raise CannotConvert(f"not a Word document: its XML cannot be read (line {error.lineno})") from None
    except (zipfile.BadZipFile, zipfile.LargeZipFile, zlib.error, EOFError) as error:
        raise CannotConvert(f"not a Word document: its archive cannot be read ({type(error).__name__})") from None
    except (NotImplementedError, RuntimeError, ValueError, LookupError) as error:
        # A part that asks for a password, an encoding Python does not read, a name that is no name: whatever
        # it says of itself is the file's words, and is not said again here.
        raise CannotConvert(f"not a Word document that can be read ({type(error).__name__})") from None
    said = f"{reader.paragraphs} paragraph(s), {reader.tables} table(s)."
    if reader.hidden:
        said += f" {reader.hidden} run(s) of text are marked as hidden in the document: NOT shown."
    return reader.text.end(said)


def main(argv: list[str] | None = None) -> int:
    return run(argv, "pscript-docx-text", convert)


if __name__ == "__main__":
    raise SystemExit(main())
