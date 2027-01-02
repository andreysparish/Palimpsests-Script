"""`pscript-pdf-text [--at-most <bytes>] <file.pdf> <text file>`: the text layer of a PDF.

It needs the `pypdf` library (`pip install "palimpsests-script[pdf]"`),
which takes the file apart; this program only bounds what it asks of it
and writes what comes back as text that is nothing but itself.

What is read: the text each page carries, page by page. A page that is a
picture of text carries none, and nothing here reads pictures. What a
page's text is may not be what a person sees on it: letters in the colour
of the page, off its edge, under a picture or too small to read are text
like any other, and the order of the text is the file's, not the eye's.
The text says so.

A file that asks for a password is not read. A page that cannot be read
is said to be so, and the others are still read. Pages are read until
the text is full, or until the file has taken `SECONDS_AT_MOST` to read:
the rest are counted and not opened.
"""

from __future__ import annotations

import logging
import time
from pathlib import Path

from ._text import CannotConvert, Text, run

# The most pages a file may have, and how long pages go on being opened.
PAGES_AT_MOST = 100_000
SECONDS_AT_MOST = 45


def convert(source: Path, at_most: int) -> str:
    try:
        from pypdf import PdfReader
    except ImportError:
        raise CannotConvert('the pypdf library is not installed: pip install "palimpsests-script[pdf]"') from None
    size = source.stat().st_size
    # What the library has to say of a file is the file's words as much as its own: not printed.
    logging.getLogger("pypdf").setLevel(logging.CRITICAL)
    began = time.monotonic()
    try:
        reader = PdfReader(source, strict=False)
        # A file that is locked with no password opens without one.
        if reader.is_encrypted and not reader.decrypt(""):
            raise CannotConvert("the file asks for a password: not read")
        pages = len(reader.pages)
    except (CannotConvert, MemoryError, RecursionError):
        raise
    except Exception as error:
        # Whatever the library made of a file that is not as a PDF is to be.
        raise CannotConvert(f"not a PDF that can be read ({type(error).__name__})") from None
    if pages > PAGES_AT_MOST:
        raise CannotConvert("a file of more pages than any document has")
    head = [
        "# Document",
        "",
        f"The text layer of a PDF of {size} byte(s), {pages} page(s). A line that begins with `[` is not the "
        "document's: it says where a page begins. Only the text layer is read: a page that is a picture of text "
        "has none. In it like any other text, and in the file's order: what cannot be seen on the page for its "
        "colour or size, off its edge, or under a picture.",
    ]
    text = Text(at_most, head)
    unread = without = opened = 0
    late = False
    for number in range(pages):
        if text.full:
            break
        if time.monotonic() - began > SECONDS_AT_MOST:
            late = True
            break
        opened += 1
        try:
            found = reader.pages[number].extract_text() or ""
        except (MemoryError, RecursionError):
            raise
        except Exception:
            # Whatever the library made of a page that is not as a page is to be: that page is not read.
            text.mark(f"page {number + 1}: could NOT be read")
            unread += 1
            continue
        if not found.strip():
            text.mark(f"page {number + 1}: no text on it")
            without += 1
            continue
        text.mark(f"page {number + 1}")
        text.add(found.replace("\r\n", "\n").replace("\r", "\n").rstrip("\n"))
    said = f"{opened} of {pages} page(s) opened"
    if late:
        said += f": the rest were NOT, the file having taken more than {SECONDS_AT_MOST} seconds to read"
    if unread:
        said += f"; {unread} could NOT be read"
    if without:
        said += f"; {without} carry no text"
    return text.end(f"{said}.")


def main(argv: list[str] | None = None) -> int:
    return run(argv, "pscript-pdf-text", convert)


if __name__ == "__main__":
    raise SystemExit(main())
