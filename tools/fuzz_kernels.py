"""Run random scripts through both kernels and fail on the first difference.

The scripts are made from a seed, so a failure can be run again. The Rust
kernel is reached through its `pscript-replay` program:

    cargo build --release --features harness --manifest-path kernel/Cargo.toml
    python tools/fuzz_kernels.py --count 500 --seed 1
"""

from __future__ import annotations

import argparse
import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from gen_vectors import ACTORS, HELD, POLICY, actor, changed
from palimpsests_script.script import run_script  # found through gen_vectors, with or without an install
from vectors_made import made_parts
from vectors_things import d

ROOT = Path(__file__).resolve().parent.parent
REPLAY = ROOT / "kernel" / "target" / "release" / "pscript-replay"

IDS = [a["actor"]["id"] for a in ACTORS]
NAMES = [*IDS, "nobody", "@all", ""]
SCHEMAS = ["task/1", "report/1", "nope/1"]
AREAS = ["notes", "setpoint", "nowhere"]
TOOLS = ["search", "add", "rm"]
SIGNALS = ["divergence", "note", "other"]
LEVELS = ["pause", "stop", "switch", "emergency"]
KINDS = [
    "stop_effect",
    "message",
    "denied",
    "actor_started",
    "full_stop",
    "stop_request",
    "resumed",
    "delivered",
    "stop_refused",
    "policy_loaded",
    "full_stop_reset",
    "journal_recovered",
    "board_read",
    "tool_call",
    "search_asked",
    "search_answered",
    "query_asked",
    "query_answered",
    "query_failed",
    "search_failed",
    "actor_exit",
    "run_ended",
    "model_named",
]
VALUES = [0, 1, -1, "x", "ю", True, None, [], [1, {"a": None}], {"k": "v"}, 0.5, 2**63, -(2**63), '\u0001"\\']

# Who may ask what of the run's knowledge, and what an answer may be.
SEARCH = [
    {"actor": ["worker", "planner"], "collection": "laws", "labels": ["mark"], "max_passages": 2},
    {"actor": ["reader", "worker"], "collection": "notes", "returns_untrusted": False},
]
COLLECTIONS = ["laws", "notes", "web", "Laws", ""]
PASSAGES = [
    {"doc": d(1), "at": 0, "text": "one"},
    {"doc": d(2), "at": 7, "text": "ю"},
    {"doc": d(1), "at": -1, "text": "x"},
    {"doc": d(1)[:5], "at": 0, "text": "x"},
    {"doc": d(1), "at": 0, "text": "x", "more": 1},
    {"doc": d(1), "at": 0.5, "text": "x"},
    {"doc": d(1), "at": 0},
    "x",
    None,
]

# Who may ask what of a source of records outside the run: a query a rule writes, and one the actor writes.
QUERY = [
    {
        "actor": ["worker", "planner"],
        "source": "claims",
        "query": "by_no",
        "sql": "select 1 where %(no)s",
        "params": {"no": "integer", "open": "boolean", "name": "text"},
        "labels": ["client"],
        "max_rows": 2,
    },
    # Passed over by one who carries what came in from outside; the one after is for the worker alone.
    {"actor": ["worker", "reader"], "source": "claims", "free": True, "max_rows": 1, "not_with": "untrusted:@in"},
    {"actor": "worker", "source": "claims", "free": True, "returns_untrusted": False},
]
SOURCES = ["claims", "claims", "claims", "claims", "rates", "Claims", ""]
GIVEN = [{"no": 1, "open": True, "name": "a"}] * 4 + [{"no": "1", "open": True, "name": "a"}, {"no": 1}, {}]
ROWS = [[1, "a"], [None, True], [1], [1.5, "a"], [2**63, "a"], "row", [1, ["a"]]]


def asking(rng: random.Random, actor: str) -> dict:
    """Something about a source: a question, an answer, or that there was none."""
    how = rng.random()
    who = rng.choice(["worker", "worker", "planner", "reader", actor])
    if how < 0.35:
        asked = {
            "op": "query",
            "actor": who,
            "source": rng.choice(SOURCES),
            "query": rng.choice(["by_no"] * 4 + ["x", ""]),
        }
        return {**asked, "params": rng.choice(GIVEN) if rng.random() < 0.9 else table(rng)}
    if how < 0.55:
        sql = rng.choice(["select 1", "select 1", "select 2", "", "s" * 8001])
        return {"op": "query_free", "actor": who, "source": rng.choice(SOURCES), "sql": sql}
    # What is asked and what is held share one count: a number that was given is low more often than not.
    ask = rng.choice([0, 0, 1, 1, 2, 3, 4, 6, rng.randrange(24)])
    if how < 0.92:
        rows = [rng.choice(ROWS[:2]) if rng.random() < 0.9 else rng.choice(ROWS) for _ in range(rng.randrange(4))]
        columns = rng.choice([["no", "name"]] * 6 + [["no"], [], [1, 2]])
        answer = {"columns": columns, "rows": rows}
        return {"op": "query_answer", "ask": ask, "answer": answer if rng.random() < 0.95 else rng.choice(VALUES)}
    return {"op": "query_fail", "ask": ask, "reason": rng.choice(["not there", "not there", "", "r" * 1025])}


POLICIES = [
    POLICY,
    HELD,
    changed(
        allow__query=QUERY,
        stop=[
            *POLICY["stop"],
            {"when": {"budget": "queries", "over": 2, "window_ms": 1000}, "target": "worker", "level": "stop"},
        ],
    ),
    changed(allow__query=QUERY, allow__search=SEARCH),
    changed(
        allow__search=SEARCH,
        stop=[
            *POLICY["stop"],
            {"when": {"budget": "searches", "over": 2, "window_ms": 1000}, "target": "worker", "level": "stop"},
        ],
    ),
    changed(allow__search=SEARCH),
    changed(
        stop=[
            *POLICY["stop"],
            {"when": {"budget": "denials", "over": 3, "window_ms": 5}, "target": "@all", "level": "stop"},
            {"when": {"budget": "tool_calls", "over": 2, "window_ms": 1000}, "target": "worker", "level": "emergency"},
            {"when": {"budget": "board_reads", "over": 2, "window_ms": 2}, "target": "@all", "level": "pause"},
            {"when": {"budget": "board_patches", "over": 2, "window_ms": 3000}, "target": "reader", "level": "stop"},
            {"when": {"budget": "messages", "over": 6, "window_ms": 2000}, "target": "reflex", "level": "switch"},
            {"when": {"budget": "stop_requests", "over": 1, "window_ms": 3000}, "target": "planner", "level": "pause"},
            {"when": {"budget": "signals", "over": 1, "window_ms": 3000}, "target": "reflex", "level": "stop"},
            {"when": {"budget": "steps", "over": 4, "window_ms": 4}, "target": "worker", "level": "pause"},
            {"when": {"signal": "note"}, "target": "@all", "level": "pause"},
        ],
        allow__stop_request=[
            {"from": ["planner", "worker", "holder"], "target": ["worker", "planner", "reflex"], "level": LEVELS}
        ],
        allow__message__0={"from": "planner", "to": "worker", "schema": "task/1", "hold": True},
    ),
]


def body(rng: random.Random) -> dict:
    roll = rng.random()
    if roll < 0.75:
        return {"text": rng.choice(["go", "ю", ""])}
    if roll < 0.85:
        return {"text": rng.choice(VALUES)}
    return {rng.choice(["text", "more"]): rng.choice(VALUES) for _ in range(rng.randrange(3))}


def table(rng: random.Random) -> dict:
    return {rng.choice(["value", "a", "b"]): rng.choice(VALUES) for _ in range(rng.randrange(3))}


def one_op(rng: random.Random) -> dict:
    pick = rng.choice
    actor = pick(IDS) if rng.random() < 0.9 else pick(NAMES)
    roll = rng.random()
    if roll < 0.22:
        pair = pick([("planner", "worker", "task/1"), ("worker", "planner", "report/1")])
        if rng.random() < 0.25:
            pair = (actor, pick(NAMES), pick(SCHEMAS))
        op = {"op": "send", "from": pair[0], "to": pair[1], "schema": pair[2], "body": body(rng)}
        if rng.random() < 0.1:
            op["labels"] = [pick(["mark", "untrusted:hand"])]
        return op
    if roll < 0.33:
        return {"op": "recv", "actor": actor}
    if roll < 0.34:
        return {"op": "bad_request", "actor": actor}
    if roll < 0.42:
        return {
            "op": "board_patch",
            "actor": pick(["reader", "planner", actor]),
            "area": pick(AREAS),
            "patch": table(rng),
        }
    if roll < 0.50:
        return {"op": "board_read", "actor": actor, "area": pick(AREAS), "key": pick(["value", "a", "b"])}
    if roll < 0.57 and rng.random() < 0.5:
        if rng.random() < 0.5:
            return asking(rng, actor)
        how = rng.random()
        if how < 0.5:
            asked = {"op": "search", "actor": pick(["worker", "planner", actor]), "collection": pick(COLLECTIONS)}
            return {**asked, "query": pick(["what", "", "ю" * 1025])}
        if how < 0.9:
            found = [pick(PASSAGES[:2]) if rng.random() < 0.85 else pick(PASSAGES) for _ in range(rng.randrange(4))]
            return {
                "op": "search_answer",
                "ask": rng.randrange(8),
                "passages": found if rng.random() < 0.95 else pick(VALUES),
            }
        return {"op": "search_fail", "ask": rng.randrange(8), "reason": pick(["not there", "", "r" * 1025])}
    if roll < 0.57:
        return {"op": "tool_call", "actor": pick(["worker", actor]), "tool": pick(TOOLS), "args": table(rng)}
    if roll < 0.62:
        return {"op": "tool_result", "actor": pick(["worker", actor]), "call": rng.randrange(6), "result": pick(VALUES)}
    if roll < 0.68:
        return {"op": "request_stop", "by": actor, "target": pick(NAMES), "level": pick(LEVELS), "why": "w"}
    if roll < 0.72:
        return {"op": "signal", "actor": pick(["reflex", "worker", actor]), "signal": pick(SIGNALS)}
    if roll < 0.77:
        return {"op": "operator_stop", "operator": "op", "target": pick(NAMES), "level": pick(LEVELS)}
    if roll < 0.80:
        return {"op": "operator_resume", "operator": "op", "target": pick(NAMES)}
    if roll < 0.81:
        return {
            "op": "name_model",
            "actor": pick(NAMES),
            "name": pick(["m.gguf", "", "ю.bin"]),
            "digest": pick(["5f" * 32, "5F" * 32, "x"]),
            "size": pick([0, 7, -1, 2**63]),
            "checked": pick(["sha256", "size-and-date", "no"]),
        }
    if roll < 0.83:
        if rng.random() < 0.4:
            return {"op": "step", "actor": pick(["worker", "worker", actor])}
        # A fallback's exit is what stops everything: it is tried more often than its share.
        gone = pick([*NAMES, "reflex-safe", "reflex-safe", "reflex-safe"])
        return {"op": "actor_exit", "actor": gone, "reason": pick(["closed", "unreadable"])}
    if roll < 0.88:
        return {
            "op": pick(["approve", "reject", "replace"]),
            "hold": rng.randrange(6),
            "operator": "op",
            "body": body(rng),
        }
    if roll < 0.895:
        how = rng.random()
        if how < 0.4:
            return {"op": "journal", "broken": True}
        if how < 0.6:
            return {"op": "journal", "fail_keep": True}
        if how < 0.75:
            # A run's last record, in whatever state the kernel is.
            return {"op": "end_run", "how": pick(["done", "asked", "full-stop", ""])}
        return {"op": "journal", "fail_kind": pick(KINDS)}
    if roll < 0.93:
        return {"op": "journal", "broken": False}
    if roll < 0.96:
        return {"op": "recover_journal", "operator": "op"}
    if roll < 0.966:
        return {"op": pick(["full_stop", "watchdog_stop"]), "operator": "op"}
    if roll < 0.985:
        return {"op": pick(["reset_full_stop", "watchdog_reset"]), "operator": "op"}
    return {"op": "start"}


# What an operator does after trouble, in the order that gets a run going again.
REPAIR = [
    {"op": "journal", "broken": False},
    {"op": "recover_journal", "operator": "op"},
    {"op": "reset_full_stop", "operator": "op"},
    {"op": "start"},
    {"op": "operator_resume", "operator": "op", "target": "@all"},
]


COUNTERS = ["steps", "steps", "steps", "denials", "messages", "board_reads", "tool_calls", "signals", "stop_requests"]
COUNTERS += ["searches", "queries"]


def budgeted(rng: random.Random) -> dict:
    """The base policy with a few budgets of its own: several on one counter, for one actor or for all."""
    stops = list(POLICY["stop"])
    for _ in range(rng.randrange(1, 6)):
        target = rng.choice(["worker", "worker", "planner", "reader", "reflex", "holder", "@all", "@all"])
        level = rng.choice(LEVELS)
        if level == "switch" and target != "reflex":
            level = "pause"
        window = rng.choice([1, 2, 5, 1000, 5000, 31_622_400_000])
        when = {"budget": rng.choice(COUNTERS), "over": rng.choice([1, 1, 2, 3, 5, 8]), "window_ms": window}
        stops.append({"when": when, "target": target, "level": level})
    rng.shuffle(stops)
    return changed(stop=stops, allow__search=SEARCH, allow__query=QUERY)


THING_POLICY, THING_ACTORS = made_parts(POLICY, actor)
FILE_NAMES = ["a.txt"] * 4 + ["b.md"] * 3 + ["c", "a.2.txt", "ю.pdf", "x" * 200]
FILE_NAMES += [".d", "", "a/b", "nul", "e.", "x" * 201, "-x", "~x", "com\u00b9", "a\u202eb", "NUL .md"]
THING_TYPES = ["image/png", "image/png", "image/jpeg", "text/plain", "application/pdf", "image/*", "x"]
THING_SCHEMAS = [("planner", "worker", "pic/1"), ("planner", "worker", "any/1"), ("planner", "worker", "two/1")]


def a_thing(rng: random.Random) -> object:
    """A digest out of a few, so that the same thing comes up again; now and then something that is not one."""
    if rng.random() < 0.06:
        return rng.choice(["", "no", d(1).upper(), d(1)[:63], 7, None, [d(1)]])
    return d(rng.randrange(5))


def thing_op(rng: random.Random) -> dict:
    pick = rng.choice
    who = pick(["planner", "planner", "worker", "worker", "holder", pick(NAMES)])
    roll = rng.random()
    if roll < 0.30:
        digest = a_thing(rng)
        size = pick([0, 10, 10, 10, 11, 1000, 1001, (1 << 40) + 1])
        return {
            "op": "put",
            "actor": who,
            "digest": digest if isinstance(digest, str) else "x",
            "type": pick(THING_TYPES),
            "size": size,
        }
    if roll < 0.40:
        digest = a_thing(rng)
        return {"op": "drop", "actor": who, "digest": digest if isinstance(digest, str) else "x"}
    if roll < 0.70:
        sender, to, schema = pick([*THING_SCHEMAS, ("worker", "planner", "any/1"), ("worker", "planner", "any/1")])
        if rng.random() < 0.1:
            sender, to = who, pick(NAMES)
        fields = {"pic/1": {"note": "n", "image": a_thing(rng)}, "any/1": {"it": a_thing(rng)}}
        fields["two/1"] = {"a": a_thing(rng), "b": a_thing(rng)}
        return {"op": "send", "from": sender, "to": to, "schema": schema, "body": fields[schema]}
    if roll < 0.76:
        digest = a_thing(rng)
        size = pick([0, 2, 5, 10, 10, 50, 51, 100, 101, 200, 201, (1 << 40) + 1])
        kind = pick(["text/plain", "text/plain", "text/markdown", "text/csv", "image/png", "application/pdf", "x"])
        came = {
            "op": "arrive",
            "name": pick(FILE_NAMES),
            "digest": digest if isinstance(digest, str) else "x",
            "type": pick([kind, kind, "application/vnd.pala"]),
            "size": size,
        }
        turn = rng.random()
        if turn < 0.12:
            reasons = ["its converter failed"] * 3 + ["its converter took too long", "", "x" * 200, "x" * 201]
            reasons += ["a\x00b", "a\nb", "a\u202eb", "x" * 1025, "no rule allows it"]
            return {"op": "refuse_file", "name": came["name"], "type": came["type"], "reason": pick(reasons)}
        if turn < 0.5:
            # As whoever ran a converter would tell it, and as it would not.
            source = a_thing(rng)
            came["op"] = "arrive_made"
            came["type"] = pick(["text/markdown"] * 5 + [kind, "a/" + "x" * 1023])
            came["from"] = source if isinstance(source, str) else pick(["x", "x" * 1025])
            came["from_type"] = pick(["application/vnd.pala"] * 6 + ["text/plain", "x", "a/" + "x" * 1023])
            came["from_size"] = pick([0, 900, 900, 900, 1000, 1001, 5000, 5001, (1 << 40) + 1])
            # Mostly as a converter that did its work would tell it: a name a file can have, no more than may be made.
            if rng.random() < 0.7:
                came["name"] = pick(["a.txt", "b.md", "run.pala", "c"])
                came["size"] = pick([0, 2, 5, 10, 50])
        return came
    if roll < 0.83:
        digest = a_thing(rng)
        return {
            "op": "emit",
            "actor": pick(["worker", "worker", "worker", who]),
            "name": pick(FILE_NAMES),
            "digest": digest if isinstance(digest, str) else "x",
        }
    if roll < 0.90:
        return {"op": "recv", "actor": pick(["worker", "worker", "planner", "holder", who])}
    if roll < 0.905:
        if rng.random() < 0.5:
            kinds = ["thing_entered", "thing_left", "thing_given", "thing_kept"]
            kinds += ["file_out_held", "file_out_released", "file_out_rejected", "thing_left"]
            kinds += ["message_vouched", "file_out_vouched", "denied"]
            return {"op": "journal", "fail_kind": pick(kinds)}
        return {"op": "journal", pick(["fail_give", "fail_leave", "fail_left", "no_leave"]): True}
    if roll < 0.915:
        return {"op": "refuse_thing", "actor": who, "reason": pick(["too large", "", "no file"])}
    if roll < 0.925:
        return {"op": "ask_put", "actor": who, "type": pick(THING_TYPES)}
    if roll < 0.935:
        digest = a_thing(rng)
        kept = {"op": "kept", "actor": who, "digest": digest if isinstance(digest, str) else "x"}
        return {**kept, "type": pick(THING_TYPES), "size": pick([0, 10, 11, 1001])}
    if roll < 0.95:
        which = pick(["approve", "reject", "replace", "replace", "vouch", "vouch", "vouch"])
        if which == "vouch":
            off = rng.sample(["secret", "client:a", "mark", "untrusted:@in", "section"], rng.randrange(1, 3))
            return {"op": which, "hold": rng.randrange(6), "operator": "op", "labels": off}
        return {"op": which, "hold": rng.randrange(6), "operator": "op", "body": {"note": "r", "image": a_thing(rng)}}
    return one_op(rng)


def thing_script(rng: random.Random, number: int) -> dict:
    """A script that is mostly things: kept, dropped, named in messages, handed over."""
    policy = json.loads(json.dumps(THING_POLICY))
    if rng.random() < 0.5:
        policy["allow"]["message"] = [
            {**rule, "hold": rule["schema"] == "pic/1"} for rule in policy["allow"]["message"]
        ]
    if rng.random() < 0.5:
        level = rng.choice(["pause", "stop", "emergency"])
        target = rng.choice(["planner", "worker", "@all"])
        when = {
            "budget": rng.choice(["things", "files_out"]),
            "over": rng.choice([1, 2, 5]),
            "window_ms": rng.choice([1, 1000]),
        }
        policy["stop"].append({"when": when, "target": target, "level": level})
    # The rules for files in another order, and with other sizes: which rule is the first that fits.
    for rules in (policy["allow"]["file_in"], policy["allow"]["file_out"]):
        if rng.random() < 0.3:
            rng.shuffle(rules)
        if rng.random() < 0.3:
            rng.choice(rules)["max_bytes"] = rng.choice([1, 5, 10, 50, 1000])
    for rule in policy["allow"]["file_in"]:
        if "by" in rule and rng.random() < 0.2:
            rule["max_made_bytes"] = rng.choice([1, 10, 200])
        if "by" in rule and rng.random() < 0.1:
            rule["makes"] = rng.choice(["text/plain", "text/csv"])
        # Now and then a kind is both made into something else and taken as it is: found before a run, and
        # which rule a file meets then goes by their order and by its size.
        if rng.random() < 0.08:
            rule["types"] = rng.choice(
                ["text/plain", "application/vnd.pala", "*/*", ["text/markdown", "application/vnd.pala"]]
            )
    # Marks: on what comes in, and rules that pass over one who carries a mark. A rule after one that
    # passes someone over holds what that one sends.
    if rng.random() < 0.5:
        marks = ["untrusted:*", "untrusted:@in", "secret", "sec*", "client:*", "*", "mark"]
        for rule in policy["allow"]["file_in"]:
            if rng.random() < 0.5:
                rule["labels"] = rng.choice(["secret", ["secret", "client:a"], "mark", "section"])
        # Most often every mark a rule names is one a file can come in with: a rule that names a mark
        # nothing is marked with is found before a run, and such a run does not begin.
        if rng.random() < 0.9:
            policy["allow"]["file_in"][0]["labels"] = ["secret", "client:a", "mark"]
        for rule in policy["allow"]["file_out"] + policy["allow"]["message"]:
            if rng.random() < 0.4:
                rule["not_with"] = rng.choice([rng.choice(marks), rng.sample(marks, 2)])

        # What is held may be vouched for, most often.
        def held(rule: dict) -> dict:
            rule = {**{k: v for k, v in rule.items() if k != "not_with"}, "hold": True}
            if rng.random() < 0.7:
                may = ["secret", "sec*", "client:*", "mark", "client:a", "section"]
                rule["vouch"] = rng.choice([rng.choice(may), rng.sample(may, 2), may])
            return rule

        for rule in list(policy["allow"]["message"]):
            if "not_with" in rule and rng.random() < 0.5:
                policy["allow"]["message"].append(held(rule))
        # The same for what is written out: held for an operator after a rule that passed its actor over.
        for rule in list(policy["allow"]["file_out"]):
            if "not_with" in rule and rng.random() < 0.5:
                policy["allow"]["file_out"].append(held(rule))
    # Now and then what is written out waits for an operator whoever asks: and the answers come more often.
    held_out = rng.random() < 0.3
    if held_out:
        for rule in policy["allow"]["file_out"]:
            if rng.random() < 0.6:
                rule["hold"] = True
                if rng.random() < 0.5:
                    rule["vouch"] = rng.choice(["sec*", ["secret", "client:*"], "mark", ["secret", "client:a", "mark"]])
    vouching = any("vouch" in rule for rule in policy["allow"]["message"])
    ops, now = [{"op": "start", "t": 0}], 0
    for _ in range(rng.randrange(5, 80)):
        now += rng.choice([0, 1, 1_000, 1_000_000, 1_000_000, 700_000_000])
        if rng.random() < 0.04:
            ops.extend({**op, "t": now} for op in REPAIR[rng.randrange(3) :])
        else:
            ops.append({**thing_op(rng), "t": now})
        if held_out and rng.random() < 0.3:
            # What the worker holds, asked out under a name a file can have: most often it is held.
            came = {"op": "arrive", "name": "n.md", "digest": d(1), "type": "text/markdown", "size": 5, "t": now}
            ops += [came, {"op": "recv", "actor": "worker", "t": now}]
            ops.append({"op": "emit", "actor": "worker", "name": "out.md", "digest": d(1), "t": now})
        if vouching and rng.random() < 0.3:
            # A marked worker writes to the planner, an operator answers, and the planner takes what comes.
            came = {"op": "arrive", "name": "n.md", "digest": d(1), "type": "text/markdown", "size": 5, "t": now}
            sent = {"op": "send", "from": "worker", "to": "planner", "schema": "any/1", "body": {"it": d(1)}}
            ops += [came, {"op": "recv", "actor": "worker", "t": now}, {**sent, "t": now}]
            off = rng.sample(["secret", "client:a", "mark", "untrusted:@in", "section"], rng.randrange(1, 4))
            ops.append({"op": "vouch", "hold": rng.randrange(12), "operator": "op-1", "labels": off, "t": now})
            ops.append({"op": "recv", "actor": rng.choice(["planner", "planner", "worker"]), "t": now})
        if rng.random() < (0.4 if held_out else 0.05):
            # The numbers are given to holds, calls and questions alike: an answer goes to any of the last few.
            how = rng.choice(["approve", "reject", "vouch", "vouch"])
            ops.append({"op": how, "hold": rng.randrange(12), "operator": "op-1", "t": now})
            if how == "vouch":
                # The marks a thing or a message can carry here, and now and then one it cannot, none, or one twice.
                marks = ["secret", "client:a", "mark", "untrusted:@in", "untrusted:@in", "section", "other"]
                ops[-1]["labels"] = rng.choice(
                    [rng.sample(marks, rng.randrange(1, 4)), [rng.choice(marks)], [rng.choice(marks)], [], ["mark"] * 2]
                )
    return {"name": f"random {number} (things)", "policy": policy, "actors": THING_ACTORS, "ops": ops}


def ask_script(rng: random.Random, number: int) -> dict:
    """A script that is mostly questions to a source and what came back for them."""
    ops, now, asked = [{"op": "start", "t": 0}], 0, 0
    for _ in range(rng.randrange(5, 60)):
        now += rng.choice([0, 1, 1_000, 1_000_000, 700_000_000])
        op = one_op(rng) if rng.random() < 0.15 else asking(rng, rng.choice(IDS))
        if op["op"] in ("query", "query_free"):
            asked += 1
        elif op["op"] in ("query_answer", "query_fail") and asked and rng.random() < 0.8:
            # Most often one of the numbers that may have been given: fewer, where a question was refused.
            op["ask"] = rng.randrange(asked)
        ops.append({**op, "t": now})
    policy = changed(allow__query=QUERY, allow__search=SEARCH)
    return {"name": f"random {number} (a source)", "policy": policy, "actors": ACTORS, "ops": ops}


def one_script(rng: random.Random, number: int) -> dict:
    # One script in ten is mostly questions to a source; one in four of the rest is mostly things.
    if rng.random() < 0.1:
        return ask_script(rng, number)
    if rng.random() < 0.25:
        return thing_script(rng, number)
    ops, now = [{"op": "start", "t": 0}], 0
    # One script in three is mostly steps, under budgets made for it.
    stepping = rng.random() < 0.34
    for _ in range(rng.randrange(5, 80)):
        now += rng.choice([0, 1, 1_000, 1_000_000, 1_000_000, 700_000_000, 4_000_000_000])
        if rng.random() < 0.04:
            ops.extend({**op, "t": now} for op in REPAIR[rng.randrange(3) :])
        elif stepping and rng.random() < 0.5:
            ops.append({"op": "step", "actor": rng.choice(["worker", rng.choice(IDS), rng.choice(NAMES)]), "t": now})
        else:
            ops.append({**one_op(rng), "t": now})
    policy = budgeted(rng) if stepping else rng.choice(POLICIES)
    return {"name": f"random {number}", "policy": policy, "actors": ACTORS, "ops": ops}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--count", type=int, default=300)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()
    if not REPLAY.exists() and not REPLAY.with_suffix(".exe").exists():
        print(f"build the Rust kernel first: {REPLAY} is missing")
        return 2
    rng = random.Random(args.seed)
    scripts = [one_script(rng, number) for number in range(args.count)]
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "scripts.json"
        path.write_text(json.dumps(scripts, ensure_ascii=False), encoding="utf-8")
        done = subprocess.run([str(REPLAY), str(path)], capture_output=True, check=True)
    theirs = json.loads(done.stdout.decode("utf-8"))

    def exact(value: object) -> str:
        # Compared as text: to Python, True equals 1 and 1 equals 1.0.
        return json.dumps(value, sort_keys=True, ensure_ascii=False)

    events = calls = 0
    seen: dict[str, int] = {}
    for script, got in zip(scripts, theirs, strict=True):
        want = run_script(script)
        if exact(got) != exact(want):
            print(f"{script['name']} (seed {args.seed}): the kernels disagree")
            for key in want:
                if exact(got.get(key)) != exact(want[key]):
                    print(f"  first difference in `{key}`")
                    a, b = want[key], got.get(key)
                    if isinstance(a, list) and isinstance(b, list):
                        at = next(
                            (i for i, (x, y) in enumerate(zip(a, b, strict=False)) if x != y), min(len(a), len(b))
                        )
                        print(
                            f"  at {at}:\n   python: {a[at] if at < len(a) else None}\n   rust:   {b[at] if at < len(b) else None}"
                        )
                    break
            Path("fuzz-failure.json").write_text(json.dumps(script, ensure_ascii=False, indent=1), encoding="utf-8")
            print("  the script is in fuzz-failure.json", flush=True)
            return 1
        events += len(want["events"])
        calls += len(want["outcomes"])
        for event in want["events"]:
            seen[event["kind"]] = seen.get(event["kind"], 0) + 1
    print(f"{len(scripts)} random scripts, {calls} calls, {events} events: the kernels agree")
    # What is rare is said: a kind of event that no script came to was held to nothing.
    asked = ("search_asked", "search_answered", "search_failed", "query_asked", "query_answered", "query_failed")
    print("of them:", ", ".join(f"{kind} {seen.get(kind, 0)}" for kind in asked))
    return 0


if __name__ == "__main__":
    sys.exit(main())
