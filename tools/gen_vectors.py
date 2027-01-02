"""Write the files in vectors/: scripts of kernel calls with what the reference kernel did.

A kernel in any language is checked by running the same scripts and comparing.
The files are made from the reference kernel and are not kept in the
repository; `vectors/MANIFEST.sha256` pins what they must be.

    python tools/gen_vectors.py           write the files, and the manifest if it changed
    python tools/gen_vectors.py --files   write the files; fail if they are not what is pinned
    python tools/gen_vectors.py --check   write nothing; fail if they would not be what is pinned
"""

from __future__ import annotations

import copy
import hashlib
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))  # runs without an install

from palimpsests_script.script import load_scripts, run_script
from vectors_exit import exit_scripts
from vectors_keep import keep_scripts
from vectors_labels import label_checks, label_malformed, label_scripts
from vectors_loops import loop_checks
from vectors_model import model_scripts
from vectors_out import out_checks, out_malformed, out_scripts
from vectors_query import query_checks, query_malformed, query_scripts
from vectors_search import search_checks, search_malformed, search_scripts
from vectors_things import file_checks, file_malformed, file_scripts, thing_checks, thing_malformed, thing_scripts
from vectors_vouch import vouch_checks, vouch_malformed, vouch_scripts

OUT = Path(__file__).resolve().parent.parent / "vectors"


def actor(actor_id: str, cls: str = "deliberative", **extra) -> dict:
    data: dict = {"actor": {"id": actor_id, "class": cls}}
    for key in ("on_stop", "fallback"):
        if key in extra:
            data["actor"][key] = extra[key]
    data["ports"] = {"in": extra.get("ins", {}), "out": extra.get("outs", {})}
    if extra.get("untrusted"):
        data["io"] = {"reads_untrusted": True}
    return data


ACTORS = [
    actor("planner", ins={"r": "report/1"}, outs={"t": "task/1"}),
    actor("worker", ins={"t": "task/1"}, outs={"r": "report/1"}),
    actor("reader", untrusted=True),
    actor("reflex", "reactive", on_stop="switch", fallback="reflex-safe"),
    actor("reflex-safe", "fallback"),
    actor("holder", "reactive", on_stop="hold"),
    actor("human", "operator"),
]

POLICY = {
    "version": 1,
    "schema": {"task/1": {"text": "str"}, "report/1": {"text": "str"}},
    "allow": {
        "message": [
            {"from": "planner", "to": "worker", "schema": "task/1"},
            {"from": "worker", "to": "planner", "schema": "report/1"},
        ],
        "board": [
            {"area": "notes", "write": "reader", "read": ["planner", "worker"]},
            {"area": "setpoint", "write": "planner", "read": ["reflex", "holder"], "mode": "latest"},
        ],
        "tool": [
            {"actor": "worker", "tool": "search"},
            {"actor": "worker", "tool": "add", "returns_untrusted": False},
        ],
        "signal": [{"from": "reflex", "signal": "divergence"}, {"from": "worker", "signal": "note"}],
        "stop_request": [{"from": "planner", "target": "worker", "level": ["pause", "stop"]}],
    },
    "stop": [
        {"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "worker", "level": "pause"},
        {"when": {"signal": "divergence"}, "target": "reflex", "level": "switch"},
    ],
}

TASK = {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "go"}}
REPORT = {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}}
STEP = {"op": "step", "actor": "worker"}


def timed(ops: list[dict], step: int = 1_000_000) -> list[dict]:
    """Give each call a time, one step after the last, unless it brings its own."""
    out, now = [], 0
    for op in ops:
        op = dict(op)
        now = op.get("t", now + step)
        op["t"] = now
        out.append(op)
    return out


def changed(**changes) -> dict:
    """The base policy with some parts replaced; a dotted path reaches inside."""
    policy = copy.deepcopy(POLICY)
    for path, value in changes.items():
        *parents, last = path.split("__")
        node = policy
        for name in parents:
            node = node[int(name)] if isinstance(node, list) else node[name]
        if isinstance(node, list):
            node[int(last)] = value
        else:
            node[last] = value
    return policy


HELD = changed(allow__message__0={"from": "planner", "to": "worker", "schema": "task/1", "hold": True})
START = {"op": "start"}

SCRIPTS: list[dict] = [
    {
        "name": "exchange",
        "ops": [START, TASK, {"op": "recv", "actor": "worker"}, {"op": "recv", "actor": "worker"}, REPORT],
    },
    {
        "name": "calls before start",
        "ops": [TASK, {"op": "recv", "actor": "worker"}, {"op": "operator_resume", "operator": "op", "target": "@all"}],
    },
    {
        "name": "denials",
        "ops": [
            START,
            {"op": "send", "from": "worker", "to": "reader", "schema": "task/1", "body": {"text": "x"}},
            {"op": "send", "from": "planner", "to": "nobody", "schema": "task/1", "body": {"text": "x"}},
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": 5}},
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "x", "more": 1}},
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {}},
            {"op": "send", "from": "planner", "to": "worker", "schema": "nope/1", "body": {"text": "x"}},
            {"op": "send", "from": "ghost", "to": "worker", "schema": "task/1", "body": {"text": "x"}},
            {"op": "tool_call", "actor": "planner", "tool": "search", "args": {}},
            {"op": "board_patch", "actor": "worker", "area": "notes", "patch": {"k": 1}},
            {"op": "board_read", "actor": "reader", "area": "notes", "key": "k"},
            {"op": "board_read", "actor": "planner", "area": "nowhere", "key": "k"},
            {"op": "signal", "actor": "reader", "signal": "divergence"},
            {"op": "signal", "actor": "planner", "signal": "note"},
            {"op": "recv", "actor": "ghost"},
            {"op": "tool_result", "actor": "worker", "call": 99, "result": 1},
        ],
    },
    {
        "name": "data that is not plain",
        "ops": [
            START,
            {
                "op": "send",
                "from": "planner",
                "to": "worker",
                "schema": "task/1",
                "body": {"text": "x"},
                "labels": ["x" * 2000],
            },
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 0.5}},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 9223372036854775808}},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": -9223372036854775808}},
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"k": 1.5}},
            {"op": "board_patch", "actor": "reader", "area": "x" * 2000, "patch": {"k": 1}},
            {"op": "tool_call", "actor": "worker", "tool": "x" * 2000, "args": {}},
        ],
    },
    {
        "name": "labels follow data",
        "ops": [
            START,
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}},
            {"op": "tool_result", "actor": "worker", "call": 0, "result": 2},
            {
                "op": "board_patch",
                "actor": "reader",
                "area": "notes",
                "patch": {"page": "from outside", "n": [1, {"ю": "é"}]},
            },
            {"op": "board_read", "actor": "worker", "area": "notes", "key": "page"},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 2}},
            REPORT,
            {"op": "recv", "actor": "planner"},
            TASK,
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": "x"},
        ],
    },
    {
        "name": "a removed key still labels its reader",
        "ops": [
            START,
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"a": 1}},
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"a": None}},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": "a"},
            TASK,
        ],
    },
    {
        "name": "latest area and the age of its value",
        "ops": [
            START,
            {"op": "board_read", "actor": "reflex", "area": "setpoint"},
            {"op": "board_patch", "actor": "planner", "area": "setpoint", "patch": {"value": 500}},
            {"op": "board_read", "actor": "reflex", "area": "setpoint", "t": 9_000_000},
            {"op": "board_patch", "actor": "planner", "area": "setpoint", "patch": {"other": 1}},
            {"op": "board_patch", "actor": "planner", "area": "setpoint", "patch": {"value": 1, "other": 1}},
        ],
    },
    {
        "name": "tool results are outside data",
        "ops": [
            START,
            {"op": "tool_call", "actor": "worker", "tool": "search", "args": {"q": "x"}},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}},
            {"op": "tool_result", "actor": "planner", "call": 0, "result": 1},
            {"op": "tool_result", "actor": "worker", "call": 0, "result": ["a page"]},
            {"op": "tool_result", "actor": "worker", "call": 0, "result": ["again"]},
            REPORT,
        ],
    },
    {
        "name": "stop requests",
        "ops": [
            START,
            {"op": "request_stop", "by": "worker", "target": "planner", "level": "pause", "why": "no"},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "emergency", "why": "x"},
            {"op": "request_stop", "by": "planner", "target": "nobody", "level": "pause", "why": "x"},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": "why"},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": "again"},
            REPORT,
            TASK,
            {"op": "operator_resume", "operator": "op-1", "target": "worker"},
            {"op": "recv", "actor": "worker"},
        ],
    },
    {
        "name": "stops only escalate",
        "ops": [
            START,
            {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": "x"},
            {"op": "operator_resume", "operator": "op-1", "target": "worker"},
            TASK,
            {"op": "signal", "actor": "reflex", "signal": "divergence", "detail": "drift"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "pause"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "emergency"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "stop"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
        ],
    },
    {
        "name": "how firmly each stop holds against the next",
        "ops": [
            START,
            # paused, then switched: handing over is firmer than a pause
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "pause"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "switch"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "pause"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "switch"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "stop"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "switch"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "emergency"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex", "level": "emergency"},
            # no fallback: a switch is read as a pause
            {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "switch"},
            {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "pause"},
            # holding after an outage is as firm as switched, and firmer than paused
            {"op": "journal", "broken": True},
            TASK,
            {"op": "journal", "broken": False},
            {"op": "recover_journal", "operator": "op-1"},
            {"op": "operator_stop", "operator": "op-1", "target": "holder", "level": "pause"},
            {"op": "operator_stop", "operator": "op-1", "target": "holder", "level": "switch"},
            {"op": "operator_stop", "operator": "op-1", "target": "holder", "level": "stop"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
        ],
    },
    {
        "name": "operator stops all but the protected",
        "ops": [
            START,
            TASK,
            {"op": "operator_stop", "operator": "op-1", "target": "@all", "level": "stop", "why": "end of day"},
            {"op": "operator_stop", "operator": "op-1", "target": "reflex-safe", "level": "emergency"},
            {"op": "operator_stop", "operator": "op-1", "target": "human", "level": "stop"},
            {"op": "operator_stop", "operator": "op-1", "target": "nobody", "level": "stop"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
            {"op": "recv", "actor": "worker"},
        ],
    },
    {
        "name": "message budget, then a fresh start after resume",
        "ops": [
            START,
            REPORT,
            REPORT,
            REPORT,
            REPORT,
            {"op": "operator_resume", "operator": "op-1", "target": "worker"},
            REPORT,
        ],
    },
    {
        "name": "a budget counts only its window",
        "ops": [START, REPORT, REPORT, REPORT, {**REPORT, "t": 70_000_000_000}, REPORT, REPORT, REPORT],
    },
    {
        "name": "denials, signals, reads and requests are bounded",
        "policy": changed(
            stop=[
                *POLICY["stop"],
                {"when": {"budget": "denials", "over": 2, "window_ms": 60000}, "target": "@all", "level": "stop"},
                {"when": {"budget": "signals", "over": 1, "window_ms": 60000}, "target": "worker", "level": "pause"},
                {
                    "when": {"budget": "board_reads", "over": 1, "window_ms": 60000},
                    "target": "planner",
                    "level": "pause",
                },
                {
                    "when": {"budget": "stop_requests", "over": 1, "window_ms": 1500},
                    "target": "holder",
                    "level": "pause",
                },
            ]
        ),
        "ops": [
            START,
            {"op": "tool_call", "actor": "reader", "tool": "search", "args": {}},
            {"op": "tool_call", "actor": "reader", "tool": "search", "args": {}},
            {"op": "tool_call", "actor": "reader", "tool": "search", "args": {}},
            {"op": "tool_call", "actor": "reader", "tool": "search", "args": {}},
            {"op": "signal", "actor": "worker", "signal": "note"},
            {"op": "signal", "actor": "worker", "signal": "note"},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": "a"},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": "a"},
            {"op": "request_stop", "by": "holder", "target": "planner", "level": "pause"},
            {"op": "request_stop", "by": "holder", "target": "planner", "level": "pause"},
            {"op": "request_stop", "by": "reflex", "target": "planner", "level": "pause"},
            {"op": "request_stop", "by": "reflex", "target": "planner", "level": "pause"},
            {"op": "request_stop", "by": "reflex", "target": "planner", "level": "pause"},
        ],
    },
    {
        "name": "held messages and the operator",
        "policy": HELD,
        "ops": [
            START,
            TASK,
            {"op": "recv", "actor": "worker"},
            {"op": "approve", "hold": 0, "operator": "op-1"},
            {"op": "recv", "actor": "worker"},
            TASK,
            {"op": "reject", "hold": 1, "operator": "op-1"},
            TASK,
            {"op": "replace", "hold": 2, "operator": "op-1", "body": {"text": 5}},
            {"op": "replace", "hold": 2, "operator": "op-1", "body": {"text": "do this instead"}},
            {"op": "recv", "actor": "worker"},
            {"op": "approve", "hold": 2, "operator": "op-1"},
            {"op": "reject", "hold": 7, "operator": "op-1"},
            TASK,
            {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
            {"op": "approve", "hold": 3, "operator": "op-1"},
            TASK,
        ],
    },
    {
        "name": "journal down, recovery, and what the outage did",
        "ops": [
            START,
            {"op": "operator_stop", "operator": "op-1", "target": "reader", "level": "stop"},
            {"op": "journal", "broken": True},
            TASK,
            {"op": "recv", "actor": "worker"},
            {"op": "recover_journal", "operator": "op-1"},
            {"op": "journal", "broken": False},
            {"op": "recover_journal", "operator": "op-1"},
            {"op": "recover_journal", "operator": "op-1"},
            TASK,
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
            TASK,
        ],
    },
    {
        "name": "a stop that could not be recorded is owed",
        "policy": changed(
            stop__0={
                "when": {"budget": "messages", "over": 3, "window_ms": 60000},
                "target": "worker",
                "level": "emergency",
            }
        ),
        "ops": [
            START,
            REPORT,
            REPORT,
            REPORT,
            {"op": "journal", "fail_kind": "stop_effect"},
            REPORT,
            {"op": "journal", "broken": False},
            {"op": "recover_journal", "operator": "op-1"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
        ],
    },
    {
        "name": "every target of one stop is owed",
        "ops": [
            START,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", "operator": "op-1", "target": "@all", "level": "emergency"},
            {"op": "journal", "broken": False},
            {"op": "recover_journal", "operator": "op-1"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
        ],
    },
    {
        "name": "a start that cannot be recorded starts nothing",
        "ops": [
            {"op": "journal", "fail_kind": "actor_started"},
            START,
            {"op": "recv", "actor": "reader"},
            {"op": "journal", "broken": False},
            START,
            START,
            TASK,
        ],
    },
    {
        "name": "full stop latches and ends the run",
        "ops": [
            START,
            TASK,
            {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "emergency"},
            {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "stop"},
            {"op": "full_stop", "operator": "op-1", "via": "hotkey"},
            TASK,
            START,
            {"op": "reset_full_stop", "operator": "op-1"},
            {"op": "reset_full_stop", "operator": "op-1"},
            TASK,
            START,
            {"op": "recv", "actor": "worker"},
            TASK,
        ],
    },
    {
        "name": "full stop with the journal down is recorded later",
        "ops": [
            START,
            {"op": "journal", "broken": True},
            {"op": "full_stop", "operator": "op-1"},
            {"op": "reset_full_stop", "operator": "op-1"},
            {"op": "journal", "broken": False},
            {"op": "reset_full_stop", "operator": "op-1"},
            START,
        ],
    },
    {
        "name": "a stop from outside the kernel ends the run",
        "ops": [
            START,
            TASK,
            {"op": "watchdog_stop", "operator": "op-1", "via": "button"},
            {"op": "watchdog_reset"},
            {"op": "operator_resume", "operator": "op-1", "target": "@all"},
            TASK,
            START,
            {"op": "recv", "actor": "worker"},
        ],
    },
    {
        "name": "a full stop before any start",
        "ops": [{"op": "full_stop", "operator": "op-1"}, START, {"op": "reset_full_stop", "operator": "op-1"}, START],
    },
    {
        "name": "a full stop after a start that failed",
        "ops": [
            START,
            {"op": "full_stop", "operator": "op-1"},
            {"op": "reset_full_stop", "operator": "op-1"},
            {"op": "journal", "fail_kind": "policy_loaded"},
            START,
            {"op": "journal", "broken": False},
            {"op": "full_stop", "operator": "op-1", "via": "button"},
            {"op": "reset_full_stop", "operator": "op-1"},
            START,
        ],
    },
    {
        "name": "names too long for a record, and text that needs escaping",
        "ops": [
            START,
            {"op": "recv", "actor": "w" * 2000},
            {
                "op": "send",
                "from": "planner",
                "to": "worker",
                "schema": "task/1",
                "body": {"text": 'a\u0001"\\\n\t\u007f\u2028 ю'},
            },
            {"op": "send", "from": "planner", "to": "x" * 2000, "schema": "task/1", "body": {"text": "x"}},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": "y" * 2000},
            {"op": "signal", "actor": "worker", "signal": "note", "detail": "z" * 2000},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": "k" * 2000},
            {"op": "operator_stop", "operator": "o" * 2000, "target": "worker", "level": "pause"},
            {"op": "approve", "hold": 0, "operator": "o" * 2000},
            {"op": "reset_full_stop", "operator": "o" * 2000},
        ],
    },
    {
        "name": "a policy that fails the check does not start",
        "policy": changed(stop=[POLICY["stop"][1]]),
        "ops": [START, TASK],
    },
]


def nested(levels: int) -> object:
    value: object = 1
    for _ in range(levels):
        value = [value]
    return value


LONG, LONGER = "n" * 1024, "n" * 1025
WIDE, WIDER = "ю" * 1024, "ю" * 1025  # counted in characters, not bytes
OP = {"operator": "op-1"}
KEEPER = [*ACTORS, actor("keeper", "reactive", on_stop="hold", fallback="reflex-safe")]
TWO = [actor("a", outs={"t": "task/1"}), actor("b", "reactive", on_stop="hold", ins={"t": "task/1"})]
TWO_POLICY = {
    "version": 1,
    "schema": {"task/1": {"text": "str"}},
    "allow": {"message": [{"from": "a", "to": "b", "schema": "task/1", "hold": True}]},
}
TO_B = {"op": "send", "from": "a", "to": "b", "schema": "task/1", "body": {"text": "go"}}
ADD = {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}}
MEND = [{"op": "journal", "broken": False}, {"op": "recover_journal", **OP}]
RESUME_ALL = {"op": "operator_resume", **OP, "target": "@all"}
MS = 1_000_000

SCRIPTS += [
    {
        "name": "a call exactly one window old still counts",
        "ops": [START, REPORT, REPORT, REPORT, {**REPORT, "t": 2 * MS + 60_000 * MS}],
    },
    {
        "name": "a call one nanosecond older than the window does not",
        "ops": [START, REPORT, REPORT, REPORT, {**REPORT, "t": 2 * MS + 60_000 * MS + 1}, REPORT],
    },
    {
        "name": "two budgets on one counter keep what the longer window needs",
        "policy": changed(
            stop=[
                {"when": {"budget": "messages", "over": 100, "window_ms": 1000}, "target": "worker", "level": "stop"},
                *POLICY["stop"],
            ]
        ),
        "ops": [START, REPORT, REPORT, REPORT, {**REPORT, "t": 5000 * MS}],
    },
    {
        "name": "a step leaves nothing on the record until a budget stops the actor between two",
        "policy": changed(
            stop=[
                {"when": {"budget": "steps", "over": 3, "window_ms": 1000}, "target": "worker", "level": "pause"},
                *POLICY["stop"],
            ]
        ),
        "ops": [
            START,
            STEP,
            STEP,
            STEP,
            # The fourth is one too many: the actor is paused, and told so.
            STEP,
            STEP,
            REPORT,
            # Another actor's steps are its own.
            {"op": "step", "actor": "planner"},
            {"op": "operator_resume", "operator": "op", "target": "worker"},
            # Resumed, its budget starts afresh; and steps long ago are not counted.
            STEP,
            STEP,
            STEP,
            {**STEP, "t": 5000 * MS},
            STEP,
            REPORT,
        ],
    },
    {
        "name": "each budget on steps counts the actors it is for, each apart, and never a protected one",
        "policy": changed(
            stop=[
                {"when": {"budget": "steps", "over": 2, "window_ms": 3}, "target": "worker", "level": "pause"},
                {"when": {"budget": "steps", "over": 3, "window_ms": 60000}, "target": "planner", "level": "stop"},
                {"when": {"budget": "steps", "over": 5, "window_ms": 60000}, "target": "@all", "level": "pause"},
                *POLICY["stop"],
            ]
        ),
        "ops": [
            START,
            # The worker's own rule looks back three milliseconds: at this pace it is never over it,
            # and it is the rule for everyone that pauses it, at its sixth step.
            *[STEP] * 7,
            # The planner's own rule stops it at its fourth, before the rule for everyone would.
            *[{"op": "step", "actor": "planner"}] * 5,
            # The reader has only the rule for everyone.
            *[{"op": "step", "actor": "reader"}] * 7,
            # No rule stops a fallback or an operator, however many steps they take.
            *[{"op": "step", "actor": "reflex-safe"}] * 8,
            *[{"op": "step", "actor": "human"}] * 8,
            {"op": "operator_resume", "operator": "op", "target": "worker"},
            # Quickly, the worker's own rule is the one that pauses it.
            {**STEP, "t": 100 * MS},
            {**STEP, "t": 100 * MS},
            {**STEP, "t": 100 * MS},
            {**STEP, "t": 100 * MS},
        ],
    },
    {
        "name": "a step is asked by an actor that is there and running",
        "ops": [
            START,
            # No budget on steps: any number may be taken, and none is recorded.
            *[STEP] * 12,
            {"op": "step", "actor": "ghost"},
            {"op": "step", "actor": 7},
            {"op": "step"},
            {"op": "operator_stop", "operator": "op", "target": "worker", "level": "stop"},
            STEP,
            STEP,
            {"op": "step", "actor": "planner"},
            {"op": "full_stop", "operator": "op"},
            {"op": "step", "actor": "planner"},
        ],
    },
    {
        "name": "nesting is bounded at sixty-four levels",
        "ops": [
            START,
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": nested(63)}},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": nested(64)}},
            {"op": "tool_result", "actor": "worker", "call": 0, "result": nested(65)},
            {"op": "tool_result", "actor": "worker", "call": 0, "result": nested(64)},
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"k": nested(64)}},
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"k": nested(63)}},
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": nested(64)}},
        ],
    },
    {
        "name": "a name of 1024 characters is text, one of 1025 is not",
        "policy": HELD,
        "ops": [
            START,
            {"op": "recv", "actor": WIDE},
            {"op": "recv", "actor": WIDER},
            {"op": "send", "from": "planner", "to": LONG, "schema": "task/1", "body": {"text": "x"}},
            {"op": "send", "from": "planner", "to": LONGER, "schema": "task/1", "body": {"text": "x"}},
            {"op": "send", "from": "planner", "to": "worker", "schema": LONGER, "body": {"text": "x"}},
            {**TASK, "labels": [LONG]},
            {**TASK, "labels": [LONGER]},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": LONG},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": LONGER},
            {"op": "board_patch", "actor": "reader", "area": LONGER, "patch": {}},
            {"op": "tool_call", "actor": "worker", "tool": LONGER, "args": {}},
            {"op": "signal", "actor": "worker", "signal": LONGER},
            {"op": "signal", "actor": "worker", "signal": "note", "detail": LONG},
            {"op": "request_stop", "by": "planner", "target": LONGER, "level": "pause"},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": LONG},
        ],
    },
    {
        "name": "an operator's name of 1024 characters is text, one of 1025 is not",
        "policy": HELD,
        "ops": [
            START,
            TASK,
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
            {"op": "operator_resume", "operator": LONGER, "target": "worker"},
            {"op": "operator_resume", "operator": LONG, "target": "worker"},
            {"op": "operator_resume", **OP, "target": LONGER},
            {"op": "operator_stop", "operator": LONGER, "target": "worker", "level": "pause"},
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause", "why": LONGER},
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause", "why": LONG},
            {"op": "approve", "hold": 0, "operator": LONGER},
            {"op": "reject", "hold": 0, "operator": LONGER},
            {"op": "replace", "hold": 0, "operator": LONGER, "body": {"text": "x"}},
            {"op": "approve", "hold": 0, "operator": LONG},
            {"op": "recover_journal", "operator": LONGER},
            {"op": "recover_journal", **OP},
            {"op": "journal", "broken": True},
            TASK,
            {"op": "journal", "broken": False},
            {"op": "recover_journal", "operator": LONGER},
            {"op": "recover_journal", "operator": LONG},
            {"op": "full_stop", "operator": WIDER, "via": LONGER},
            {"op": "reset_full_stop", "operator": LONGER},
            START,
            {"op": "reset_full_stop", "operator": WIDE},
            START,
        ],
    },
    {
        "name": "holding is as firm as switched",
        "actors": KEEPER,
        "ops": [
            START,
            {"op": "journal", "broken": True},
            TASK,
            *MEND,
            {"op": "operator_stop", **OP, "target": "keeper", "level": "switch"},
            {"op": "operator_stop", **OP, "target": "keeper", "level": "pause"},
            {"op": "operator_stop", **OP, "target": "keeper", "level": "stop"},
        ],
    },
    {
        "name": "a read that could not be recorded leaves no label",
        "ops": [
            START,
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"k": 1}},
            {"op": "journal", "fail_kind": "board_read"},
            {"op": "board_read", "actor": "worker", "area": "notes", "key": "k"},
            *MEND,
            RESUME_ALL,
            ADD,
            {"op": "board_read", "actor": "worker", "area": "notes", "key": "k"},
            ADD,
        ],
    },
    {
        "name": "a replaced message keeps the labels of the one it replaces",
        "policy": HELD,
        "ops": [
            START,
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {}},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": "k"},
            {**TASK, "labels": ["mark"]},
            {"op": "replace", "hold": 0, **OP, "body": {"text": "instead"}},
            {"op": "recv", "actor": "worker"},
            ADD,
        ],
    },
    {
        "name": "holds and calls are numbered from one counter, and a failed record takes no number",
        "policy": HELD,
        "ops": [
            START,
            TASK,
            ADD,
            TASK,
            {"op": "tool_result", "actor": "worker", "call": 0, "result": 1},
            {"op": "approve", "hold": 1, **OP},
            {"op": "journal", "fail_kind": "tool_call"},
            ADD,
            *MEND,
            RESUME_ALL,
            ADD,
            {"op": "journal", "fail_kind": "message_held"},
            TASK,
            *MEND,
            RESUME_ALL,
            TASK,
            {"op": "journal", "fail_kind": "message_released"},
            {"op": "approve", "hold": 0, **OP},
            *MEND,
            RESUME_ALL,
            {"op": "recv", "actor": "worker"},
            {"op": "approve", "hold": 0, **OP},
            {"op": "recv", "actor": "worker"},
            {"op": "journal", "fail_kind": "delivered"},
            {"op": "approve", "hold": 2, **OP},
            {"op": "recv", "actor": "worker"},
            *MEND,
            RESUME_ALL,
            {"op": "recv", "actor": "worker"},
        ],
    },
    {
        "name": "a resume that could not be recorded resumes nobody, and nothing starts during an outage",
        "ops": [
            START,
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
            {"op": "journal", "fail_kind": "resumed"},
            {"op": "operator_resume", **OP, "target": "worker"},
            START,
            *MEND,
            REPORT,
            {"op": "operator_resume", **OP, "target": "worker"},
            REPORT,
        ],
    },
    {
        "name": "a held message whose receiver cannot take it is dropped for good",
        "policy": TWO_POLICY,
        "actors": TWO,
        "ops": [
            START,
            TO_B,
            TO_B,
            {"op": "journal", "broken": True},
            TO_B,
            *MEND,
            {"op": "approve", "hold": 0, **OP},
            {"op": "operator_resume", **OP, "target": "@all"},
            {"op": "approve", "hold": 0, **OP},
            {"op": "approve", "hold": 1, **OP},
            {"op": "recv", "actor": "b"},
        ],
    },
    {
        "name": "what a full stop cut short is recorded when the next run starts",
        "ops": [
            START,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "emergency"},
            {"op": "full_stop", **OP},
            {"op": "reset_full_stop", **OP},
            {"op": "journal", "broken": False},
            {"op": "journal", "fail_kind": "stop_refused"},
            {"op": "reset_full_stop", **OP},
            START,
            {"op": "journal", "broken": False},
            START,
            TASK,
        ],
    },
    {
        "name": "a stop that is owed keeps the level that was asked for",
        "ops": [
            START,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "switch"},
            {"op": "journal", "broken": False},
            {"op": "full_stop", **OP},
            {"op": "reset_full_stop", **OP},
            START,
        ],
    },
    {
        "name": "the first call of a stopped actor is recorded, its repeats are not",
        "ops": [
            START,
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
            REPORT,
            REPORT,
            {"op": "recv", "actor": "worker"},
            {"op": "operator_resume", **OP, "target": "worker"},
            REPORT,
            {"op": "operator_stop", **OP, "target": "worker", "level": "stop"},
            REPORT,
            ADD,
        ],
    },
    {
        "name": "time before zero is zero, and time may stand still or step back",
        "ops": [
            {**START, "t": -5},
            {
                "op": "board_patch",
                "actor": "planner",
                "area": "setpoint",
                "patch": {"value": 1},
                "t": -9223372036854775808,
            },
            {"op": "board_read", "actor": "reflex", "area": "setpoint", "t": 9223372036854775807},
            {**REPORT, "t": 9223372036854775807},
            {**REPORT, "t": 9223372036854775807},
            {**REPORT, "t": 9223372036854775807},
            {**REPORT, "t": 9223372036854775807},
            {"op": "board_patch", "actor": "planner", "area": "setpoint", "patch": {"value": 2}, "t": 7},
            {"op": "board_read", "actor": "reflex", "area": "setpoint", "t": 3},
            {"op": "full_stop", **OP, "t": -1},
        ],
    },
    {
        "name": "a call written the wrong way is not made",
        "policy": HELD,
        "ops": [
            START,
            TASK,
            ADD,
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "pause", "why": 5},
            {"op": "request_stop", "by": "planner", "target": "worker", "level": "nudge"},
            {"op": "request_stop", "by": "planner", "target": "worker"},
            {"op": "board_read", "actor": "planner", "area": "notes", "key": None},
            {**TASK, "labels": "ab"},
            {**TASK, "labels": [1]},
            {**TASK, "labels": None},
            {**TASK, "body": [1]},
            {"op": "send", "from": "planner", "to": "worker", "schema": "task/1"},
            {"op": "recv", "actor": 5},
            {"op": "recv"},
            {"op": "board_patch", "actor": "reader", "area": "notes", "patch": [["k", 1]]},
            {"op": "tool_call", "actor": "worker", "tool": "add", "args": []},
            {"op": "tool_result", "actor": "worker", "call": True, "result": 1},
            {"op": "tool_result", "actor": "worker", "call": 1.0, "result": 1},
            {"op": "tool_result", "actor": "worker", "call": -1, "result": 1},
            {"op": "tool_result", "actor": "worker", "call": 9223372036854775808, "result": 1},
            {"op": "tool_result", "actor": "worker", "call": 1},
            {"op": "approve", "hold": False, **OP},
            {"op": "approve", "hold": "0", **OP},
            {"op": "reject", "hold": 0, "operator": None},
            {"op": "replace", "hold": 0, **OP, "body": "x"},
            {"op": "operator_stop", **OP, "target": "worker", "level": 1},
            {"op": "operator_stop", **OP, "target": "worker", "level": "pause", "why": []},
            {"op": "operator_resume", **OP, "target": ["worker"]},
            {"op": "signal", "actor": "worker", "signal": "note", "detail": 1},
            {"op": "full_stop", "operator": 7},
            {"op": "full_stop", **OP, "via": 7},
            {"op": "watchdog_stop", "operator": None},
            {"op": "reset_full_stop"},
            {"op": "recover_journal", "operator": 5},
            {"op": "journal", "broken": "yes"},
            {"op": "journal", "fail_kind": 1},
            {"op": "dance"},
            {"op": 5},
            {},
            {"op": "tool_result", "actor": "worker", "call": 1, "result": None},
            {"op": "approve", "hold": 0, **OP},
        ],
    },
]

# Policies that the check must find fault with: only the findings are compared.
CHECKS: list[dict] = [
    {
        "name": "unknown actor in a message rule",
        "policy": changed(
            allow__message=[
                *POLICY["allow"]["message"],
                {"from": "ghost", "to": ["worker", "nobody"], "schema": "task/1"},
            ]
        ),
    },
    {
        "name": "unknown schema",
        "policy": changed(
            allow__message=[*POLICY["allow"]["message"], {"from": "planner", "to": "worker", "schema": "nope/1"}]
        ),
    },
    {
        "name": "no port",
        "policy": changed(
            allow__message=[*POLICY["allow"]["message"], {"from": "worker", "to": "planner", "schema": "task/1"}]
        ),
    },
    {
        "name": "shadowed rule",
        "policy": changed(
            allow__message=[
                *POLICY["allow"]["message"],
                {"from": "planner", "to": "worker", "schema": "task/1", "hold": True},
            ]
        ),
    },
    {
        "name": "duplicate area",
        "policy": changed(
            allow__board=[*POLICY["allow"]["board"], {"area": "notes", "write": "reader", "read": "worker"}]
        ),
    },
    {
        "name": "quarantined actor with a tool",
        "policy": changed(allow__tool=[*POLICY["allow"]["tool"], {"actor": ["reader", "@all"], "tool": "search"}]),
    },
    {
        "name": "quarantined actor requesting stops",
        "policy": changed(
            allow__stop_request=[
                {"from": ["reader", "planner"], "target": ["worker", "reflex-safe", "human", "@all"], "level": "pause"}
            ]
        ),
    },
    {
        "name": "quarantined actor with a stopping signal",
        "policy": changed(
            allow__signal=[
                *POLICY["allow"]["signal"],
                {"from": ["reader", "ghost"], "signal": "divergence"},
                {"from": "reader", "signal": "harmless"},
            ]
        ),
    },
    {
        "name": "stop rules on protected or missing targets",
        "policy": changed(
            stop=[
                *POLICY["stop"],
                {"when": {"signal": "x"}, "target": "reflex-safe", "level": "pause"},
                {"when": {"signal": "x"}, "target": "human", "level": "pause"},
                {"when": {"signal": "x"}, "target": "worker", "level": "switch"},
                {"when": {"signal": "x"}, "target": "ghost", "level": "switch"},
                {"when": {"signal": "x"}, "target": "@all", "level": "pause"},
            ]
        ),
    },
    {"name": "unbounded cycle", "policy": changed(stop=[POLICY["stop"][1]])},
    {
        "name": "a budget on all bounds every cycle",
        "policy": changed(
            stop__0={"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "@all", "level": "pause"}
        ),
    },
    {
        "name": "a budget of another kind bounds nothing",
        "policy": changed(
            stop__0={
                "when": {"budget": "tool_calls", "over": 3, "window_ms": 60000},
                "target": "worker",
                "level": "pause",
            }
        ),
    },
    {"name": "an empty policy allows nothing and passes", "policy": {"version": 1}},
    {
        "name": "overlapping rules that agree shadow nothing",
        "policy": changed(
            allow__message=[
                *POLICY["allow"]["message"],
                {"from": ["planner", "worker"], "to": "worker", "schema": "task/1"},
            ]
        ),
    },
    {
        "name": "a fallback does not bound a cycle",
        "actors": [
            actor("a", "fallback", ins={"t": "task/1"}, outs={"t": "task/1"}),
            actor("b", ins={"t": "task/1"}, outs={"t": "task/1"}),
            actor("c", on_stop="switch", fallback="b"),
            actor("d", fallback="nobody"),
        ],
        "policy": {
            "version": 1,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": [{"from": ["a", "b"], "to": ["a", "b"], "schema": "task/1"}]},
            "stop": [{"when": {"budget": "messages", "over": 1, "window_ms": 60000}, "target": "a", "level": "pause"}],
        },
    },
]

OP2 = {"operator": "op-2"}
PAUSE_WORKER = {"op": "operator_stop", **OP, "target": "worker", "level": "pause"}
BREAK = {"op": "journal", "broken": True}
WORKS = {"op": "journal", "broken": False}

SCRIPTS += [
    {
        "name": "the first refused call is recorded whatever the actor's state",
        "ops": [
            START,
            BREAK,
            TASK,
            *MEND,
            {"op": "recv", "actor": "holder"},
            {"op": "recv", "actor": "holder"},
            {"op": "recv", "actor": "reflex"},
            {"op": "recv", "actor": "reflex"},
            {"op": "operator_stop", **OP, "target": "worker", "level": "emergency"},
            {"op": "recv", "actor": "worker"},
            {"op": "recv", "actor": "worker"},
            {"op": "recv", "actor": "worker"},
        ],
    },
    {
        "name": "a refused call whose record failed is recorded the next time",
        "ops": [
            START,
            PAUSE_WORKER,
            {"op": "journal", "fail_kind": "denied"},
            REPORT,
            *MEND,
            REPORT,
            REPORT,
        ],
    },
    {
        "name": "a stopped actor is not resumed, and its refusal is not recorded twice",
        "ops": [
            START,
            {"op": "operator_stop", **OP, "target": "worker", "level": "stop"},
            REPORT,
            {"op": "operator_resume", **OP, "target": "worker"},
            RESUME_ALL,
            REPORT,
        ],
    },
    {
        "name": "a new run forgets who was refused in the last",
        "ops": [
            START,
            PAUSE_WORKER,
            REPORT,
            {"op": "full_stop", **OP},
            {"op": "reset_full_stop", **OP},
            START,
            PAUSE_WORKER,
            REPORT,
            REPORT,
        ],
    },
    {
        "name": "a start that fails partway through the late records loses none of them",
        "ops": [
            START,
            BREAK,
            TASK,
            {"op": "full_stop", **OP},
            {"op": "full_stop", **OP2, "via": "button"},
            WORKS,
            {"op": "reset_full_stop", **OP},
            {"op": "journal", "fail_kind": "stop_effect"},
            START,
            WORKS,
            {"op": "journal", "fail_kind": "full_stop"},
            START,
            WORKS,
            {"op": "journal", "fail_kind": "policy_loaded"},
            START,
            WORKS,
            START,
            START,
        ],
    },
    {
        "name": "a stop owed from an outage is recorded even when the outage already did as much",
        "ops": [
            START,
            REPORT,
            REPORT,
            REPORT,
            {"op": "journal", "fail_kind": "stop_effect"},
            REPORT,
            WORKS,
            {"op": "journal", "fail_kind": "stop_refused"},
            {"op": "recover_journal", **OP},
            *MEND,
            {"op": "recover_journal", **OP},
        ],
    },
    {
        "name": "several owed stops, some of which the outage already made",
        "ops": [
            START,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "switch"},
            *MEND,
            RESUME_ALL,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "stop"},
            *MEND,
        ],
    },
    {
        "name": "a recovery that fails among the owed stops still owes the rest",
        "ops": [
            START,
            {"op": "operator_stop", **OP, "target": "@all", "level": "pause"},
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "stop"},
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "recover_journal", **OP},
            *MEND,
        ],
    },
    {
        "name": "a recovery does not go ahead after a stop from outside",
        "ops": [
            START,
            {"op": "journal", "fail_kind": "stop_effect"},
            {"op": "operator_stop", **OP, "target": "@all", "level": "stop"},
            {"op": "watchdog_stop", **OP},
            WORKS,
            {"op": "recover_journal", **OP},
            {"op": "recover_journal", **OP},
            {"op": "reset_full_stop", **OP},
            START,
        ],
    },
    {
        "name": "nor after one whose latch was released from outside",
        "ops": [
            START,
            BREAK,
            TASK,
            {"op": "watchdog_stop", **OP},
            {"op": "watchdog_reset"},
            WORKS,
            {"op": "recover_journal", **OP},
            START,
            TASK,
        ],
    },
]

SCRIPTS += [
    {
        "name": "a request that could not be read as a call is a denial on the record",
        "policy": changed(
            stop=[
                *POLICY["stop"],
                {"when": {"budget": "denials", "over": 2, "window_ms": 60000}, "target": "@all", "level": "pause"},
            ]
        ),
        "ops": [
            START,
            {"op": "bad_request", "actor": "worker"},
            {"op": "bad_request", "actor": "nobody"},
            {"op": "bad_request", "actor": "worker"},
            {"op": "bad_request", "actor": "worker"},
            {"op": "bad_request", "actor": "worker"},
            {"op": "bad_request", "actor": "worker"},
            {"op": "bad_request"},
        ],
    },
]


SCRIPTS += exit_scripts(START, TASK, REPORT, POLICY, changed)
SCRIPTS += keep_scripts(START, TASK, REPORT, POLICY, changed)
SCRIPTS += model_scripts(START, TASK)
SCRIPTS += thing_scripts(START, POLICY, actor) + file_scripts(START, POLICY, actor)
SCRIPTS += label_scripts(START, POLICY, actor)
SCRIPTS += search_scripts(START, POLICY)
SCRIPTS += query_scripts(START, POLICY)
SCRIPTS += out_scripts(START, POLICY, actor) + vouch_scripts(START, POLICY, actor)

# Files of scripts, as text: what a reader must refuse, and what it must not.
UNREADABLE = [
    '{"a": 1}',
    "[-0]",
    "[-0.0]",
    "[-0e5]",
    '[{"policy": {"version": -0}}]',
    '[{"extra": [1, {"k": -0}]}]',
    "[1e400]",
    "[-1e400]",
    "[1" + "0" * 400 + "]",
    "[NaN]",
    "[Infinity]",
    "[-Infinity]",
    '["\\ud800"]',
    '[{"\\udfff": 1}]',
    "[" * 101 + "]" * 101,
    "[" * 100 + "1" + "]" * 100,
    "[" * 99 + '{"k": 1}' + "]" * 99,
    "[" * 130 + "]" * 130,
    "[1,]",
    "",
    "1",
    "[] []",
    '[{"a": 1, "a": 1}]',
    '[{"a": -0, "a": 1}]',
    '[{"a": "\\ud800", "a": 1}]',
    '[{"k": {"a": [], "b": 2, "a": []}}]',
    "[1e301]",
    "[-1e301]",
    "[1.0000001e300]",
    "[1.7976931348623157e308]",
    "[1" + "0" * 301 + "]",
    "[-1" + "0" * 301 + "]",
    "[17976931348623157" + "0" * 292 + "]",
]
READABLE = [
    "[]",
    "[0, 0.0, 1e2, -1, 1.5, 18446744073709551615, 18446744073709551616, 1" + "0" * 30 + ", 1e300, -1e300]",
    "[-9223372036854775808, -9223372036854775809, 1" + "0" * 300 + ", 9.99e299]",
    '[{"a": 1, "b": {"a": 1}}, [{"a": 1}, {"a": 1}]]',
    "[1.000000000000000074e300, -2.4703282292062328e-324, 4.9e-324, 0.1, 2.2250738585072011e-308]",
    '[{"ops": [{"op": "start", "t": 0}]}, "\\ud83d\\ude00", "ю", null, true]',
    "[" * 100 + "]" * 100,
    "[" * 99 + "1" + "]" * 99,
    "[" * 98 + '{"k": 1}' + "]" * 98,
]

CHECKS += loop_checks(POLICY, changed)
CHECKS += thing_checks(actor) + file_checks(actor) + label_checks(POLICY, actor)
CHECKS += search_checks(POLICY, ACTORS) + out_checks(POLICY, actor) + vouch_checks(POLICY, actor)
CHECKS += query_checks(POLICY, ACTORS)

CHECKS += [
    {
        "name": "keys given as null are keys not given",
        "actors": [*ACTORS, {"actor": {"id": "0", "class": "tool", "fallback": None}}, actor("a-_b", "tool")],
        "policy": {
            "version": 0,
            "schema": {"task/1": {"text": "str"}},
            "allow": {"message": None, "board": None, "tool": None, "signal": None, "stop_request": None},
            "stop": [
                {"when": {"signal": "divergence", "budget": None}, "target": "reflex", "level": "switch"},
                {
                    "when": {"budget": "messages", "over": 2, "window_ms": 5, "signal": None},
                    "target": "0",
                    "level": "stop",
                },
            ],
        },
    },
    {
        "name": "the largest numbers a budget may carry",
        "policy": changed(
            version=9223372036854775807,
            stop=[
                {
                    "when": {"budget": "messages", "over": 1000000, "window_ms": 31622400000},
                    "target": "@all",
                    "level": "pause",
                },
                {"when": {"budget": "denials", "over": 1, "window_ms": 1}, "target": "worker", "level": "emergency"},
            ],
        ),
    },
    {"name": "a stop rule with no stops listed", "policy": {"version": 1, "stop": None}},
]

# Policies that must be refused when parsed. Only that they are refused is compared.
B = {"budget": "messages", "over": 2, "window_ms": 1000}
MALFORMED: list[dict] = [
    {},
    {"version": True},
    {"version": 1.0},
    {"version": "1"},
    {"version": 1, "surprise": 1},
    {"version": 1, "schema": {"a": {"x": "complex"}}},
    {"version": 1, "schema": {"a": {"x": "float"}}},
    {"version": 1, "schema": {"a": "str"}},
    {"version": 1, "schema": []},
    {"version": 1, "allow": []},
    {"version": 1, "allow": {"email": []}},
    {"version": 1, "allow": {"message": [{"from": "a", "to": "b"}]}},
    {"version": 1, "allow": {"message": [{"from": [], "to": "b", "schema": "s"}]}},
    {"version": 1, "allow": {"message": [{"from": ["a", 1], "to": "b", "schema": "s"}]}},
    {"version": 1, "allow": {"message": [{"to": "b", "schema": "s"}]}},
    {"version": 1, "allow": {"message": "everything"}},
    {"version": 1, "allow": {"message": ["everything"]}},
    {"version": 1, "allow": {"message": [{"from": "a", "to": "b", "schema": "s", "hold": "false"}]}},
    {"version": 1, "allow": {"message": [{"from": "a", "to": "b", "schema": "s", "extra": 1}]}},
    {"version": 1, "allow": {"board": [{"area": "x", "write": "a", "read": "b", "mode": "stack"}]}},
    {"version": 1, "allow": {"board": [{"write": "a", "read": "b"}]}},
    {"version": 1, "allow": {"tool": [{"actor": "a"}]}},
    {"version": 1, "allow": {"tool": [{"actor": "a", "tool": "t", "returns_untrusted": 0}]}},
    {"version": 1, "allow": {"tool": [{"actor": "a", "tool": "t", "deny_untrusted": False}]}},
    {"version": 1, "allow": {"signal": [{"from": "a"}]}},
    {"version": 1, "allow": {"stop_request": [{"from": "a", "target": "b", "level": "nudge"}]}},
    {"version": 1, "allow": {"stop_request": [{"from": "a", "target": "b"}]}},
    {"version": 1, "stop": {}},
    {"version": 1, "stop": [{"target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": B, "level": "pause"}]},
    {"version": 1, "stop": [{"when": B, "target": "a"}]},
    {"version": 1, "stop": [{"when": B, "target": "a", "level": "nudge"}]},
    {"version": 1, "stop": [{"when": {**B, "extra": 1}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": 0}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": True}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": 2.0}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": 10**9}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {"budget": "messages", "over": 2}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "budget": "typo"}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "budget": ["messages"]}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {"signal": 3}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {"signal": "s", "over": 2}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {"signal": "s", "budget": "messages"}, "target": "a", "level": "pause"}]},
]


MALFORMED += [
    {"version": -1},
    {"version": 9223372036854775808},
    {"version": None},
    {"version": 1, "schema": None},
    {"version": 1, "allow": None},
    {"version": 1, "allow": {"message": [{"from": "a", "to": "b", "schema": "s", "hold": None}]}},
    {"version": 1, "stop": [{"when": {"signal": ""}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {"signal": "s", "window_ms": 5}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": 1000001}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "over": None}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": 0}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": 31622400001}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": 1.5}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": 5.0}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": "5"}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": True}, "target": "a", "level": "pause"}]},
    {"version": 1, "stop": [{"when": {**B, "window_ms": None}, "target": "a", "level": "pause"}]},
    {
        "version": 1,
        "stop": [{"when": {"budget": "messages", "over": 2, "window_s": 5}, "target": "a", "level": "pause"}],
    },
    {"version": 1, "stop": [{"when": {**B}, "target": "a", "level": None}]},
    {"version": 1, "stop": [{"when": {**B}, "target": None, "level": "pause"}]},
    [],
    None,
]

# Scripts that are not scripts.
MALFORMED += (
    thing_malformed()
    + file_malformed()
    + label_malformed(POLICY, actor)
    + search_malformed()
    + query_malformed()
    + out_malformed()
    + vouch_malformed()
)

MALFORMED_SCRIPTS: list = [
    {"policy": {"version": 1}, "actors": [], "ops": [{"op": "start"}]},
    {"policy": {"version": 1}, "actors": [], "ops": [{"op": "start", "t": 1.5}]},
    {"policy": {"version": 1}, "actors": [], "ops": [{"op": "start", "t": 9223372036854775808}]},
    {"policy": {"version": 1}, "actors": [], "ops": [{"op": "start", "t": True}]},
    {"policy": {"version": 1}, "actors": [], "ops": [{"op": "start", "t": "0"}]},
    {"policy": {"version": 1}, "actors": [], "ops": ["start"]},
    {"policy": {"version": 1}, "actors": [], "ops": {"op": "start", "t": 0}},
    {"policy": {"version": 1}, "actors": "abc", "ops": []},
    {"policy": {"version": 1}, "actors": {}, "ops": []},
    {"policy": {"version": 1}, "actors": None, "ops": []},
    [],
    "script",
    None,
]

# Actor sets that must be refused.
MALFORMED_ACTORS: list[list[dict]] = [
    [actor("a"), actor("a")],
    [{"actor": {"id": "Worker", "class": "tool"}}],
    [{"actor": {"id": "a:b", "class": "tool"}}],
    [{"actor": {"id": "a", "class": "wizard"}}],
    [{"actor": {"id": "a", "class": "tool", "role": 5}}],
    [{"actor": {"id": "a", "class": "tool", "on_stop": "explode"}}],
    [{"actor": {"id": "a", "class": "tool", "fallback": 3}}],
    [{"actor": {"id": "a", "class": "tool"}, "about": {"can": ["x"]}}],
    [{"actor": {"id": "a", "class": "tool"}, "io": {"reads_untrusted": 1}}],
    [{"actor": {"id": "a", "class": "tool"}, "ports": {"in": {"p": 1}}}],
    [{"actor": {"id": "a", "class": "tool"}, "extra": {}}],
    [{"ports": {}}],
    [{"actor": {"id": "-a", "class": "tool"}}],
    [{"actor": {"id": "_a", "class": "tool"}}],
    [{"actor": {"id": "", "class": "tool"}}],
    [{"actor": {"id": "a", "class": "tool", "on_stop": None}}],
    [{"actor": {"id": "a", "class": "tool"}, "ports": None}],
    [{"actor": {"id": "a", "class": "tool"}, "io": None}],
    [{"actor": {"id": "a", "class": "tool", "role": None}}],
    ["a"],
    [None],
]


def build() -> dict:
    scripts = []
    for script in SCRIPTS:
        full = {
            "name": script["name"],
            "policy": script.get("policy", POLICY),
            "actors": script.get("actors", ACTORS),
            "ops": timed(script["ops"]),
        }
        scripts.append({**full, "expect": run_script(full)})
    checks = []
    for item in CHECKS:
        full = {"name": item["name"], "policy": item["policy"], "actors": item.get("actors", ACTORS), "ops": []}
        result = run_script(full)
        checks.append({**full, "expect": {"policy": result["policy"], "findings": result["findings"]}})
    malformed = []
    for policy in MALFORMED:
        result = run_script({"policy": policy, "actors": [], "ops": []})
        if result != {"policy": "invalid"}:
            raise SystemExit(f"expected this policy to be refused: {policy}")
        malformed.append(policy)
    for actors in MALFORMED_ACTORS:
        if run_script({"policy": {"version": 1}, "actors": actors, "ops": []}) != {"actors": "invalid"}:
            raise SystemExit(f"expected these actors to be refused: {actors}")
    for script in MALFORMED_SCRIPTS:
        if run_script(script) != {"script": "invalid"}:
            raise SystemExit(f"expected this script to be refused: {script}")
    for text in UNREADABLE:
        try:
            load_scripts(text)
        except ValueError:
            continue
        raise SystemExit(f"expected this file to be refused: {text[:60]}")
    for text in READABLE:
        load_scripts(text)
    return {
        "format": 1,
        "unreadable": UNREADABLE,
        "readable": READABLE,
        "malformed_scripts": MALFORMED_SCRIPTS,
        "scripts": scripts,
        "checks": checks,
        "malformed": malformed,
        "malformed_actors": MALFORMED_ACTORS,
    }


MAX_FILE_BYTES = 56_000


def one_line(value: object) -> str:
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def a_file(parts: dict[str, list]) -> str:
    """One object, one item of each list per line, so a change shows as changed lines."""
    lists = [f'"{key}":[\n' + ",\n".join(one_line(item) for item in items) + "\n]" for key, items in parts.items()]
    return '{"format":1,\n' + ",\n".join(lists) + "}\n"


# What is spread over several files, in order.
SPREAD = ("scripts", "checks", "malformed")


def files() -> dict[str, str]:
    """The vector files by name. Scripts and checks are spread over several, in order, to keep each one small."""
    data = build()
    out: dict[str, str] = {}
    for key in SPREAD:
        batch: list = []
        count = 0
        for item in [*data[key], None]:
            if batch and (item is None or len(a_file({key: [*batch, item]}).encode("utf-8")) > MAX_FILE_BYTES):
                count += 1
                out[f"kernel-{key}-{count:02}.json"] = a_file({key: batch})
                batch = []
            batch.append(item)
    out["kernel-refused.json"] = a_file({key: data[key] for key in data if key not in ("format", *SPREAD)})
    return out


def read_vectors(folder: Path = OUT) -> dict:
    """Everything in the vector files, as one table."""
    data: dict = {"format": 1, **{key: [] for key in SPREAD}}
    for path in sorted(folder.glob("kernel-*.json")):
        part = json.loads(path.read_text(encoding="utf-8"))
        for key in SPREAD:
            data[key] += part.pop(key, [])
        data.update(part)
    return data


MANIFEST = OUT / "MANIFEST.sha256"


def manifest(texts: dict[str, str]) -> str:
    """One line per vector file: its SHA-256 and its name."""
    lines = [f"{hashlib.sha256(text.encode('utf-8')).hexdigest()}  {name}" for name, text in sorted(texts.items())]
    return "\n".join(lines) + "\n"


def main() -> int:
    wanted = files()
    pinned = MANIFEST.read_text(encoding="utf-8") if MANIFEST.exists() else ""
    if "--check" in sys.argv:
        if manifest(wanted) != pinned:
            print("the reference kernel no longer writes the vectors that vectors/MANIFEST.sha256 pins;")
            print("if the change is meant, run tools/gen_vectors.py and commit the manifest")
            return 1
        print("the vectors are what the manifest pins")
        return 0
    OUT.mkdir(exist_ok=True)
    for path in OUT.glob("kernel-*.json"):
        if path.name not in wanted:
            path.unlink()
    for name, text in wanted.items():
        (OUT / name).write_text(text, encoding="utf-8", newline="\n")
    data = read_vectors()
    counts = f"{len(data['scripts'])} scripts, {len(data['checks'])} checks, {len(data['malformed'])} malformed"
    print(f"wrote {len(wanted)} files: {counts}")
    if "--files" in sys.argv:
        if manifest(wanted) != pinned:
            print("they are not what vectors/MANIFEST.sha256 pins")
            return 1
        return 0
    if manifest(wanted) != pinned:
        MANIFEST.write_text(manifest(wanted), encoding="utf-8", newline="\n")
        print("the manifest changed: commit vectors/MANIFEST.sha256")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
