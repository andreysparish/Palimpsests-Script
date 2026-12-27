"""Scripts for `tools/gen_vectors.py`: a thing written out that waits for an operator.

Kept apart only to keep each file of the tools small.
"""

from __future__ import annotations

import copy
from collections.abc import Callable

from vectors_labels import label_parts
from vectors_things import MEND, OP, arrive, d, drop, emit, put, recv

TASK = {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "go"}}
REPORT = {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}}


def approve(hold: object, operator: object = "op-1") -> dict:
    return {"op": "approve", "hold": hold, "operator": operator}


def reject(hold: object, operator: object = "op-1") -> dict:
    return {"op": "reject", "hold": hold, "operator": operator}


def out_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """Rules that hold what is written out for an operator: of one that carries a mark, and of anyone."""
    held, actors = label_parts(policy, actor)
    held["allow"]["file_out"] = [
        # The worker's text goes out as it is until the worker carries the mark: then the next rule holds it.
        {"actor": "worker", "types": "text/*", "max_bytes": 50, "not_with": "secret"},
        {"actor": "worker", "types": "text/*", "max_bytes": 50, "hold": True},
        # Whatever the planner writes out waits.
        {"actor": "planner", "types": ["text/*", "image/png"], "max_bytes": 50, "hold": True},
        {"actor": "worker", "types": "application/pdf", "max_bytes": 50, "hold": False},
    ]
    held["allow"]["thing"].append({"actor": "worker", "types": "text/plain", "max_bytes": 10})
    return held, actors


def out_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    START = start
    POLICY, ACTORS = out_parts(policy, actor)
    spent = copy.deepcopy(POLICY)
    spent["stop"].append(
        {"when": {"budget": "files_out", "over": 2, "window_ms": 1000}, "target": "planner", "level": "pause"}
    )
    return [
        {
            "name": "a thing its rule holds is written out when an operator lets it go, and not before",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                put("planner", 5, "text/plain", 10),
                # Held: a number is given, and nothing is written.
                emit("planner", "plan.txt", 5),
                # The same again is another hold: each is answered by itself.
                emit("planner", "plan.txt", 5),
                approve(0),
                # Answered, it is held no longer.
                approve(0),
                reject(0),
                reject(1),
                reject(1),
                approve(1),
                # A held thing is not a message: there is nothing to put in its place.
                emit("planner", "plan.txt", 5),
                {"op": "replace", "hold": 2, **OP, "body": {"text": "x"}},
                # An answer is to a hold that is one.
                approve(99),
                reject(99),
                approve(-1),
                # An operator's name is text of no more than a text's length.
                approve(2, "o" * 1025),
                reject(2, "o" * 1025),
                # Written under the name beside the first, which is taken.
                approve(2, "o" * 1024),
                # One that carries no mark goes by the rule that holds nothing.
                put("worker", 6, "text/plain", 10),
                emit("worker", "w.txt", 6),
                put("worker", 7, "application/pdf", 10),
                emit("worker", "paper.pdf", 7),
                # Larger than its rule allows, not the actor's, or a name that is none: refused as before,
                # and nothing is held.
                put("planner", 8, "image/png", 60),
                emit("planner", "plan.png", 8),
                emit("planner", "../plan.txt", 5),
                emit("planner", "plan.txt", 6),
            ],
        },
        {
            "name": "a held thing leaves as it was asked for: what its actor comes to carry or do after is not its own",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                arrive("notes.md", 1, "text/markdown", 20),
                recv("worker"),
                # The worker carries the mark now: the first rule passes it over, the second holds.
                emit("worker", "copy.md", 1),
                # A held message and a held thing are numbered together.
                REPORT,
                emit("worker", "copy.md", 1),
                approve(1),
                # The worker is handed more, and lets go of the thing: what waits is as it was asked for.
                {**TASK, "labels": ["later"]},
                recv("worker"),
                drop("worker", 1),
                approve(0),
                # Its actor paused, and then ended: an operator has looked at the thing itself.
                {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
                approve(2),
                put("planner", 5, "image/png", 10),
                emit("planner", "plan.png", 5),
                {"op": "actor_exit", "actor": "planner", "reason": "ended"},
                approve(3),
            ],
        },
        {
            "name": "a held thing and a journal that fails: nothing leaves that is not on the record",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                put("planner", 5, "text/plain", 10),
                # Not recorded as held, it is not held: the number is not used up.
                {"op": "journal", "fail_kind": "file_out_held"},
                emit("planner", "plan.txt", 5),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                emit("planner", "plan.txt", 5),
                emit("planner", "second.txt", 5),
                emit("planner", "third.txt", 5),
                # The letting go not recorded: nothing is seen, and it stays held.
                {"op": "journal", "fail_kind": "file_out_released"},
                approve(0),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                # That it left not recorded: nothing is seen, and it stays held.
                {"op": "journal", "fail_kind": "thing_left"},
                approve(0),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                approve(0),
                {"op": "journal", "fail_kind": "file_out_rejected"},
                reject(1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                reject(1),
                # The file not made ready, or not let be seen: the same.
                emit("planner", "fourth.txt", 5),
                {"op": "journal", "fail_leave": True},
                approve(3),
                *MEND,
                {"op": "journal", "fail_leave": False},
                {"op": "operator_resume", **OP, "target": "@all"},
                {"op": "journal", "fail_left": True},
                approve(3),
                *MEND,
                {"op": "journal", "fail_left": False},
                {"op": "operator_resume", **OP, "target": "@all"},
                approve(3),
                # A journal that takes nothing: not let go, and held still.
                {"op": "journal", "broken": True},
                approve(2),
                reject(2),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                approve(2),
            ],
        },
        {
            "name": "a held thing that cannot be written out when it is let go is held no longer, and the run goes on",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                put("planner", 5, "text/plain", 10),
                emit("planner", "plan.txt", 5),
                emit("planner", "plan.txt", 5),
                # Its actor lets go of it: it waits all the same.
                drop("planner", 5),
                # Not there to be written, or nowhere to write it: said on the record, by whom it was let go.
                {"op": "journal", "no_leave": True},
                approve(0),
                approve(0),
                # For the actor itself that is the run's failing, as it was.
                {"op": "journal", "no_leave": False},
                approve(1),
                put("worker", 7, "application/pdf", 10),
                {"op": "journal", "no_leave": True},
                emit("worker", "paper.pdf", 7),
            ],
        },
        {
            "name": "after a full stop nothing that was held is written out",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                put("planner", 5, "text/plain", 10),
                emit("planner", "plan.txt", 5),
                {"op": "full_stop", **OP, "via": "console"},
                approve(0),
                reject(0),
            ],
        },
        {
            "name": "a thing that is held was asked for: it counts as one written out",
            "policy": spent,
            "actors": ACTORS,
            "ops": [
                START,
                put("planner", 5, "text/plain", 10),
                emit("planner", "a.txt", 5),
                emit("planner", "b.txt", 5),
                emit("planner", "c.txt", 5),
                # Paused for asking so often; what it asked for before waits still, and is answered.
                emit("planner", "d.txt", 5),
                approve(1),
                reject(0),
            ],
        },
    ]


def out_checks(policy: dict, actor: Callable[..., dict]) -> list[dict]:
    POLICY, ACTORS = out_parts(policy, actor)
    # A mark is not a way out of being held: what the second rule holds, a third lets out unheld.
    weaker = copy.deepcopy(POLICY)
    weaker["allow"]["file_out"][1] |= {"not_with": "client:*"}
    weaker["allow"]["file_out"].append({"actor": ["worker", "holder"], "types": "*/*", "max_bytes": 5})
    # Rules for other actors, or for kinds that never meet, are not such a way out.
    apart = copy.deepcopy(POLICY)
    apart["allow"]["file_out"][1] |= {"not_with": "client:*"}
    apart["allow"]["file_out"] += [
        {"actor": "holder", "types": "text/*", "max_bytes": 5},
        {"actor": "worker", "types": "image/*", "max_bytes": 5},
    ]
    # One that holds after one that holds: nothing is let out unheld.
    both = copy.deepcopy(apart)
    # (Nor does one that holds larger things than the one before it.)
    both["allow"]["file_out"].append({"actor": "worker", "types": "text/plain", "max_bytes": 51, "hold": True})
    # The rule next after the one that holds, and of a narrower kind than it, is such a way out too.
    narrower = copy.deepcopy(POLICY)
    narrower["allow"]["file_out"][1] = {"actor": "worker", "types": "*/*", "max_bytes": 50, "hold": True}
    narrower["allow"]["file_out"][1] |= {"not_with": "client:*"}
    narrower["allow"]["file_out"][2] = {"actor": "worker", "types": "text/plain", "max_bytes": 5}
    # One that holds whoever asks passes no one over: a rule after it for nothing larger is never come to.
    whoever = copy.deepcopy(POLICY)
    whoever["allow"]["file_out"].append({"actor": "worker", "types": "text/*", "max_bytes": 50})
    # Size is not a way out either: made larger, a thing would go by the later rule that takes larger ones.
    larger = copy.deepcopy(POLICY)
    larger["allow"]["file_out"].append({"actor": "worker", "types": "text/plain", "max_bytes": 51})
    # Both at once: for a mark, and for size.
    twice = copy.deepcopy(POLICY)
    twice["allow"]["file_out"][1] |= {"not_with": "client:*"}
    twice["allow"]["file_out"].append({"actor": "worker", "types": "text/*", "max_bytes": 100})
    none = copy.deepcopy(POLICY)
    for rule in none["allow"]["file_out"]:
        rule.pop("hold", None)
    return [
        {
            "name": "a policy that holds what is written out is not the policy that does not",
            "policy": POLICY,
            "actors": ACTORS,
        },
        {"name": "a policy that says of nothing written out that it is held", "policy": none, "actors": ACTORS},
        {"name": "a mark is not a way out of a thing being held for an operator", "policy": weaker, "actors": ACTORS},
        {
            "name": "rules for others, or for kinds that never meet, let nothing held out",
            "policy": apart,
            "actors": ACTORS,
        },
        {"name": "a rule that holds after one that holds lets nothing out unheld", "policy": both, "actors": ACTORS},
        {
            "name": "the rule next after one that holds, of a narrower kind, is a way out",
            "policy": narrower,
            "actors": ACTORS,
        },
        {
            "name": "a rule after one that holds whoever asks is no way out for a mark",
            "policy": whoever,
            "actors": ACTORS,
        },
        {"name": "a thing made larger is not let out unheld by a later rule", "policy": larger, "actors": ACTORS},
        {"name": "a way out for a mark and for size is found as both", "policy": twice, "actors": ACTORS},
    ]


def out_malformed() -> list[dict]:
    small = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "task/1"}],
            "file_out": [{"actor": "a", "types": "text/plain", "max_bytes": 9}],
        },
    }
    wrong = []
    for value in ("yes", 1, 0, None, [], ["true"], {"hold": True}, "true"):
        changed = copy.deepcopy(small)
        changed["allow"]["file_out"][0]["hold"] = value
        wrong.append(changed)
    return wrong


__all__ = ["d", "out_checks", "out_malformed", "out_scripts"]
