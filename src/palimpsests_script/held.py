"""What a run holds for an operator, as the operator sees and answers it.

A run that names a directory for it (`held` in `run.toml`) writes each
message a rule holds there as a file, `<hold>-<digest>.json`, and takes as
an answer a file of the same name ending in `.approve` or `.reject` that
holds the operator's name (see `kernel/src/held.rs`). This is that
directory from the operator's side: what is there, and an answer written
whole, so the run never reads half of one.

A thing a rule holds before it is written out as a file is shown and
answered in the same way: its file says what would leave, and where its
bytes can be read.

A message is answered by the name its file has, number and digest: the
numbers begin again with every run, and an answer meant for a message of
a run before is not one to whatever has that number now.
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path

from .errors import ScriptError

ANSWERS = ("approve", "reject")
NAME_AT_MOST = 64
# The most of a held message's file that is read, and of what it holds that is shown.
FILE_AT_MOST = 4 << 20
SHOWN_AT_MOST = 600
# The name the run gives a held message's file, without its ending: its hold and the beginning of its digest.
STEM = re.compile(r"[0-9]{1,19}-[0-9a-f]{8}")
NAME = re.compile(r"[A-Za-z0-9._@-]{1,64}")


def is_operator_name(name: object) -> bool:
    """Whether a text is a name an operator can answer under: 1 to 64 of a-z, A-Z, digits and `. _ - @`."""
    return isinstance(name, str) and NAME.fullmatch(name) is not None


def held(directory: Path) -> list[tuple[int, str, dict]]:
    """The held messages that are shown there: each one's hold, its file's name without the ending, and what it is."""
    if not directory.is_dir():
        raise ScriptError(f"{directory}: not a directory")
    found = []
    for path in directory.glob("*.json"):
        if STEM.fullmatch(path.stem) is None:
            continue
        number = path.stem.partition("-")[0]
        try:
            if path.is_symlink() or path.stat().st_size > FILE_AT_MOST:
                continue
            message = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            # Being written, removed by the run since it was listed, or not one of the run's.
            continue
        if isinstance(message, dict):
            found.append((int(number), path.stem, message))
    return sorted(found, key=lambda one: one[0])


def told(directory: Path) -> list[str]:
    """What is held, a message to a few lines: nothing in them but what can be printed as it is."""
    lines = []
    said = lambda value: json.dumps(value, ensure_ascii=True)  # noqa: E731
    for _, stem, message in held(directory):
        if "file_out" in message:
            # A thing that waits before it is written out: what the kernel says of it, and where it can be read.
            what = f"{said(message.get('type'))}, {said(message.get('size'))} bytes"
            who = f"a file {said(message.get('file_out'))} ({what}) that {said(message.get('from'))} would write out"
            lines.append(f"{stem}: {who}, carrying {said(message.get('labels', []))}")
            lines.append(f"    to be read at {said(message.get('thing'))}")
            continue
        who = f"from {said(message.get('from'))} to {said(message.get('to'))} ({said(message.get('schema'))})"
        lines.append(f"{stem}: {who}, carrying {said(message.get('labels', []))}")
        body = json.dumps(message.get("body"), ensure_ascii=True, sort_keys=True)
        lines.append(
            "    " + (body if len(body) <= SHOWN_AT_MOST else body[:SHOWN_AT_MOST] + " ... (more in its file)")
        )
    return lines or ["nothing is held"]


def answer(directory: Path, which: str, how: str, name: str) -> Path:
    """Answer a held message, named as its file is: a file the run takes, written whole. Gives the file."""
    if how not in ANSWERS:
        raise ScriptError(f"an answer is one of {', '.join(ANSWERS)}")
    if not is_operator_name(name):
        raise ScriptError(f"a name to answer under is 1 to {NAME_AT_MOST} of a-z, A-Z, digits and . _ - @")
    if not isinstance(which, str) or STEM.fullmatch(which) is None:
        raise ScriptError("a held message is named as its file is, by its number and digest: 7-3fa9c2d1")
    stems = [stem for _, stem, _ in held(directory) if stem == which]
    if len(stems) != 1:
        raise ScriptError(f"{directory}: no message is held there as {which}")
    written = directory / f"{stems[0]}.{how}"
    if any((directory / f"{stems[0]}.{other}").exists() for other in ANSWERS):
        raise ScriptError(f"{directory}: {which} has an answer already, which the run has not taken yet")
    # Under another name first, then given its own: the run reads all of it or none.
    partial = directory / f".{stems[0]}.{how}.writing"
    try:
        partial.write_text(name + "\n", encoding="utf-8", newline="\n")
        os.replace(partial, written)
    except OSError as exc:
        partial.unlink(missing_ok=True)
        raise ScriptError(f"{written}: {exc.strerror or 'could not be written'}") from exc
    return written
