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
    policy["stop"][0]["target"] = "b"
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
