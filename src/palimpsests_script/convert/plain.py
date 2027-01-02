"""`pscript-plain-text [--at-most <bytes>] <file> <text file>`: a text file as text that is nothing but itself.

A file of text is given to a model as it is only if nothing in it can be
taken for anything but its letters. So it goes the way any document
does: read as UTF-8, a line to a line, in a fenced block, with all that
is not a letter, a digit, a space or a listed mark written out. What is
not UTF-8 in it is shown as the mark for that, and counted. A file that
begins as UTF-16 does is read as that.
"""

from __future__ import annotations

import codecs
import re
from pathlib import Path

from ._text import Text, run

_ENDS = re.compile(r"\r\n|\r|\n")
# No more of a line than this is held: it is far more than a line of the text is.
HELD_AT_MOST = 1 << 20


def convert(source: Path, at_most: int) -> str:
    size = source.stat().st_size
    head = [
        "# Document",
        "",
        f"A text file of {size} byte(s), a line to a line. Letters that are printed as nothing, and the like, "
        "are written out with a backslash.",
    ]
    text = Text(at_most, head)
    with source.open("rb") as file:
        begins = file.read(2)
    encoding = "utf-16" if begins in (b"\xff\xfe", b"\xfe\xff") else "utf-8"
    decoder = codecs.getincrementaldecoder(encoding)(errors="replace")
    lines = odd = 0
    held = ""
    begun = False  # whether the beginning of the line being read, too long to hold, is in the text already
    with source.open("rb") as file:
        while True:
            chunk = file.read(1 << 16)
            decoded = decoder.decode(chunk, final=not chunk)
            odd += decoded.count("\ufffd")
            held += decoded
            # A line ends in any of the three ways lines end; what may be the first half of the two-letter
            # way waits for the next read.
            waits = "\r" if chunk and held.endswith("\r") else ""
            # Every whole line that is there; the last, which may go on, is kept for the next read.
            *whole, held = _ENDS.split(held[: len(held) - len(waits)])
            held += waits
            for one in whole:
                lines += 1
                # The end of a line whose beginning is in the text already is passed over.
                if not begun:
                    text.add(one)
                begun = False
            if len(held) > HELD_AT_MOST:
                # Its beginning is in the text, cut; the rest of it is passed over.
                if not begun:
                    text.add(held)
                held, begun = "", True
            if not chunk:
                break
    if held or begun:
        lines += 1
    if held and not begun:
        text.add(held)
    said = f"{lines} line(s)."
    if odd:
        said += f" {odd} place(s) in it are not text as it is read here ({encoding}): shown as \\ufffd."
    return text.end(said)


def main(argv: list[str] | None = None) -> int:
    return run(argv, "pscript-plain-text", convert)


if __name__ == "__main__":
    raise SystemExit(main())
