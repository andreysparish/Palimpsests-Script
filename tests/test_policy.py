from __future__ import annotations

import copy

import pytest

from conftest import ACTORS, POLICY, actor
from palimpsests_script import (
    ManifestError,
    PolicyError,
    Schema,
    SchemaError,
    StopLevel,
    check,
    load_manifest,
    load_policy,
    parse_manifest,
    parse_policy,
)

MANIFESTS = [parse_manifest(a) for a in ACTORS]


def codes(policy: dict, actors: list[dict] | None = None) -> set[str]:
    manifests = [parse_manifest(a) for a in actors] if actors else MANIFESTS
    return {finding.code for finding in check(parse_policy(policy), manifests)}


def test_the_reference_policy_passes():
    assert check(parse_policy(POLICY), MANIFESTS) == []


def test_an_empty_policy_allows_nothing():
    policy = parse_policy({"version": 1})
    assert policy.message_rule("planner", "worker", "task/1") is None
    assert policy.board_rule("notes") is None
    assert policy.tool_rule("worker", "search") is None
    assert policy.stop_request_rule("planner", "worker", StopLevel.PAUSE) is None
    assert check(policy, MANIFESTS) == []


def test_digest_changes_with_the_policy():
    other = copy.deepcopy(POLICY)
    other["version"] = 2
    assert parse_policy(POLICY).digest() != parse_policy(other).digest()
    assert parse_policy(POLICY).digest() == parse_policy(copy.deepcopy(POLICY)).digest()


@pytest.mark.parametrize(
    "mutate, code",
    [
        (
            lambda p: p["allow"]["message"].append({"from": "ghost", "to": "worker", "schema": "task/1"}),
            "unknown-actor",
        ),
        (
            lambda p: p["allow"]["message"].append({"from": "planner", "to": "worker", "schema": "nope/1"}),
            "unknown-schema",
        ),
        (lambda p: p["allow"]["message"].append({"from": "worker", "to": "planner", "schema": "task/1"}), "no-port"),
        (
            lambda p: p["allow"]["board"].append({"area": "notes", "write": "reader", "read": "worker"}),
            "duplicate-area",
        ),
        (lambda p: p["allow"]["tool"].append({"actor": "reader", "tool": "search"}), "quarantine"),
        (
            lambda p: p["allow"]["stop_request"].append({"from": "reader", "target": "worker", "level": "pause"}),
            "quarantine",
        ),
        (
            lambda p: p["allow"]["stop_request"].append({"from": "planner", "target": "reflex-safe", "level": "pause"}),
            "protected-target",
        ),
        (
            lambda p: p["allow"]["stop_request"].append({"from": "planner", "target": "@all", "level": "pause"}),
            "unknown-actor",
        ),
        (lambda p: p["allow"]["tool"].append({"actor": "@all", "tool": "search"}), "unknown-actor"),
        (lambda p: p["allow"]["signal"].append({"from": "reader", "signal": "divergence"}), "quarantine"),
        (lambda p: p["allow"]["signal"].append({"from": "ghost", "signal": "x"}), "unknown-actor"),
        (
            lambda p: p["allow"]["message"].append(
                {"from": "planner", "to": "worker", "schema": "task/1", "hold": True}
            ),
            "shadowed-rule",
        ),
        (
            lambda p: p["stop"].append({"when": {"signal": "x"}, "target": "reflex-safe", "level": "pause"}),
            "protected-target",
        ),
        (lambda p: p["stop"].append({"when": {"signal": "x"}, "target": "worker", "level": "switch"}), "no-fallback"),
        (lambda p: p["stop"].pop(0), "unbounded-cycle"),
    ],
)
def test_check_finds(mutate, code):
    policy = copy.deepcopy(POLICY)
    mutate(policy)
    assert code in codes(policy)


def test_a_budget_on_all_bounds_every_cycle():
    policy = copy.deepcopy(POLICY)
    policy["stop"][0]["target"] = "@all"
    assert "unbounded-cycle" not in codes(policy)


def test_a_fallback_does_not_bound_a_cycle():
    actors = [
        actor("a", "fallback", ins={"t": "task/1"}, outs={"t": "task/1"}),
        actor("b", ins={"t": "task/1"}, outs={"t": "task/1"}),
    ]
    policy = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {"message": [{"from": ["a", "b"], "to": ["a", "b"], "schema": "task/1"}]},
        "stop": [{"when": {"budget": "messages", "over": 1, "window_ms": 60000}, "target": "a", "level": "pause"}],
    }
    assert {"unbounded-cycle", "protected-target"} <= codes(policy, actors)
    # With the budget on b, what is left is the fallback messaging itself: that is a loop too.
    policy["stop"][0]["target"] = "b"
    assert codes(policy, actors) == {"unbounded-cycle"}
    policy["allow"]["message"] = [
        {"from": "a", "to": "b", "schema": "task/1"},
        {"from": "b", "to": "a", "schema": "task/1"},
    ]
    assert codes(policy, actors) == set()


def test_a_switching_actor_needs_a_real_fallback():
    actors = [a for a in ACTORS if a["actor"]["id"] != "reflex-safe"] + [actor("reflex-safe")]
    assert "no-fallback" in codes(POLICY, actors)


@pytest.mark.parametrize(
    "bad",
    [
        {},
        {"version": True},
        {"version": 1, "surprise": 1},
        {"version": 1, "schema": {"a": {"x": "complex"}}},
        {"version": 1, "schema": {"a": "str"}},
        {"version": 1, "allow": {"email": []}},
        {"version": 1, "allow": {"message": [{"from": "a", "to": "b"}]}},
        {"version": 1, "allow": {"message": [{"from": [], "to": "b", "schema": "s"}]}},
        {"version": 1, "allow": {"message": "everything"}},
        {"version": 1, "allow": {"board": [{"area": "x", "write": "a", "read": "b", "mode": "stack"}]}},
        {"version": 1, "allow": {"tool": [{"actor": "a"}]}},
        {"version": 1, "allow": {"stop_request": [{"from": "a", "target": "b", "level": "nudge"}]}},
        {"version": 1, "stop": [{"target": "a", "level": "pause"}]},
        {"version": 1, "stop": [{"when": {}, "target": "a", "level": "pause"}]},
        {
            "version": 1,
            "stop": [{"when": {"budget": "m", "over": 0, "window_ms": 1000}, "target": "a", "level": "pause"}],
        },
        {"version": 1, "stop": [{"when": {"budget": "m", "over": 2}, "target": "a", "level": "pause"}]},
        {"version": 1, "stop": [{"when": {"signal": 3}, "target": "a", "level": "pause"}]},
        {"version": 1, "stop": [{"when": {"signal": "s", "over": 2}, "target": "a", "level": "pause"}]},
        {
            "version": 1,
            "stop": [{"when": {"budget": "typo", "over": 2, "window_ms": 1000}, "target": "a", "level": "pause"}],
        },
        {
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 2, "window_ms": float("nan")}, "target": "a", "level": "pause"}
            ],
        },
        {
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 2, "window_ms": float("inf")}, "target": "a", "level": "pause"}
            ],
        },
        {
            "version": 1,
            "stop": [{"when": {"budget": "messages", "over": 2, "window_ms": "1"}, "target": "a", "level": "pause"}],
        },
        {"version": 1, "allow": {"message": [{"from": "a", "to": "b", "schema": "s", "hold": "false"}]}},
        {"version": 1, "allow": {"tool": [{"actor": "a", "tool": "t", "returns_untrusted": 0}]}},
        {"version": 1, "allow": {"tool": [{"actor": "a", "tool": "t", "deny_untrusted": False}]}},
        {"version": 1, "allow": {"signal": [{"from": "a"}]}},
        {
            "version": 1,
            "stop": [{"when": {"budget": ["messages"], "over": 2, "window_ms": 1000}, "target": "a", "level": "pause"}],
        },
        {
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 2, "window_ms": 10**400}, "target": "a", "level": "pause"}
            ],
        },
        {
            "version": 1,
            "stop": [{"when": {"budget": "messages", "over": 2, "window_ms": 1e-10}, "target": "a", "level": "pause"}],
        },
        {
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 10**9, "window_ms": 1000}, "target": "a", "level": "pause"}
            ],
        },
        {"version": 1, "stop": [{"when": {"signal": "s", "budget": "m"}, "target": "a", "level": "pause"}]},
    ],
)
def test_malformed_policy_is_rejected(bad):
    with pytest.raises(PolicyError):
        parse_policy(bad)


@pytest.mark.parametrize(
    "bad",
    [
        {},
        {"actor": {"id": "", "class": "tool"}},
        {"actor": {"id": "@all", "class": "tool"}},
        {"actor": {"id": "operator:alice", "class": "tool"}},
        {"actor": {"id": "Worker", "class": "tool"}},
        {"actor": {"id": "a", "class": "tool"}, "io": {"reads_untrusted": "false"}},
        {"actor": {"id": "a", "class": "wizard"}},
        {"actor": {"id": "a", "class": "tool", "on_stop": "explode"}},
        {"actor": {"id": "a", "class": "tool", "colour": "red"}},
        {"actor": {"id": "a", "class": "tool", "fallback": 3}},
        {"actor": {"id": "a", "class": "tool"}, "ports": {"sideways": {}}},
        {"actor": {"id": "a", "class": "tool"}, "ports": {"in": {"p": 1}}},
        {"actor": {"id": "a", "class": "tool"}, "ports": {"in": "all"}},
        {"actor": {"id": "a", "class": "tool"}, "io": {"reads_untrusted": False, "net": True}},
        {"actor": {"id": "a", "class": "tool"}, "extra": {}},
    ],
)
def test_malformed_manifest_is_rejected(bad):
    with pytest.raises(ManifestError):
        parse_manifest(bad)


def test_schema_validation():
    schema = Schema("s", {"n": "int", "x": "str", "ok": "bool", "items": "list"})
    schema.validate({"n": 1, "x": "2", "ok": True, "items": []})
    with pytest.raises(SchemaError):
        Schema("bad", {"x": "float"})
    for body in (
        {"n": 1, "x": "2", "ok": True},
        {"n": 1, "x": "2", "ok": True, "items": [], "more": 1},
        {"n": True, "x": "2", "ok": True, "items": []},
        {"n": 1, "x": 2, "ok": True, "items": []},
    ):
        with pytest.raises(SchemaError):
            schema.validate(body)


def test_files_load(tmp_path):
    policy_file = tmp_path / "policy.toml"
    policy_file.write_text('version = 1\n[schema."t/1"]\ntext = "str"\n', encoding="utf-8")
    assert load_policy(policy_file).schemas["t/1"].fields == {"text": "str"}

    actor_file = tmp_path / "a.toml"
    actor_file.write_text('[actor]\nid = "a"\nclass = "tool"\n[about]\ncan = "adds"\n', encoding="utf-8")
    assert load_manifest(actor_file).can == "adds"

    broken = tmp_path / "broken.toml"
    broken.write_text("version = ", encoding="utf-8")
    with pytest.raises(PolicyError):
        load_policy(broken)
    with pytest.raises(ManifestError):
        load_manifest(broken)


def test_a_policy_built_without_the_parser_is_held_to_the_same_limits():
    import dataclasses

    from palimpsests_script.policy import MAX_OVER, MAX_WINDOW_MS

    good = parse_policy(
        {
            "version": 1,
            "stop": [
                {"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "@all", "level": "pause"},
                {"when": {"signal": "s"}, "target": "@all", "level": "pause"},
            ],
        }
    )
    assert check(good, []) == []
    budget, signal = good.stops
    spoiled = [
        dataclasses.replace(good, version=-7),
        dataclasses.replace(good, version=1.0),
        dataclasses.replace(good, version=True),
        *(
            dataclasses.replace(good, stops=(dataclasses.replace(budget, **change), signal))
            for change in (
                {"window_ms": 0},
                {"window_ms": -1},
                {"window_ms": 0.5},
                {"window_ms": MAX_WINDOW_MS + 1},
                {"over": 0},
                {"over": MAX_OVER + 1},
                {"over": True},
                {"budget": "typo"},
                {"signal": "s"},
            )
        ),
        dataclasses.replace(good, stops=(budget, dataclasses.replace(signal, signal=""))),
        *(
            dataclasses.replace(good, stops=(budget, dataclasses.replace(signal, **change)))
            for change in ({"over": -1}, {"over": 1}, {"over": 2**70}, {"window_ms": 60000}, {"window_ms": 1.5})
        ),
        dataclasses.replace(good, stops=(budget, dataclasses.replace(signal, signal=None))),
    ]
    for policy in spoiled:
        assert [finding.code for finding in check(policy, [])] == ["bad-rule"]


ROUND = [
    {"area": "plan", "write": "planner", "read": "worker"},
    {"area": "result", "write": "worker", "read": ["planner", "worker"]},
]
ON_WRITING = {"when": {"budget": "board_patches", "over": 5, "window_ms": 60000}, "level": "pause"}
LOOP = (
    "actors planner, worker can pass values round in a loop through the board with no budget on it: "
    'among them, put a "board_patches" budget on one that writes, a "board_reads" budget '
    'on one that reads, or a "messages" budget on one that sends'
)


def through_the_board(policy: dict, actors: list[dict] | None = None) -> list[str]:
    manifests = [parse_manifest(a) for a in actors] if actors else MANIFESTS
    found = check(parse_policy(policy), manifests)
    return [finding.text for finding in found if finding.code == "unbounded-board-cycle"]


def test_a_loop_through_the_board_is_found_where_nothing_bounds_it():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["board"] += ROUND
    # The worker's messages are under a budget, and what it writes is not: a task by message, a result by the board.
    assert through_the_board(policy) == [LOOP]
    assert "unbounded-cycle" not in codes(policy)
    # A budget on what the worker writes ends it; so does one on everyone's.
    for target in ("worker", "@all"):
        bounded = copy.deepcopy(policy)
        bounded["stop"].append({**ON_WRITING, "target": target})
        assert through_the_board(bounded) == []
    # One on the planner's writing does not: its messages still go, and the worker still writes back.
    half = copy.deepcopy(policy)
    half["stop"].append({**ON_WRITING, "target": "planner"})
    assert through_the_board(half) == [LOOP]
    # One on the planner's writing and its messages does.
    half["stop"].append(
        {"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "planner", "level": "pause"}
    )
    assert through_the_board(half) == []
    # A budget on the planner's reading ends it as well: the worker's result is passed on only by being read.
    reading = copy.deepcopy(policy)
    reading["stop"].append({**ON_WRITING, "when": {**ON_WRITING["when"], "budget": "board_reads"}, "target": "planner"})
    assert through_the_board(reading) == []
    # A budget on something else is not one on passing on; nor is one on an actor that is not in the loop.
    for budget, target in (("steps", "@all"), ("tool_calls", "@all"), ("board_patches", "reader")):
        other = copy.deepcopy(policy)
        other["stop"].append({**ON_WRITING, "when": {**ON_WRITING["when"], "budget": budget}, "target": target})
        assert through_the_board(other) == [LOOP]


def test_a_loop_is_found_through_any_writer_and_any_reader_of_an_area():
    actors = [actor(name) for name in "abcd"]
    policy = {
        "version": 1,
        "allow": {
            "board": [
                {"area": "x", "write": ["a", "b"], "read": ["c", "d"]},
                {"area": "y", "write": "d", "read": "b"},
            ]
        },
    }
    # Only the second writer and the second reader of the first area close it.
    assert through_the_board(policy, actors) == [LOOP.replace("planner, worker", "b, d")]
    # A budget on everyone's writing ends it, but not for a fallback, which no rule stops.
    policy["stop"] = [{**ON_WRITING, "target": "@all"}]
    assert through_the_board(policy, actors) == []
    actors[1] = actor("b", "fallback")
    actors[3] = actor("d", "fallback")
    assert through_the_board(policy, actors) == [LOOP.replace("planner, worker", "b, d")]


def test_a_loop_of_messages_is_found_though_another_actor_of_its_group_is_under_a_budget():
    actors = [actor(name, ins={"t": "task/1"}, outs={"t": "task/1"}) for name in "abc"]
    policy = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {
            "message": [
                {"from": ["a", "b"], "to": ["a", "b"], "schema": "task/1"},
                {"from": ["b", "c"], "to": ["b", "c"], "schema": "task/1"},
            ]
        },
        "stop": [{"when": {"budget": "messages", "over": 1, "window_ms": 60000}, "target": "c", "level": "pause"}],
    }
    found = check(parse_policy(policy), [parse_manifest(a) for a in actors])
    # The budget is on c; a and b go round without it.
    assert [(f.code, f.text) for f in found] == [
        ("unbounded-cycle", 'actors a, b can message each other in a loop with no "messages" budget')
    ]
    policy["stop"][0]["target"] = "b"
    assert codes(policy, actors) == {"unbounded-cycle"}  # a still sends to itself
    policy["stop"][0]["target"] = "@all"
    assert codes(policy, actors) == set()


def test_what_is_no_loop_through_the_board_is_not_called_one():
    # Reading what one wrote oneself; areas that only lead on; a loop of messages alone.
    policy = copy.deepcopy(POLICY)
    policy["allow"]["board"] += [
        {"area": "own", "write": "worker", "read": "worker"},
        {"area": "on", "write": "worker", "read": "reflex"},
    ]
    assert through_the_board(policy) == []
    policy["stop"].pop(0)
    assert codes(policy) == {"unbounded-cycle"}
    # Two loops that share no actor are two findings, each with its own actors.
    policy = copy.deepcopy(POLICY)
    policy["allow"]["board"] += [
        {"area": "back", "write": "worker", "read": "reader"},
        {"area": "up", "write": "reflex", "read": "reflex-safe"},
        {"area": "down", "write": "reflex-safe", "read": "reflex"},
    ]
    found = through_the_board(policy)
    assert [text.split(" can ")[0] for text in found] == [
        "actors planner, reader, worker",
        "actors reflex, reflex-safe",
    ]


def test_a_fallback_does_not_bound_a_loop_through_the_board():
    actors = [actor("a", "fallback"), actor("b")]
    policy = {
        "version": 1,
        "allow": {"board": [{"area": "x", "write": "a", "read": "b"}, {"area": "y", "write": "b", "read": "a"}]},
        "stop": [{**ON_WRITING, "target": "a"}],
    }
    assert through_the_board(policy, actors) == [LOOP.replace("planner, worker", "a, b")]
    policy["stop"][0]["target"] = "b"
    assert through_the_board(policy, actors) == []


def test_two_loops_of_messages_are_named_in_order():
    actors = [actor(name, ins={"t": "task/1"}, outs={"t": "task/1"}) for name in "abcde"]
    policy = {
        "version": 1,
        "schema": {"task/1": {"text": "str"}},
        "allow": {
            "message": [
                {"from": ["d", "e"], "to": ["d", "e"], "schema": "task/1"},
                {"from": "c", "to": "c", "schema": "task/1"},
                {"from": ["a", "b"], "to": ["a", "b"], "schema": "task/1"},
            ]
        },
    }
    found = check(parse_policy(policy), [parse_manifest(a) for a in actors])
    # By the first name of each, whatever order the rules stand in.
    assert [f.text for f in found if f.code == "unbounded-cycle"] == [
        f'actors {names} can message each other in a loop with no "messages" budget' for names in ("a, b", "c", "d, e")
    ]
