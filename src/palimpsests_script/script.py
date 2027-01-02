"""Run a script of kernel calls and report what happened.

A script is plain data: a policy, the actor manifests, and a list of calls,
each with the time at which it is made. Running one gives the outcome of every
call, the journal, and the final states. Two kernels that keep the same rules
give the same result for the same script, which is how a kernel written in
another language is checked against this one.

Time moves only between calls: every clock reading inside one call returns
that call's time. A kernel under test therefore does not have to read the
clock the same number of times as this one.
"""

from __future__ import annotations

import itertools
import json
from collections.abc import Mapping
from typing import Any

from .errors import (
    ActorNotRunning,
    JournalUnavailable,
    ManifestError,
    PolicyDenied,
    PolicyError,
    ScriptError,
    StopLatched,
)
from .journal import Event
from .kernel import Kernel
from .model import Message, beside, canonical_digest, parse_manifest
from .policy import StopLevel, check, parse_policy


class _Journal:
    """Keeps events in memory and can be told to refuse writes."""

    def __init__(self) -> None:
        self.events: list[Event] = []
        self.broken = False
        self.fail_kind: str | None = None
        self.kept: dict[str, object] = {}
        self.fail_keep = False
        self.given: list[tuple[str, str]] = []
        self.fail_give = False
        self.left: list[tuple[str, str, str, str]] = []
        self.leaving: tuple[str, str, str, str] | None = None
        self.fail_leave = False
        self.fail_left = False
        self.no_leave = False

    def append(self, ts_ns: int, kind: str, fields: Mapping[str, object]) -> Event:
        if self.fail_kind is not None and kind == self.fail_kind:
            self.broken = True
        if self.broken:
            raise OSError("journal refused the write")
        event = Event(len(self.events), ts_ns, kind, dict(fields))
        self.events.append(event)
        return event

    def keep(self, digest: str, body: object) -> None:
        if self.fail_keep:
            self.broken = True
        if self.broken:
            raise OSError("journal refused to keep")
        # What is kept under a digest is what the digest is of.
        if canonical_digest(body) != digest:
            raise OSError("not the digest of what was given to keep")
        self.kept[digest] = body

    def give(self, actor: str, digest: str) -> None:
        if self.fail_give:
            self.broken = True
        if self.broken:
            raise OSError("journal refused to hand over")
        self.given.append((actor, digest))

    def leave(self, actor: str, digest: str, name: str) -> str:
        if self.fail_leave:
            self.broken = True
        if self.broken or self.no_leave:
            raise OSError("journal refused to write out")
        # A file written before is not written over: the next of its name is beside it.
        taken = {left[3] for left in self.left}
        written = next(free for free in (beside(name, n) for n in itertools.count(1)) if free not in taken)
        self.leaving = (actor, digest, name, written)
        return written

    def left_as(self, written: str) -> None:
        if self.fail_left:
            self.broken = True
        if self.broken:
            raise OSError("journal refused to write out")
        if self.leaving is not None:
            self.left.append(self.leaving)
        self.leaving = None


_INT_MAX = 2**63 - 1
MAX_FILE_DEPTH = 100

# What each call takes: the names that must be there, then the ones that may be.
# "s" is text, "i" a whole number from zero up, "t" a table, "b" true or false,
# "l" a list of text, "*" anything.
_SHAPES: dict[str, tuple[dict[str, str], dict[str, str]]] = {
    "start": ({}, {}),
    "send": ({"from": "s", "to": "s", "schema": "s", "body": "t"}, {"labels": "l"}),
    "recv": ({"actor": "s"}, {}),
    "bad_request": ({"actor": "s"}, {}),
    "step": ({"actor": "s"}, {}),
    "put": ({"actor": "s", "digest": "s", "type": "s", "size": "i"}, {}),
    "ask_put": ({"actor": "s", "type": "s"}, {}),
    "kept": ({"actor": "s", "digest": "s", "type": "s", "size": "i"}, {}),
    "drop": ({"actor": "s", "digest": "s"}, {}),
    "arrive": ({"name": "s", "digest": "s", "type": "s", "size": "i"}, {}),
    "arrive_made": (
        {"name": "s", "digest": "s", "type": "s", "size": "i", "from": "s", "from_type": "s", "from_size": "i"},
        {},
    ),
    "refuse_file": ({"name": "s", "type": "s", "reason": "s"}, {}),
    "emit": ({"actor": "s", "name": "s", "digest": "s"}, {}),
    "refuse_thing": ({"actor": "s", "reason": "s"}, {}),
    "approve": ({"hold": "i", "operator": "s"}, {}),
    "reject": ({"hold": "i", "operator": "s"}, {}),
    "vouch": ({"hold": "i", "operator": "s", "labels": "l"}, {}),
    "replace": ({"hold": "i", "operator": "s", "body": "t"}, {}),
    "board_patch": ({"actor": "s", "area": "s", "patch": "t"}, {}),
    "board_read": ({"actor": "s", "area": "s"}, {"key": "s"}),
    "tool_call": ({"actor": "s", "tool": "s", "args": "t"}, {}),
    "tool_result": ({"actor": "s", "call": "i", "result": "*"}, {}),
    "search": ({"actor": "s", "collection": "s", "query": "s"}, {}),
    "search_answer": ({"ask": "i", "passages": "*"}, {}),
    "search_fail": ({"ask": "i", "reason": "s"}, {}),
    "query": ({"actor": "s", "source": "s", "query": "s", "params": "t"}, {}),
    "query_free": ({"actor": "s", "source": "s", "sql": "s"}, {}),
    "query_answer": ({"ask": "i", "answer": "*"}, {}),
    "query_fail": ({"ask": "i", "reason": "s"}, {}),
    "request_stop": ({"by": "s", "target": "s", "level": "s"}, {"why": "s"}),
    "operator_stop": ({"operator": "s", "target": "s", "level": "s"}, {"why": "s"}),
    "operator_resume": ({"operator": "s", "target": "s"}, {}),
    "name_model": ({"actor": "s", "name": "s", "digest": "s", "size": "i", "checked": "s"}, {"from": "s"}),
    "actor_exit": ({"actor": "s", "reason": "s"}, {}),
    "end_run": ({"how": "s"}, {}),
    "signal": ({"actor": "s", "signal": "s"}, {"detail": "s"}),
    "full_stop": ({"operator": "s"}, {"via": "s"}),
    "reset_full_stop": ({"operator": "s"}, {}),
    "recover_journal": ({"operator": "s"}, {}),
    "journal": (
        {},
        {
            "broken": "b",
            "fail_kind": "s",
            "fail_keep": "b",
            "fail_give": "b",
            "fail_leave": "b",
            "fail_left": "b",
            "no_leave": "b",
        },
    ),
    "watchdog_stop": ({"operator": "s"}, {"via": "s"}),
    "watchdog_reset": ({}, {}),
}


def _is(kind: str, value: object) -> bool:
    if kind == "s":
        return isinstance(value, str)
    if kind == "i":
        return type(value) is int and 0 <= value <= _INT_MAX
    if kind == "t":
        return isinstance(value, dict)
    if kind == "b":
        return isinstance(value, bool)
    if kind == "l":
        return isinstance(value, list) and all(isinstance(item, str) for item in value)
    return True


def _shaped(op: Mapping[str, Any]) -> None:
    """Refuse a call that is not written the way its kind is written.

    A runner that guessed at a mistyped argument would make two kernels look
    different, or the same, for reasons that have nothing to do with them.
    """
    name = op.get("op")
    if not isinstance(name, str) or name not in _SHAPES:
        raise ScriptError(f"unknown op {name!r}")
    needed, optional = _SHAPES[name]
    for key, kind in needed.items():
        if key not in op or not _is(kind, op[key]):
            raise ScriptError(f"{name}: `{key}` is missing or of the wrong kind")
    for key, kind in optional.items():
        if key in op and not _is(kind, op[key]):
            raise ScriptError(f"{name}: `{key}` is of the wrong kind")
    if "level" in needed and op["level"] not in {level.value for level in StopLevel}:
        raise ScriptError(f"{name}: unknown stop level")


def _call(kernel: Kernel, journal: _Journal, op: Mapping[str, Any]) -> object:
    _shaped(op)
    name = op["op"]
    if name == "start":
        return kernel.start()
    if name == "send":
        message = Message(op["from"], op["to"], op["schema"], op["body"], frozenset(op.get("labels", [])))
        return kernel.send(message)
    if name == "recv":
        message = kernel.recv(op["actor"])
        if message is None:
            return None
        return {"from": message.sender, "body": message.body, "labels": sorted(message.labels)}
    if name == "bad_request":
        return kernel.refuse_call(op["actor"])
    if name == "approve":
        return kernel.approve(op["hold"], op["operator"])
    if name == "reject":
        return kernel.reject(op["hold"], op["operator"])
    if name == "vouch":
        return kernel.vouch(op["hold"], op["operator"], op["labels"])
    if name == "replace":
        return kernel.replace(op["hold"], op["operator"], op["body"])
    if name == "board_patch":
        return kernel.board_patch(op["actor"], op["area"], op["patch"])
    if name == "board_read":
        got = kernel.board_read(op["actor"], op["area"], op.get("key", "value"))
        return None if got is None else [got[0], got[1]]
    if name == "tool_call":
        return kernel.tool_call(op["actor"], op["tool"], op["args"])
    if name == "tool_result":
        return kernel.tool_result(op["actor"], op["call"], op["result"])
    if name == "search":
        return kernel.search(op["actor"], op["collection"], op["query"])
    if name == "search_answer":
        return kernel.search_answer(op["ask"], op["passages"])
    if name == "search_fail":
        return kernel.search_fail(op["ask"], op["reason"])
    if name == "query":
        return kernel.query(op["actor"], op["source"], op["query"], op["params"])
    if name == "query_free":
        return kernel.query_free(op["actor"], op["source"], op["sql"])
    if name == "query_answer":
        return kernel.query_answer(op["ask"], op["answer"])
    if name == "query_fail":
        return kernel.query_fail(op["ask"], op["reason"])
    if name == "request_stop":
        return kernel.request_stop(op["by"], op["target"], StopLevel(op["level"]), op.get("why", ""))
    if name == "operator_stop":
        return kernel.operator_stop(op["operator"], op["target"], StopLevel(op["level"]), op.get("why", ""))
    if name == "operator_resume":
        return kernel.operator_resume(op["operator"], op["target"])
    if name == "name_model":
        return kernel.name_model(op["actor"], op["name"], op["digest"], op["size"], op["checked"], op.get("from"))
    if name == "actor_exit":
        return kernel.actor_exit(op["actor"], op["reason"])
    if name == "end_run":
        return kernel.end_run(op["how"])
    if name == "step":
        return kernel.step(op["actor"])
    if name == "put":
        return kernel.put(op["actor"], op["digest"], op["type"], op["size"])
    if name == "ask_put":
        return kernel.ask_put(op["actor"], op["type"])
    if name == "kept":
        return kernel.kept(op["actor"], op["digest"], op["type"], op["size"])
    if name == "drop":
        return kernel.drop_thing(op["actor"], op["digest"])
    if name == "arrive":
        return kernel.arrive(op["name"], op["digest"], op["type"], op["size"])
    if name == "arrive_made":
        came = (op["from"], op["from_type"], op["from_size"])
        return kernel.arrive_made(op["name"], op["digest"], op["type"], op["size"], came)
    if name == "refuse_file":
        return kernel.refuse_file(op["name"], op["type"], op["reason"])
    if name == "emit":
        return kernel.emit(op["actor"], op["name"], op["digest"])
    if name == "refuse_thing":
        return kernel.refuse_thing(op["actor"], op["reason"])
    if name == "signal":
        return kernel.signal(op["actor"], op["signal"], op.get("detail", ""))
    if name == "full_stop":
        return kernel.full_stop(op["operator"], op.get("via", "interface"))
    if name == "reset_full_stop":
        return kernel.reset_full_stop(op["operator"])
    if name == "recover_journal":
        return kernel.recover_journal(op["operator"])
    if name == "journal":
        # Not a kernel call: sets how the journal behaves from here on.
        journal.broken = bool(op.get("broken", False))
        journal.fail_kind = op.get("fail_kind")
        journal.fail_keep = bool(op.get("fail_keep", False))
        journal.fail_give = bool(op.get("fail_give", False))
        journal.fail_leave = bool(op.get("fail_leave", False))
        journal.fail_left = bool(op.get("fail_left", False))
        journal.no_leave = bool(op.get("no_leave", False))
        return None
    if name == "watchdog_stop":
        # The stop arriving from outside the kernel, as it does when the
        # watchdog is its own process.
        kernel.watchdog.full_stop(op["operator"], op.get("via", "button"))
        return None
    if name == "watchdog_reset":
        kernel.watchdog.reset()
        return None
    raise ScriptError(f"unknown op {name!r}")


def _outcome(kernel: Kernel, journal: _Journal, op: Mapping[str, Any]) -> dict[str, object]:
    try:
        return {"r": "ok", "v": _call(kernel, journal, op)}
    except PolicyDenied:
        return {"r": "denied"}
    except ActorNotRunning:
        return {"r": "not_running"}
    except JournalUnavailable:
        return {"r": "journal_unavailable"}
    except StopLatched:
        return {"r": "latched"}
    except PolicyError:
        return {"r": "policy_error"}
    except ScriptError:
        return {"r": "error"}


def _well_formed(script: object) -> bool:
    if not isinstance(script, dict):
        return False
    actors, ops = script.get("actors", []), script.get("ops", [])
    if not isinstance(actors, list) or not isinstance(ops, list):
        return False
    return all(isinstance(op, dict) and type(op.get("t")) is int and -_INT_MAX - 1 <= op["t"] <= _INT_MAX for op in ops)


def run_script(script: Mapping[str, Any]) -> dict[str, object]:
    """Run one script. The result is plain data and can be compared as it is."""
    if not _well_formed(script):
        return {"script": "invalid"}
    try:
        policy = parse_policy(script.get("policy"))
    except (PolicyError, TypeError, AttributeError):
        return {"policy": "invalid"}
    now = [0]
    journal = _Journal()
    try:
        manifests = [parse_manifest(actor) for actor in script.get("actors", [])]
        kernel = Kernel(policy, manifests, journal, clock=lambda: now[0])
    except (ManifestError, TypeError, AttributeError):
        return {"actors": "invalid"}
    result: dict[str, object] = {
        "policy": policy.digest(),
        "findings": sorted(finding.code for finding in check(policy, manifests)),
    }
    outcomes = []
    for op in script.get("ops", []):
        now[0] = op["t"]
        outcomes.append(_outcome(kernel, journal, op))
    result["outcomes"] = outcomes
    result["events"] = [event.as_dict() for event in journal.events]
    # What the journal was given to keep, by its digest: the digests alone.
    result["kept"] = sorted(journal.kept)
    result["states"] = {actor: state.value for actor, state in kernel.states.items()}
    result["system"] = kernel.system.value
    return result


def _refuse_constant(name: str) -> float:
    raise ValueError(f"{name} is not a number a script can hold")


# Past this a number is refused, well before the edge where two readers of
# decimal text could round to different sides of the largest float.
_LARGEST = 1e300


def _whole(text: str) -> int | float:
    if text == "-0":
        raise ValueError("-0 is not a number every reader agrees on")
    value = int(text)
    # Whole numbers that fit in 64 bits are kept as they are. Larger ones are
    # read as every reader can hold them: as fractions.
    if -(2**63) <= value < 2**64:
        return value
    return _fraction(text)


def _fraction(text: str) -> float:
    value = float(text)
    if not -_LARGEST <= value <= _LARGEST:
        raise ValueError("a number out of range")
    if value == 0 and text.startswith("-"):
        raise ValueError("-0 is not a number every reader agrees on")
    return value


def _table(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    table = dict(pairs)
    if len(table) != len(pairs):
        raise ValueError("a key given twice in one table")
    return table


def _depth_and_text(value: object, depth: int) -> None:
    if depth > MAX_FILE_DEPTH:
        raise ValueError("nested too deeply")
    if isinstance(value, str):
        value.encode("utf-8")  # a lone surrogate is not text
    elif isinstance(value, list):
        for item in value:
            _depth_and_text(item, depth + 1)
    elif isinstance(value, dict):
        for key, item in value.items():
            key.encode("utf-8")
            _depth_and_text(item, depth + 1)


def load_scripts(text: str) -> list[dict[str, Any]]:
    """Read a file of scripts: a JSON list. Raises ValueError for a file no kernel should run.

    Refused here, so that every reader refuses the same files: zero with a
    minus sign, numbers out of range, NaN and the infinities, text that is not
    valid Unicode, a key given twice in one table, and nesting deeper than
    `MAX_FILE_DEPTH`.
    """
    try:
        scripts = json.loads(
            text,
            parse_int=_whole,
            parse_float=_fraction,
            parse_constant=_refuse_constant,
            object_pairs_hook=_table,
        )
    except RecursionError as exc:
        raise ValueError("nested too deeply") from exc
    if not isinstance(scripts, list):
        raise ValueError("expected a list of scripts")
    _depth_and_text(scripts, 1)
    return scripts
