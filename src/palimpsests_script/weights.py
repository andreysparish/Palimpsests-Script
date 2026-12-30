"""The models' files of a run, as its description says them.

A run's description says, of each actor, which models' files it works from:
for each the file, its SHA-256, its length, and when it was last written.
The kernel holds each file to that before the run begins and names it on
the record (`model_named`). This is where those facts are found, when a run
is packed: the file is read whole and its SHA-256 reckoned, unless whoever
packs the run knows it already and the file is still as long and as old as
it was when they reckoned it.

Where a file was fetched from is taken from the file beside it that
`pscript fetch` writes (`<name>.origin.json`), if that file speaks of the
same SHA-256. It is a word about the file, not a proof. An address that
carries a name and a password, or anything after a `?` or a `#`, is recorded
without them, or not at all: a journal is no place for what lets one in.

What whoever packs a run says it knows of a file is taken at its word: the
file is not read to see. `checked` reads every file whole, at any time.

A link to a file is the file it leads to, and is said by that file's path.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import stat
from collections.abc import Callable, Mapping
from pathlib import Path

from .errors import ScriptError

# How many models' files one actor may be said to work from, as the kernel has it.
MODELS_AT_MOST = 16
CHECKS = ("size-and-date", "sha256")
FROM_AT_MOST = 1000
AT_ONCE = 1 << 20
_SHA256 = re.compile(r"[0-9a-f]{64}")
_KNOWN = re.compile(r"([0-9a-fA-F]{64}):([0-9]{1,19}):([0-9]{1,19})=(.+)", re.DOTALL)
_PLAIN = re.compile(r"[!-~]+")

# What is known of a file already: its SHA-256, and how long and how old it was then.
Known = Mapping[Path, tuple[str, int, int]]


def sha256_of(file: Path, told: Callable[[int], None] | None = None) -> str:
    """The SHA-256 of a file, read whole. `told` hears how much has been read."""
    digest, read = hashlib.sha256(), 0
    with open(file, "rb") as held:
        while piece := held.read(AT_ONCE):
            digest.update(piece)
            read += len(piece)
            if told is not None:
                told(read)
    return digest.hexdigest()


def known_of(given: str) -> tuple[Path, tuple[str, int, int]]:
    """What `SHA256:BYTES:MODIFIED_NS=FILE` says: a file, and what is known of it."""
    said = _KNOWN.fullmatch(given)
    if said is None:
        raise ScriptError(
            f"--model-digest {given}: it is a SHA-256, the file's length and when it was written "
            "(in nanoseconds), with `:` between them, then `=` and the file"
        )
    return Path(said[4]).resolve(), (said[1].lower(), int(said[2]), int(said[3]))


def _origin(file: Path, sha256: str) -> str | None:
    """Where a file was fetched from, if a file beside it says so of this SHA-256."""
    beside = file.with_name(file.name + ".origin.json")
    try:
        if not stat.S_ISREG(beside.stat().st_mode):
            return None
        with open(beside, "rb") as held:
            said = json.loads(held.read(64 * 1024 + 1).decode("utf-8"))
    except (OSError, ValueError, RecursionError):
        return None
    if not isinstance(said, dict) or said.get("sha256") != sha256:
        return None
    url = said.get("url")
    if not isinstance(url, str) or not _PLAIN.fullmatch(url):
        return None
    # Without what follows a `?` or a `#`: that is where what lets one in is carried.
    url = re.split(r"[?#]", url, maxsplit=1)[0]
    host = url.split("://", 1)[-1].split("/", 1)[0]
    if "@" in host or not 1 <= len(url) <= FROM_AT_MOST:
        return None
    return url


def said_of(file: Path, known: Known | None = None, told: Callable[[str], None] | None = None) -> dict:
    """What a run's description says of a model's file, as the file is now."""
    given, file = Path(os.path.abspath(file)), file.resolve()
    try:
        before = file.stat()
        if not stat.S_ISREG(before.st_mode):
            raise ScriptError(f"{file}: a model's file is a file")
        size, modified = before.st_size, before.st_mtime_ns
        was = (known or {}).get(file)
        if was is not None and was[1:] == (size, modified):
            # As long and as old as when its SHA-256 was reckoned: not read again.
            sha256 = was[0]
        else:
            if told is not None:
                told(f"reading {file} whole ({size} bytes), to reckon its SHA-256")
            sha256 = sha256_of(file)
            after = file.stat()
            if (after.st_size, after.st_mtime_ns) != (size, modified):
                raise ScriptError(f"{file}: was written while it was read: pack the run again when it is whole")
    except OSError as error:
        raise ScriptError(f"{file}: a model's file that cannot be read: {error}") from error
    if modified < 0:
        raise ScriptError(f"{file}: was last written before 1970, by its date: give it a date")
    said: dict = {"file": str(file), "sha256": sha256, "bytes": size, "modified_ns": modified}
    # Beside the file, or beside the link that was given for it.
    origin = _origin(file, sha256) or (_origin(given, sha256) if given != file else None)
    if origin is not None:
        said["from"] = origin
    return said


def is_said(one: object) -> bool:
    """Whether this is how a packed run says a model's file."""
    return (
        isinstance(one, dict)
        and not set(one) - {"file", "sha256", "bytes", "modified_ns", "from"}
        and isinstance(one.get("file"), str)
        and bool(one["file"])
        and "\0" not in one["file"]
        and isinstance(one.get("sha256"), str)
        and _SHA256.fullmatch(one["sha256"]) is not None
        and all(type(one.get(key)) is int and 0 <= one[key] < 2**63 for key in ("bytes", "modified_ns"))
        and (one.get("from") is None or (isinstance(one["from"], str) and 1 <= len(one["from"]) <= FROM_AT_MOST))
    )


def checked(run_file: Path, told: Callable[[str], None]) -> int:
    """Read whole every model's file a packed run names, and say which are not what it says.

    How many are not: the files of a run with none are what it says.
    """
    try:
        run = json.loads(run_file.read_text(encoding="utf-8"))
    except (OSError, ValueError, RecursionError) as error:
        raise ScriptError(f"{run_file}: not a packed run that can be read: {error}") from error
    actors = run.get("actors") if isinstance(run, dict) else None
    if not isinstance(actors, list) or not all(isinstance(actor, dict) for actor in actors):
        raise ScriptError(f"{run_file}: not a packed run")
    wrong = seen = 0
    for actor in actors:
        about = actor.get("manifest")
        about = about.get("actor") if isinstance(about, dict) else None
        who = about.get("id") if isinstance(about, dict) else None
        who = who if isinstance(who, str) else "?"
        models = actor.get("models", [])
        if not isinstance(models, list) or not all(is_said(one) for one in models):
            raise ScriptError(f"{run_file}: the actor {who!r} says its models' files amiss")
        for one in models:
            seen += 1
            file = Path(one["file"])
            file = file if file.is_absolute() else run_file.parent / file
            try:
                about = file.stat()
                if not stat.S_ISREG(about.st_mode):
                    wrong += 1
                    told(f"{who}: {file}: is not a file")
                    continue
                size = about.st_size
                is_now = sha256_of(file) if size == one["bytes"] else None
            except OSError as error:
                wrong += 1
                told(f"{who}: {file}: cannot be read: {error}")
                continue
            if is_now == one["sha256"]:
                told(f"{who}: {file}: is the file the run was made for (SHA-256 {is_now})")
            elif is_now is None:
                wrong += 1
                told(f"{who}: {file}: is {size} bytes long, and the run was made for one of {one['bytes']}")
            else:
                wrong += 1
                told(f"{who}: {file}: has the SHA-256 {is_now}, and the run was made for {one['sha256']}")
    if seen == 0:
        told("the run names no model's file")
    return wrong
