"""Making the key a journal's head file is marked with.

`pscript-run` takes a key and does not make one. A key is 32 bytes from the
system's source of randomness, written as 64 hexadecimal digits into a file
that is new and, where the system has a way to say so, its owner's alone.
"""

from __future__ import annotations

import os
import secrets
from pathlib import Path

from .errors import ScriptError


def make_key(path: Path) -> Path:
    """Write a new key to `path`, which must not be there. Gives the path."""
    try:
        # Made with its mode, not given it afterwards: there is no moment at which others can read it.
        handle = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError as error:
        raise ScriptError(f"{path}: it is there already: a key is not written over") from error
    except OSError as error:
        raise ScriptError(f"{path}: cannot make the key: {error.strerror}") from error
    try:
        with os.fdopen(handle, "w", encoding="ascii", newline="\n") as file:
            file.write(secrets.token_hex(32) + "\n")
            # On disk before anything is marked with it: a journal whose key was lost is not continued.
            file.flush()
            os.fsync(file.fileno())
    except OSError as error:
        path.unlink(missing_ok=True)
        raise ScriptError(f"{path}: cannot make the key: {error.strerror}") from error
    return path
