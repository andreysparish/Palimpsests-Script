"""The text a converter writes, and the program around it.

What a document holds was written by whoever wrote the document, and it
is read by a model. So the text is made to be nothing but itself:

- only letters, digits, a space, the marks listed here and the marks
  that are written over or under a letter are written as they are;
  everything else as JSON writes it, with a backslash. Not as they are:
  the backslash itself, so that what a backslash begins is always the
  converter's; the mark a fenced block is closed with; and letters that
  are printed as nothing;
- the document's own text stands in one fenced block, a line of it to a
  line; a line whose first mark is `[` has that mark written with a
  backslash, so that a line beginning with `[` is the converter's own
  (where a page begins, what was left out);
- what is not read is said before the document's lines, where whoever
  reads only the beginning reads it; what was counted, after them;
- the whole is never longer than it was asked to be, and says what it
  left out.

A converter ends with 0 when it wrote the text, with 1 when it could not
(and says why on standard error, in a line), with 2 when it was not
called as it is to be. It writes a new file and never over one.
"""

from __future__ import annotations

import contextlib
import re
import sys
import unicodedata
from collections.abc import Callable, Iterable
from pathlib import Path

from ..model import is_unseen

# The most text written unless asked otherwise, the most that can be asked for, and the least.
AT_MOST = 1 << 20
LARGEST = 1 << 26
LEAST = 4_000
# No line of a document is longer in the text than this: the rest of it is said to be cut.
LINE_AT_MOST = 8_000
# Room kept for the lines after the document's own: what was left out, and what was not read.
ROOM_AFTER = 1_000

_BLANK = frozenset("\u115f\u1160\u3164\uffa0")
# Marks written with a letter that are not seen and choose nothing a reader would know of.
_UNSEEN_MARKS = (
    (0x34F, 0x34F),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x2D7F, 0x2D7F),
    (0xFE00, 0xFE0F),
    (0x1107F, 0x1107F),
    (0x13430, 0x13455),
    (0x16FE4, 0x16FE4),
    (0x1BC9D, 0x1BC9E),
    (0xE0100, 0xE01EF),
)
_MARKS = (
    (0xA1, 0xAC),
    (0xAE, 0xBF),
    (0xD7, 0xD7),
    (0xF7, 0xF7),
    (0x2010, 0x2027),
    (0x2030, 0x205E),
    (0x2116, 0x2116),
    (0x20A0, 0x20BF),
    (0x2190, 0x21FF),
    (0x2200, 0x22FF),
    (0x3001, 0x303D),
)


_CUT = "... [more of this line, cut]"
# The beginning of what a backslash writes, at the end of a text, without its end.
_BROKEN = re.compile(r"\\(u[0-9a-f]{0,3})?\Z")


class CannotConvert(Exception):
    """The file is not one this converter makes text of; why, in a line."""


class TooLong(CannotConvert):
    """More of it than is read."""


def plain(c: str) -> bool:
    """Whether a character is written as itself. The list says what passes; what is not on it does not."""
    if c in "`\\" or c in _BLANK or is_unseen(c):
        return False
    code = ord(c)
    if c == " " or 0x21 <= code <= 0x7E or c.isalnum() or any(first <= code <= last for first, last in _MARKS):
        return True
    # What is written over or under a letter and makes it another: without it many scripts cannot be read.
    marks = unicodedata.category(c) in ("Mn", "Mc")
    return marks and not any(first <= code <= last for first, last in _UNSEEN_MARKS)


def printed(text: str) -> str:
    """What is not written as itself, written the way JSON writes it."""
    out = []
    for c in text:
        if plain(c):
            out.append(c)
        else:
            units = c.encode("utf-16-le", errors="surrogatepass")
            out.extend(f"\\u{int.from_bytes(units[at : at + 2], 'little'):04x}" for at in range(0, len(units), 2))
    return "".join(out)


def line(text: str) -> str:
    """One line of a document as it stands in the text: printed, not the converter's own, and not too long."""
    # No more of it is printed than can be kept: what is printed is never shorter than what it is printed from.
    said = printed(text[:LINE_AT_MOST].replace("\t", " "))
    # The first mark of it that is not a blank, nor written over one.
    at = next((at for at, c in enumerate(said) if c != " " and unicodedata.category(c) not in ("Mn", "Mc")), len(said))
    if said[at : at + 1] == "[":
        said = said[:at] + "\\u005b" + said[at + 1 :]
    if len(text) > LINE_AT_MOST or len(said) > LINE_AT_MOST:
        # Not in the middle of what a backslash begins.
        said = _BROKEN.sub("", said[:LINE_AT_MOST]) + _CUT
    return said


# Marks that part cells, or look as the one that does.
_BARS = frozenset("|\u00a6\u01c0\u01c1\u1175\u2016\u205e\u2223\u2224\u2225\u2226\u22ee\u3163\u4e28\uffdc")
# What the converter says of a cell in the cell's place begins with a backslash, as nothing a cell holds can.
CELL_CUT = " \\(cut)"


def _written(c: str) -> str:
    """A character written the way JSON writes it, whatever it is."""
    units = c.encode("utf-16-le", errors="surrogatepass")
    return "".join(f"\\u{int.from_bytes(units[at : at + 2], 'little'):04x}" for at in range(0, len(units), 2))


def cell(text: str, at_most: int = 2_000) -> str:
    """What a cell of a table holds, as it stands in a row: printed, with no end of line in it and
    no mark that parts cells or looks as if it did, so that what a cell says cannot be taken for a
    second cell; and not beginning with a mark that is written over the letter before it."""
    words = " ".join(text[: 2 * at_most].split())
    cut = len(text) > 2 * at_most or len(words) > at_most
    out = []
    for at, c in enumerate(words[:at_most]):
        # A mark written over what is before it, where that is the cell's beginning or a blank: it would
        # be drawn over what is not the cell's, or make of a blank what parts cells.
        over = unicodedata.category(c) in ("Mn", "Mc", "Me") and (at == 0 or words[at - 1] == " ")
        if c in _BARS or over:
            out.append(_written(c))
        else:
            out.append(printed(c))
    return "".join(out) + (CELL_CUT if cut else "")


class Text:
    """A text being written, of at most so many bytes: what it is of, then lines, then what was left out."""

    def __init__(self, at_most: int, head: Iterable[str]) -> None:
        self._at_most = at_most
        self._lines = [*head, "", "```text"]
        self._size = sum(len(one.encode()) + 1 for one in self._lines)
        self.left_out = 0  # lines of the document that are not in the text
        self.full = False

    def _add(self, said: str) -> None:
        size = len(said.encode()) + 1
        room = self._at_most - ROOM_AFTER - self._size
        if not self.full and size > room > 2 * len(_CUT):
            # The last line there is room for: as much of it as there is room for, and no line after it.
            kept = said.encode()[: room - len(_CUT) - 1].decode(errors="ignore")
            said = _BROKEN.sub("", kept) + _CUT
            size = len(said.encode()) + 1
            self._lines.append(said)
            self._size += size
            self.full = True
            return
        if self.full or size > room:
            self.full = True
            self.left_out += 1
            return
        self._lines.append(said)
        self._size += size

    def add(self, text: str) -> None:
        """A stretch of the document's own text: each line of it a line. Its lines end with a line feed."""
        for one in text.split("\n"):
            # Once it is full the rest is only counted.
            self._add("" if self.full else line(one))

    def row(self, cells: Iterable[str]) -> None:
        """A row of a table: its cells, each as `cell` wrote it, apart by ` | `. One line, cut if too long."""
        said = " | ".join(cells)
        if len(said) > LINE_AT_MOST:
            said = _BROKEN.sub("", said[:LINE_AT_MOST]) + _CUT
        self._add("" if self.full else said)

    def mark(self, said: str) -> None:
        """A line of the converter's own, among the document's: it begins with `[`."""
        self._add(f"[{printed(said)}]")

    def end(self, note: str) -> str:
        """The whole text, with what is to be said after the document's own lines."""
        last = ["```"]
        if self.left_out:
            last += ["", f"{self.left_out} line(s) more of the document are NOT shown: the text came to its limit."]
        last += ["", note]
        text = "\n".join([*self._lines, *last]) + "\n"
        # A limit below what the lines before the document's take: cut to it all the same.
        return text.encode()[: self._at_most].decode(errors="ignore")


def run(argv: list[str] | None, program: str, convert: Callable[[Path, int], str]) -> int:
    """A converter as a program: `<program> [--at-most <bytes>] <file> <text file>`."""
    args = list(sys.argv[1:] if argv is None else argv)
    at_most: int | None = AT_MOST
    if "--at-most" in args:
        at = args.index("--at-most")
        given = args[at + 1] if at + 1 < len(args) else ""
        short = given.isascii() and given.isdigit() and len(given) <= 12
        at_most = int(given) if short and LEAST <= int(given) <= LARGEST else None
        del args[at : at + 2]
    if at_most is None or len(args) != 2:
        print(f"usage: {program} [--at-most <{LEAST}..{LARGEST}>] <file> <text file>", file=sys.stderr)
        return 2
    source, made = Path(args[0]), Path(args[1])
    try:
        text = convert(source, at_most)
    except CannotConvert as error:
        print(f"{program}: {printed(str(error))[:500]}", file=sys.stderr)
        return 1
    except OSError as error:
        print(f"{program}: cannot read the file: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    except (MemoryError, RecursionError):
        print(f"{program}: the file asks for more than there is", file=sys.stderr)
        return 1
    except Exception as error:
        # Whatever taking the file apart came to: it is not said in the file's own words.
        print(f"{program}: the file cannot be read ({type(error).__name__})", file=sys.stderr)
        return 1
    try:
        # A new file, and never over one.
        file = made.open("x", encoding="utf-8", newline="\n")
    except OSError as error:
        print(f"{program}: cannot write the text: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    try:
        with file:
            file.write(text)
    except OSError as error:
        # Not the half of it: the file this made is taken away again.
        with contextlib.suppress(OSError):
            made.unlink()
        print(f"{program}: cannot write the text: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    return 0
