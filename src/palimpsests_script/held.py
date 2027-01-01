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

import hashlib
import json
import os
import re
from pathlib import Path

from .errors import ScriptError

ANSWERS = ("approve", "reject", "replace", "vouch")
# The most marks that are named in one answer, and the longest of them the kernel takes.
OFF_AT_MOST = 4096
LABEL_AT_MOST = 1024
# The most a body put in a held message's place may be, written as the kernel writes it: what a
# message may be. And the most that is read of a file that holds one, however it is spaced.
BODY_AT_MOST = 256 << 10
BODY_FILE_AT_MOST = 4 << 20
# How deep the kernel takes a body's tables and lists to go.
DEPTH_AT_MOST = 64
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
        except (OSError, ValueError, RecursionError):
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
            if message.get("may_vouch"):
                lines.append(f"    one who vouches for it may take off {said(message['may_vouch'])}")
            continue
        who = f"from {said(message.get('from'))} to {said(message.get('to'))} ({said(message.get('schema'))})"
        lines.append(f"{stem}: {who}, carrying {said(message.get('labels', []))}")
        body = json.dumps(message.get("body"), ensure_ascii=True, sort_keys=True)
        lines.append(
            "    " + (body if len(body) <= SHOWN_AT_MOST else body[:SHOWN_AT_MOST] + " ... (more in its file)")
        )
        if message.get("may_vouch"):
            lines.append(f"    one who vouches for it may take off {said(message['may_vouch'])}")
    return lines or ["nothing is held"]


def is_plain(value: object, depth: int = 1) -> bool:
    """Whether the kernel would take this for a body's value: text, whole numbers it can hold, yes or no,
    nothing, and lists and tables of them, no deeper than it goes. What it would refuse is not written."""
    if depth > DEPTH_AT_MOST:
        return False
    if value is None or isinstance(value, (bool, str)):
        return True
    if isinstance(value, int):
        return -(1 << 63) <= value < (1 << 63)
    if not isinstance(value, (list, dict)):
        return False
    inner = value.values() if isinstance(value, dict) else value
    named = not isinstance(value, dict) or all(isinstance(key, str) for key in value)
    return named and all(is_plain(item, depth + 1) for item in inner)


def read_body(source: Path) -> object:
    """The body a file of JSON holds, to be put in a held message's place: read as the run will read it."""

    def once(pairs: list[tuple[str, object]]) -> dict[str, object]:
        table = dict(pairs)
        if len(table) != len(pairs):
            raise ValueError("a key is there twice in one table")
        return table

    try:
        if not source.is_file():
            raise ScriptError(f"{source}: not a file")
        with source.open("rb") as file:
            raw = file.read(BODY_FILE_AT_MOST + 1)
        if len(raw) > BODY_FILE_AT_MOST:
            raise ScriptError(f"{source}: more than is read of a body's file ({BODY_FILE_AT_MOST >> 20} MiB)")
        return json.loads(raw.decode("utf-8-sig"), object_pairs_hook=once)
    except (OSError, ValueError, RecursionError) as exc:
        raise ScriptError(f"{source}: not a file of JSON that can be read: {exc}") from exc


# The most held things that are listed for a program to read, and of the marks of one.
LISTED_AT_MOST = 64
# The most of one held message's body that is given to a program that lists them.
LISTED_SHOWN_AT_MOST = 16000
# The largest held file whose text is read to be given with it.
LISTED_FILE_AT_MOST = 64 << 10
# The longest name, kind or mark that is given to it; a longer one is given as nothing.
LISTED_TEXT_AT_MOST = 200
PATH_AT_MOST = 4096
MARKS_AT_MOST = 64


def _read(path: Path) -> dict | None:
    """A held thing's file, if it is one the run wrote: a table, of no more than is read."""
    try:
        if path.is_symlink() or path.stat().st_size > FILE_AT_MOST:
            return None
        message = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError, RecursionError):
        # Being written, removed by the run since it was listed, or not one of the run's.
        return None
    return message if isinstance(message, dict) else None


def _text_of(message: dict, stem: str) -> str | None:
    """The text of a file that waits to be written out, if it is one that can be given whole.

    It is text by what the kernel says of it, no larger than is read, and its bytes are those the
    kernel named: they are read where its record says, and held to the digest in that record,
    which is the one its file is named by, so that what is given is what would be written out
    and nothing else. Anything short of that is given as nothing. (It is the record that is
    believed: where an actor is not confined and can write where the records are, it can answer
    them too.)
    """
    kind, size, digest, thing = (message.get(key) for key in ("type", "size", "digest", "thing"))
    if not (isinstance(kind, str) and kind.startswith("text/")):
        return None
    if type(size) is not int or not 0 <= size <= LISTED_FILE_AT_MOST:
        return None
    if not (isinstance(digest, str) and re.fullmatch(r"[0-9a-f]{64}", digest) and isinstance(thing, str)):
        return None
    # The record is answered by the name of its file, which begins its digest: a record that
    # names another digest would show one thing and have another answered for.
    if stem.partition("-")[2] != digest[:8]:
        return None
    path = Path(thing)
    try:
        # Named by its digest, as the store names it: nothing else is opened.
        if path.name != digest or not path.is_absolute() or path.is_symlink() or not path.is_file():
            return None
        if path.stat().st_size != size:
            return None
        with path.open("rb") as file:
            data = file.read(LISTED_FILE_AT_MOST + 1)
    except (OSError, ValueError):
        return None
    if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
        return None
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return None


def listed(directory: Path) -> dict:
    """What is held, for a program to read: the earliest first, no more of them than are listed at once.

    Each is named as its file is, and is a `message` or a `file` that waits to be written out. What
    a message says is given as text, cut where it is long (`more` then); so is what a file says
    that waits to be written out, if it is text of no great length (`_text_of`). What is not a
    text where one belongs is given as nothing, since the files lie where an actor's words reach.
    No more files are read than are listed: the rest are counted by their names.
    """
    if not directory.is_dir():
        raise ScriptError(f"{directory}: not a directory")
    # Whatever is in it, what is given is text that can be written as UTF-8.
    sound = lambda value: value.encode("utf-8", "replace").decode("utf-8")  # noqa: E731

    def text(value: object) -> str | None:
        return sound(value) if isinstance(value, str) and len(value) <= LISTED_TEXT_AT_MOST else None

    def marks(value: object) -> tuple[list[str], bool]:
        found = [sound(mark) for mark in value if text(mark) is not None] if isinstance(value, list) else []
        cut = isinstance(value, list) and len(value) > len(found[:MARKS_AT_MOST])
        return found[:MARKS_AT_MOST], cut

    stems = sorted(
        (path.stem for path in directory.glob("*.json") if STEM.fullmatch(path.stem) is not None),
        key=lambda stem: int(stem.partition("-")[0]),
    )
    things: list[dict] = []
    left = 0
    for at, stem in enumerate(stems):
        if len(things) == LISTED_AT_MOST:
            left = len(stems) - at
            break
        message = _read(directory / f"{stem}.json")
        if message is None:
            continue
        labels, some = marks(message.get("labels"))
        may_vouch, others = marks(message.get("may_vouch"))
        about = {
            "name": stem,
            "from": text(message.get("from")),
            "labels": labels,
            # Marks there were that are not among these: too many, or not text as a mark is.
            "marks_cut": some or others,
            "may_vouch": may_vouch,
        }
        if "file_out" in message:
            size = message.get("size")
            about |= {
                "kind": "file",
                "file_out": text(message.get("file_out")),
                "type": text(message.get("type")),
                "size": size if type(size) is int and 0 <= size < 2**63 else None,
                # Where its bytes can be read: a path, however long.
                "thing": sound(message["thing"])
                if isinstance(message.get("thing"), str) and len(message["thing"]) <= PATH_AT_MOST
                else None,
            }
            said = _text_of(message, stem)
            about |= {
                # Its text, if it is text that can be given: all of it, or cut (`more` then).
                "shown": None if said is None else said[:LISTED_SHOWN_AT_MOST],
                "more": said is None or len(said) > LISTED_SHOWN_AT_MOST,
            }
        else:
            try:
                body = sound(json.dumps(message.get("body"), ensure_ascii=False, sort_keys=True, indent=1))
            except (RecursionError, ValueError):
                body = None
            about |= {
                "kind": "message",
                "to": text(message.get("to")),
                "schema": text(message.get("schema")),
                "shown": None if body is None else body[:LISTED_SHOWN_AT_MOST],
                # Not all of it is given: cut, or not such as could be given at all.
                "more": body is None or len(body) > LISTED_SHOWN_AT_MOST,
            }
        things.append(about)
    return {"held": things, "more": left}


def answer(directory: Path, which: str, how: str, name: str, body: object = None, off: object = None) -> Path:
    """Answer a held message, named as its file is: a file the run takes, written whole. Gives the file.

    `replace` puts another body in the message's place: `body` is that body, a table. The run has
    the kernel look at it as it looked at the one it replaces, and the message stays held if it will not do.
    `vouch` lets it go with marks taken off: `off` is the list of them, each one that its file shows may
    be taken off (`may_vouch`). The kernel looks again, and what it refuses stays held.
    """
    if how not in ANSWERS:
        raise ScriptError(f"an answer is one of {', '.join(ANSWERS)}")
    if not is_operator_name(name):
        raise ScriptError(f"a name to answer under is 1 to {NAME_AT_MOST} of a-z, A-Z, digits and . _ - @")
    if not isinstance(which, str) or STEM.fullmatch(which) is None:
        raise ScriptError("a held message is named as its file is, by its number and digest: 7-3fa9c2d1")
    found = [(stem, shown) for _, stem, shown in held(directory) if stem == which]
    if len(found) != 1:
        raise ScriptError(f"{directory}: no message is held there as {which}")
    stems = [found[0][0]]
    said = name + "\n"
    if how == "replace":
        if "file_out" in found[0][1]:
            raise ScriptError(f"{which} is a file that waits to be written out: nothing is put in its place")
        if not isinstance(body, dict):
            raise ScriptError("what is put in a message's place is a body: a table, as the message's schema has it")
        # What the run or the kernel would not take is not written: it would stand there unanswered.
        try:
            plain = all(isinstance(key, str) for key in body) and all(is_plain(item) for item in body.values())
        except RecursionError:
            plain = False
        if not plain:
            raise ScriptError(
                "the body is not one the kernel takes: text, whole numbers, true, false, null, "
                f"and lists and tables of them, no deeper than {DEPTH_AT_MOST}"
            )
        try:
            compact = json.dumps(body, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
            said = json.dumps({"as": name, "body": body}, ensure_ascii=False) + "\n"
            said.encode("utf-8")
        except (TypeError, ValueError) as exc:
            raise ScriptError(f"the body cannot be written as JSON: {exc}") from exc
        if len(compact) > BODY_AT_MOST:
            raise ScriptError("the body is larger than a message may be")
    elif body is not None:
        raise ScriptError("a body goes with replace")
    if how == "vouch":
        # What the run or the kernel would not take is not written: it would stand there unanswered.
        marks = list(off) if isinstance(off, (list, tuple)) else []
        if not marks or len(marks) > OFF_AT_MOST or len(set(map(repr, marks))) != len(marks):
            raise ScriptError(f"vouching names the marks taken off: 1 to {OFF_AT_MOST}, each once")
        if not all(isinstance(mark, str) and 0 < len(mark) <= LABEL_AT_MOST for mark in marks):
            raise ScriptError("a mark taken off is named as it is shown: a text")
        may = found[0][1].get("may_vouch")
        may = may if isinstance(may, list) else []
        wrong = [mark for mark in marks if mark not in may]
        if wrong:
            raise ScriptError(
                f"{which}: {json.dumps(wrong, ensure_ascii=True)} cannot be taken off it: "
                + (f"those that can are {json.dumps(may, ensure_ascii=True)}" if may else "its rule lets none be")
            )
        try:
            said = json.dumps({"as": name, "off": marks}, ensure_ascii=False) + "\n"
            said.encode("utf-8")
        except (TypeError, ValueError) as exc:
            raise ScriptError(f"the marks cannot be written as JSON: {exc}") from exc
    elif off is not None:
        raise ScriptError("marks to take off go with vouch")
    written = directory / f"{stems[0]}.{how}"
    if any((directory / f"{stems[0]}.{other}").exists() for other in ANSWERS):
        raise ScriptError(
            f"{directory}: {which} has an answer already, which the run has not taken yet "
            "(one the run said it left as it is has to be removed first)"
        )
    # Under another name first, then given its own: the run reads all of it or none.
    partial = directory / f".{stems[0]}.{how}.writing"
    try:
        partial.write_text(said, encoding="utf-8", newline="\n")
        os.replace(partial, written)
    except OSError as exc:
        partial.unlink(missing_ok=True)
        raise ScriptError(f"{written}: {exc.strerror or 'could not be written'}") from exc
    return written
