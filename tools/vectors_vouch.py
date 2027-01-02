"""Scripts for `tools/gen_vectors.py`: an operator vouching for what is held, and taking marks off it.

Kept apart only to keep each file of the tools small.
"""

from __future__ import annotations

import copy
from collections.abc import Callable

from vectors_labels import label_parts
from vectors_things import MEND, OP, arrive, d, emit, recv

TASK = {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "go"}}
REPORT = {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}}
FILE = ["client:acme", "secret", "untrusted:@in"]


def vouch(hold: object, *labels: object, operator: object = "op-1") -> dict:
    return {"op": "vouch", "hold": hold, "operator": operator, "labels": list(labels)}


def vouch_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """Rules that hold what a marked actor sends or writes out, and say what an operator may take off it."""
    vouched, actors = label_parts(policy, actor)
    vouched["allow"]["message"] = [
        {"from": "planner", "to": "worker", "schema": "task/1"},
        {"from": "worker", "to": "planner", "schema": "report/1", "not_with": "secret"},
        # What the worker's own file marked it with may be taken off; that it is from outside may not.
        {"from": "worker", "to": "planner", "schema": "report/1", "hold": True, "vouch": ["secret", "client:*"]},
        *[rule for rule in vouched["allow"]["message"] if rule["schema"] not in ("task/1", "report/1")],
    ]
    # A message that names a thing, held as the worker's reports are.
    for rule in vouched["allow"]["message"]:
        if (rule["from"], rule["to"], rule["schema"]) == ("worker", "planner", "any/1"):
            rule |= {"hold": True, "vouch": ["secret"]}
    vouched["allow"]["file_out"] = [
        {"actor": "worker", "types": "text/*", "max_bytes": 50, "not_with": "secret"},
        {"actor": "worker", "types": "text/*", "max_bytes": 50, "hold": True, "vouch": ["secret", "client:*"]},
        # Held, with nothing an operator may take off.
        {"actor": "planner", "types": "text/*", "max_bytes": 50, "hold": True},
    ]
    return vouched, actors


def vouch_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    START = start
    POLICY, ACTORS = vouch_parts(policy, actor)
    marked = [START, arrive("notes.md", 1, "text/markdown", 20), recv("worker")]
    return [
        {
            "name": "an operator vouches for a held message, and the marks named are not handed on with it",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                *marked,
                # Held: the worker carries what its file was marked with.
                REPORT,
                REPORT,
                REPORT,
                # Not ones the message carries, not ones the rule lets be taken off, none, or one twice:
                # nothing is taken off, and it stays held.
                vouch(0, "other"),
                vouch(0, "untrusted:@in"),
                vouch(0, "secret", "untrusted:@in"),
                vouch(0),
                vouch(0, "secret", "secret"),
                vouch(0, "x" * 1025),
                vouch(0, "secret", operator="o" * 1025),
                vouch(99, "secret"),
                # Taken off: the planner is handed what is left, and carries that.
                vouch(0, "secret", 5),
                vouch(0, "secret", "client:acme"),
                vouch(0, "secret"),
                # One of them only: the rest goes on with the message. It is handed over after the first.
                vouch(1, "client:acme"),
                recv("planner"),
                # Carrying no mark its own rule for files names, the planner's file waits as before.
                {"op": "put", "actor": "planner", "digest": "0" * 64, "type": "text/plain", "size": 5},
                emit("planner", "plan.txt", "0" * 64),
                recv("planner"),
                # The worker carries what it carried: what it sends next is held as before.
                REPORT,
                {"op": "approve", "hold": 2, **OP},
                {"op": "reject", "hold": 4, **OP},
                # A message that names a thing: what the thing holds was not shown, and it is not vouched for.
                {"op": "send", "from": "worker", "to": "planner", "schema": "any/1", "body": {"it": d(1)}},
                vouch(5, "secret"),
                {"op": "approve", "hold": 5, **OP},
                # A rule that names nothing to take off lets nothing be taken off.
                vouch(3, "untrusted:@in"),
                vouch(3, "secret"),
                {"op": "approve", "hold": 3, **OP},
            ],
        },
        {
            "name": "an operator vouches for a held thing, and it is recorded as leaving without the marks named",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                *marked,
                emit("worker", "copy.md", 1),
                emit("worker", "copy.md", 1),
                emit("worker", "copy.md", 1),
                vouch(0, "nothing"),
                vouch(0, "secret", operator="o" * 1025),
                # In whatever order they are named, they are recorded in one.
                vouch(0, *reversed(FILE)),
                vouch(0, "secret", "client:acme"),
                vouch(0, "secret"),
                vouch(1, "client:acme"),
                # Not there to be written: held no longer, on the record, with nothing taken off.
                {"op": "journal", "no_leave": True},
                vouch(2, "secret"),
                vouch(2, "secret"),
            ],
        },
        {
            "name": "vouching and a journal that fails, a full stop, a receiver that is gone",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                *marked,
                REPORT,
                REPORT,
                emit("worker", "copy.md", 1),
                {"op": "journal", "fail_kind": "message_vouched"},
                vouch(0, "secret"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                vouch(0, "secret"),
                {"op": "journal", "fail_kind": "file_out_vouched"},
                vouch(2, "secret"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                vouch(2, "secret"),
                # Refused, and that not recorded: held still.
                {"op": "journal", "fail_kind": "denied"},
                vouch(1, "untrusted:@in"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                REPORT,
                emit("worker", "copy.md", 1),
                {"op": "operator_stop", **OP, "target": "planner", "level": "stop"},
                # Its receiver stopped and the marks not ones to take off: refused as that, and held still.
                vouch(3, "untrusted:@in"),
                # Its receiver stopped: dropped as an approval would drop it, with nothing taken off.
                vouch(1, "secret"),
                REPORT,
                # With the journal down nothing leaves; after a full stop nothing is let go.
                {"op": "journal", "broken": True},
                vouch(4, "secret"),
                *MEND,
                {"op": "full_stop", **OP, "via": "console"},
                vouch(4, "secret"),
                vouch(3, "secret"),
            ],
        },
    ]


def vouch_checks(policy: dict, actor: Callable[..., dict]) -> list[dict]:
    POLICY, ACTORS = vouch_parts(policy, actor)
    none = copy.deepcopy(POLICY)
    for rule in none["allow"]["message"] + none["allow"]["file_out"]:
        rule.pop("vouch", None)
    only_files = copy.deepcopy(none)
    only_files["allow"]["file_out"][1]["vouch"] = ["secret"]
    # Marks nothing is marked with, named to be taken off: found as those named to pass over are.
    typo = copy.deepcopy(POLICY)
    typo["allow"]["message"][2]["vouch"] = ["secert", "client:*"]
    typo["allow"]["file_out"][1]["vouch"] = "nothing:*"
    return [
        {"name": "marks named to be vouched for that nothing is marked with", "policy": typo, "actors": ACTORS},
        {
            "name": "a policy that lets marks be vouched for is not the policy that does not",
            "policy": POLICY,
            "actors": ACTORS,
        },
        {"name": "a policy that lets nothing be vouched for", "policy": none, "actors": ACTORS},
        {"name": "a policy that lets a thing be vouched for and no message", "policy": only_files, "actors": ACTORS},
    ]


def vouch_malformed() -> list[dict]:
    small = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "task/1", "hold": True}],
            "file_out": [{"actor": "a", "types": "text/plain", "max_bytes": 9, "hold": True}],
        },
    }
    wrong = []
    for kind in ("message", "file_out"):
        outside = [
            "*",
            "u*",
            "untrusted:*",
            "untrusted:@in",
            "untrusted:tool:*",
            ["secret", "untrusted*"],
            "untrusted:",
        ]
        for value in ("", "a*b", "*a", ["ok", ""], [], ["x"] * 33, 5, [5], "x" * 201, {"a": 1}, True, *outside):
            changed = copy.deepcopy(small)
            changed["allow"][kind][0]["vouch"] = value
            wrong.append(changed)
        # Only what waits for an operator is vouched for.
        for hold in (False, None):
            changed = copy.deepcopy(small)
            changed["allow"][kind][0] |= {"vouch": "secret", "hold": hold}
            if hold is None:
                del changed["allow"][kind][0]["hold"]
            wrong.append(changed)
    return wrong
