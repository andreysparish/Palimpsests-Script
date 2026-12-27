"""Putting a document into a collection of what a run keeps to be read.

A run reads the texts of a collection when it begins: files ending in
`.txt` or `.md`, in UTF-8 (see `kernel/src/shelf.rs`). A document of
another kind is made a text first. This does it with the converters a
run uses for files that come in (`convert`), and writes the text into
the collection's directory under the document's name with `.txt` after
it: `rules.pdf` becomes `rules.pdf.txt`. A text is put there as it is, if
it is UTF-8; one that is not is refused, for a run would find no word
in it. An ending is written small (`NOTES.TXT` becomes `NOTES.txt`):
a run reads no other.

Nothing is written through a link: not a collection that is one, not a
text that is one, and the file a text is written into before it takes
its place is new, under a name nobody could have put there first.

It is an operator's tool, run by hand before a run, and not confined:
the converters read no more than they are let, and take a document apart
without acting on what it says, but whoever runs this trusts them with
the document as far as that goes. What the text then says to a model is
another matter, and the rule for the collection says what one who was
shown it carries.
"""

from __future__ import annotations

import hashlib
import os
import secrets
from collections.abc import Callable
from pathlib import Path

from .convert import docx, pdf, xlsx
from .convert._text import CannotConvert, printed
from .errors import ScriptError
from .model import is_file_name
from .policy import is_collection

# The most of a text a run reads, in bytes, and the most a converter is let write.
TEXT_AT_MOST = 16 << 20
_CONVERTED_AT_MOST = 8_000_000

_CONVERTERS: dict[str, Callable[[Path, int], str]] = {
    ".pdf": pdf.convert,
    ".docx": docx.convert,
    ".xlsx": xlsx.convert,
}
_AS_THEY_ARE = (".txt", ".md")


def kinds() -> list[str]:
    """The endings of the documents that can be put into a collection."""
    return sorted([*_CONVERTERS, *_AS_THEY_ARE])


def _text_of(source: Path) -> bytes:
    """The text a document is put into a collection as, in UTF-8."""
    ending = source.suffix.lower()
    shown = printed(str(source))
    try:
        if ending in _AS_THEY_ARE:
            with source.open("rb") as file:
                raw = file.read(TEXT_AT_MOST + 1)
            if len(raw) > TEXT_AT_MOST:
                raise ScriptError(f"{shown}: more than a run reads of one text ({TEXT_AT_MOST >> 20} MiB)")
            try:
                raw.decode("utf-8")
            except UnicodeDecodeError:
                raise ScriptError(
                    f"{shown}: not text in UTF-8, and a run would find no word in it: save it as UTF-8 first"
                ) from None
            return raw
        if ending not in _CONVERTERS:
            raise ScriptError(f"{shown}: not a kind of document this makes a text of ({', '.join(kinds())})")
        return _CONVERTERS[ending](source, _CONVERTED_AT_MOST).encode("utf-8")
    except CannotConvert as error:
        raise ScriptError(f"{shown}: {error}") from error
    except OSError as error:
        raise ScriptError(f"{shown}: cannot be read: {error.strerror or error}") from error
    except (MemoryError, RecursionError) as error:
        raise ScriptError(f"{shown}: the document asks for more than there is") from error
    except ScriptError:
        raise
    except Exception as error:  # a converter that fails in a way of its own is no reason to end badly
        raise ScriptError(f"{shown}: cannot be made a text ({type(error).__name__})") from error


def name_of(source: Path) -> str:
    """The name a document has in a collection: its own, the ending small, with `.txt` after what is made a text."""
    ending = source.suffix.lower()
    if ending in _AS_THEY_ARE:
        return source.name[: len(source.name) - len(ending)] + ending
    return f"{source.name}.txt"


def said_of(source: Path, text: bytes) -> str:
    """What a converter said of the text it made, in its last line; nothing of a text put as it is."""
    if source.suffix.lower() in _AS_THEY_ARE:
        return ""
    lines = text.decode("utf-8").rstrip().splitlines()
    return lines[-1].strip() if lines else ""


def _write(collection: Path, made: Path, text: bytes) -> None:
    """Written whole or not at all: a run that begins meanwhile reads the old text or the new."""
    # A new file under a name not known before: nothing that was put there is written through.
    partial = collection / f".{secrets.token_hex(8)}.writing"
    file = os.open(partial, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0), 0o644)
    try:
        with os.fdopen(file, "wb") as out:
            out.write(text)
        os.replace(partial, made)
    except BaseException:
        partial.unlink(missing_ok=True)
        raise


def add(collection: Path, source: Path, replace: bool = False) -> tuple[Path, str, bool, str]:
    """Put a document into a collection as a text.

    Gives the file, its digest, whether it was new, and what the converter said of it. The
    collection is a directory named as a collection is; it is made if it is not there. A text
    of the same name is left as it is if it says the same, and otherwise replaced only when told to.
    """
    if not is_collection(collection.name):
        raise ScriptError(
            f"{printed(str(collection))}: a collection is a directory named with 1 to 64 of a-z, 0-9 and . _ -, "
            "beginning and ending with a letter or a digit"
        )
    if collection.is_symlink() or (collection.exists() and not collection.is_dir()):
        raise ScriptError(f"{collection}: a collection is a directory of its own, and this is not one")
    if not source.is_file():
        raise ScriptError(f"{printed(str(source))}: not a file")
    name = name_of(source)
    if not is_file_name(name):
        raise ScriptError(f"{printed(str(source))}: its name is not one a file of a collection can have")
    text = _text_of(source)
    digest = hashlib.sha256(text).hexdigest()
    said = said_of(source, text)
    made = collection / name
    try:
        collection.mkdir(parents=True, exist_ok=True)
        if collection.is_symlink() or not collection.is_dir():
            raise ScriptError(f"{collection}: a collection is a directory of its own, and this is not one")
        if made.is_symlink() or (made.exists() and not made.is_file()):
            raise ScriptError(f"{printed(str(made))}: something that is no file of its own stands there")
        if made.exists():
            if made.read_bytes() == text:
                return made, digest, False, said
            if not replace:
                raise ScriptError(
                    f"{printed(str(made))}: another text is there under that name "
                    "(--replace puts this one in its place)"
                )
        _write(collection, made, text)
    except OSError as error:
        raise ScriptError(f"{printed(str(made))}: cannot be written: {error.strerror or error}") from error
    return made, digest, True, said
