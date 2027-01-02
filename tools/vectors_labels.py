"""Scripts for `tools/gen_vectors.py`: what an actor carries, and what that keeps it from.

Kept apart only to keep each file of the tools small. The scripts are built
from the pieces the generator and the scripts of files already have.
"""

from __future__ import annotations

import copy
from collections.abc import Callable

from vectors_things import arrive, d, emit, file_parts, put, recv

TASK = {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "go"}}
REPORT = {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}}


def label_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """Files that come in marked, and rules that pass over one who carries a mark."""
    marked, actors = file_parts(policy, actor)
    marked["allow"]["file_in"][0] |= {"labels": ["secret", "client:acme"]}
    # Each file is marked by the rule it came in by; a label may be as long as a label can.
    # (Its length is counted in letters, whatever they take to write.)
    marked["allow"]["file_in"][1] |= {"labels": "é" * 200}
    marked["allow"]["file_out"] = [
        {"actor": "worker", "types": "text/*", "max_bytes": 50, "not_with": "secret"},
        # Rules for other sizes and other kinds: what they name is not what keeps a thing of this one back.
        {"actor": "worker", "types": "text/*", "max_bytes": 5, "not_with": "client:*"},
        {"actor": "worker", "types": "image/png", "max_bytes": 50, "not_with": "untrusted:*"},
        # Any mark at all: one that carries none is not passed over.
        {"actor": "planner", "types": "text/*", "max_bytes": 50, "not_with": "*"},
        {"actor": "worker", "types": "application/pdf", "max_bytes": 50},
    ]
    for one in actors:
        if one["actor"]["id"] == "holder":
            one["ports"]["in"]["r"] = "report/1"
        if one["actor"]["id"] == "reader":
            one["ports"]["out"]["r"] = "report/1"
    marked["allow"]["message"] = [
        {"from": "planner", "to": "worker", "schema": "task/1", "not_with": "untrusted:*"},
        # The first passes over one that carries the mark; the second holds what it sends for an operator.
        {"from": "worker", "to": "planner", "schema": "report/1", "not_with": ["secret"]},
        {"from": "worker", "to": "planner", "schema": "report/1", "hold": True},
        *[rule for rule in marked["allow"]["message"] if rule["schema"] not in ("task/1", "report/1")],
    ]
    return marked, actors


def label_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    START = start
    POLICY, ACTORS = label_parts(policy, actor)
    no_hold = copy.deepcopy(POLICY)
    # Two rules that the same mark keeps the worker from: the mark is said once. And rules for another
    # schema, another receiver and another sender: what they name is not what keeps this message back.
    no_hold["allow"]["message"][2] = {**no_hold["allow"]["message"][1], "not_with": ["secret", "s*"]}
    for rule in no_hold["allow"]["message"]:
        if (rule["from"], rule["schema"]) == ("worker", "any/1"):
            rule["not_with"] = "client:*"
    no_hold["allow"]["message"] += [
        {"from": "worker", "to": "holder", "schema": "report/1", "not_with": "client:*"},
        {"from": "reader", "to": "planner", "schema": "report/1", "not_with": "untrusted:*"},
    ]
    return [
        {
            "name": "what an actor was handed keeps it from writing where a rule says one that carries it may not",
            "policy": POLICY,
            "actors": ACTORS,
            "ops": [
                START,
                # Carrying nothing, each goes by the first rule that fits: also one that names every mark.
                put("planner", 5, "text/plain", 10),
                emit("planner", "plan.txt", 5),
                TASK,
                REPORT,
                # A mark is the one a rule names, or begins as the rule's does before its `*`: not one like it.
                {**REPORT, "labels": ["secretly", "a-secret", "client", "Secret", "SECRET", "secret "]},
                recv("planner"),
                recv("planner"),
                recv("worker"),
                # The planner was handed marks the sender said: no rule names them but the one that names all.
                emit("planner", "plan-marked.txt", 5),
                # A file comes in marked: as from outside, and as what its rule says.
                arrive("notes.md", 1, "text/markdown", 20),
                recv("worker"),
                # The worker carries the marks now. No rule lets what it has out, and the marks that keep it are said.
                emit("worker", "copy.md", 1),
                # What it sends is passed over by the first rule and held by the second.
                REPORT,
                # A mark the sender itself says the message has counts as one it carries.
                {**TASK, "labels": ["untrusted:said"]},
                {"op": "approve", "hold": 0, "operator": "op-1"},
                recv("planner"),
                # The planner was handed what the worker carried: it carries it too.
                emit("planner", "plan-again.txt", 5),
                TASK,
                # A rule that names no marks is as it was.
                put("worker", 7, "application/pdf", 10),
                emit("worker", "paper.pdf", 7),
                arrive("contract.pdf", 9, "application/pdf", 10),
                recv("holder"),
            ],
        },
        {
            "name": "with no rule after the one that passes it over, what a marked actor sends is refused",
            "policy": no_hold,
            "actors": ACTORS,
            "ops": [
                START,
                arrive("notes.md", 1, "text/markdown", 20),
                REPORT,
                recv("worker"),
                REPORT,
                {**REPORT, "to": "nobody"},
                {**REPORT, "schema": "task/1"},
                emit("worker", "copy.md", d(1)),
                emit("worker", "copy.md", d(2)),
            ],
        },
    ]


def label_checks(policy: dict, actor: Callable[..., dict]) -> list[dict]:
    POLICY, ACTORS = label_parts(policy, actor)
    shadowed = copy.deepcopy(POLICY)
    del shadowed["allow"]["message"][1]["not_with"]
    only_in = copy.deepcopy(POLICY)
    for rule in only_in["allow"]["message"] + only_in["allow"]["file_out"]:
        rule.pop("not_with", None)
    del only_in["allow"]["message"][2]
    only_out = copy.deepcopy(only_in)
    for rule in only_out["allow"]["file_in"]:
        rule.pop("labels", None)
    only_out["allow"]["file_out"][0]["not_with"] = "untrusted:*"
    # As many marks as a rule can have; and none, said as nothing.
    many = copy.deepcopy(only_in)
    many["allow"]["file_in"][0]["labels"] = [f"mark-{n}" for n in range(32)]
    many["allow"]["message"][0]["not_with"] = None
    many["allow"]["file_out"][0]["not_with"] = None
    many["allow"]["file_in"][2]["labels"] = None
    # A mark is not a way out of being held; a rule after one that passes over the same is never come to;
    # a mark nothing is ever marked with keeps no one back.
    weaker = copy.deepcopy(POLICY)
    weaker["allow"]["message"][1] |= {"hold": True}
    weaker["allow"]["message"][2] = {"from": "worker", "to": "planner", "schema": "report/1"}
    # Without a mark to pass anyone over, a rule after one that holds is only never come to.
    plain = copy.deepcopy(weaker)
    del plain["allow"]["message"][1]["not_with"]
    same_over = copy.deepcopy(POLICY)
    same_over["allow"]["message"][2] |= {"not_with": ["secret", "client:*"]}
    unmatched = copy.deepcopy(POLICY)
    unmatched["allow"]["message"][1]["not_with"] = [
        "Secret",
        "secret",
        "sec*",
        "seci*",
        "u*",
        "untrusted:any",
        "untrust",
    ]
    unmatched["allow"]["file_out"][0]["not_with"] = ["client", "client:*", "*"]
    return [
        {
            "name": "a policy that only names marks for what goes out is not the policy without",
            "policy": only_out,
            "actors": ACTORS,
        },
        {"name": "a rule has as many marks as a rule can, or none said as nothing", "policy": many, "actors": ACTORS},
        {"name": "a mark is not a way out of being held for an operator", "policy": weaker, "actors": ACTORS},
        {"name": "a rule after one that holds all the same is never come to", "policy": plain, "actors": ACTORS},
        {
            "name": "a rule after one that passes the same senders over is never come to",
            "policy": same_over,
            "actors": ACTORS,
        },
        {
            "name": "a mark that nothing is ever marked with is found before a run",
            "policy": unmatched,
            "actors": ACTORS,
        },
        {
            "name": "a policy that only marks what comes in is not the policy without marks",
            "policy": only_in,
            "actors": ACTORS,
        },
        {
            "name": "a rule that passes some senders over leaves them to the rule after it",
            "policy": POLICY,
            "actors": ACTORS,
        },
        {"name": "a rule that passes no one over shadows the rule after it", "policy": shadowed, "actors": ACTORS},
    ]


def label_malformed(policy: dict, actor: Callable[..., dict]) -> list[dict]:
    # A small policy: each of these is written out whole.
    small = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}, "file/1": {"name": "str", "file": "thing"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "task/1"}],
            "tool": [{"actor": "a", "tool": "t"}],
            "file_in": [{"to": "b", "schema": "file/1", "types": "text/plain", "max_bytes": 9}],
            "file_out": [{"actor": "a", "types": "text/plain", "max_bytes": 9}],
        },
    }

    def with_rule(kind: str, at: int, **changes) -> dict:
        changed = copy.deepcopy(small)
        changed["allow"][kind][at] |= changes
        return changed

    wrong: list[dict] = []
    odd = (" a", "a ", " ", "a\tb", "a\nb", "a\u0000", "\u202ea", "a\u00a0b", "a\u200bb", "a\u3000", "é" * 201)
    for value in ("", "a*b", "*a", ["ok", ""], [], ["x"] * 33, 5, [5], "x" * 201, {"a": 1}, True, *odd):
        wrong.append(with_rule("message", 0, not_with=value))
        wrong.append(with_rule("file_out", 0, not_with=value))
        wrong.append(with_rule("file_in", 0, labels=value))
    # A file is not marked as the kernel marks, nor with what stands for many marks.
    for value in ("untrusted:mine", "all*", "*", ["secret", "untrusted:@in"]):
        wrong.append(with_rule("file_in", 0, labels=value))
    # Marks are a message's, a file's coming in and a file's going out, and no other rule's.
    wrong.append(with_rule("tool", 0, not_with="secret"))
    wrong.append(with_rule("message", 0, labels="secret"))
    wrong.append(with_rule("file_in", 0, not_with="secret"))
    wrong.append(with_rule("file_out", 0, labels="secret"))
    return wrong
