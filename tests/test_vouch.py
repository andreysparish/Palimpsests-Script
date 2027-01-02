"""An operator vouches for what is held: marks its rule names are taken off that message or file alone."""

from __future__ import annotations

import copy

import pytest

from palimpsests_script import check, parse_manifest, parse_policy
from palimpsests_script.errors import PolicyError
from palimpsests_script.marks import carried
from palimpsests_script.script import run_script

FILE = ["client:acme", "secret", "untrusted:@in"]
POLICY = {
    "version": 1,
    "schema": {"m/1": {"text": "str"}, "file/1": {"name": "str", "file": "thing:text/*"}},
    "allow": {
        "message": [
            {"from": "a", "to": "b", "schema": "m/1", "not_with": "secret"},
            {"from": "a", "to": "b", "schema": "m/1", "hold": True, "vouch": ["secret", "client:*"]},
            {"from": "b", "to": "c", "schema": "m/1", "not_with": "secret"},
        ],
        "thing": [{"actor": "a", "types": "text/*", "max_bytes": 99}],
        "file_in": [
            {"to": "a", "schema": "file/1", "types": "text/*", "max_bytes": 99, "labels": ["secret", "client:acme"]}
        ],
        "file_out": [{"actor": "a", "types": "text/*", "max_bytes": 99, "hold": True, "vouch": ["secret", "client:*"]}],
    },
}
PORTS = {"in": {"m": "m/1", "f": "file/1"}, "out": {"m": "m/1"}}
ACTORS = [{"actor": {"id": name, "class": "deliberative"}, "ports": PORTS} for name in "abc"]
DIGEST = "1" * 64
BEGIN = [
    {"op": "start"},
    {"op": "arrive", "name": "n.txt", "digest": DIGEST, "type": "text/plain", "size": 5},
    {"op": "recv", "actor": "a"},
]
SEND = {"op": "send", "from": "a", "to": "b", "schema": "m/1", "body": {"text": "x"}}


def vouch(hold: int, *labels: object, operator: object = "op") -> dict:
    return {"op": "vouch", "hold": hold, "operator": operator, "labels": list(labels)}


def ran(*ops: dict, policy: dict = POLICY) -> tuple[list[dict], list[dict]]:
    timed = [{**op, "t": 0} for op in (*BEGIN, *ops)]
    out = run_script({"name": "vouch", "policy": policy, "actors": ACTORS, "ops": timed})
    return out["outcomes"][len(BEGIN) :], out["events"]


def test_a_held_message_goes_on_without_the_marks_an_operator_vouches_for() -> None:
    forward = {"op": "send", "from": "b", "to": "c", "schema": "m/1", "body": {"text": "y"}}
    outcomes, events = ran(SEND, vouch(0, "secret"), {"op": "recv", "actor": "b"}, forward, SEND)
    assert outcomes[1] == {"r": "ok", "v": None}
    assert outcomes[2]["v"]["labels"] == ["client:acme", "untrusted:@in"]
    # The one that took it carries what was left, and its own rule lets it write on.
    assert outcomes[3]["r"] == "ok"
    # The sender carries what it carried: what it sends next is held as before.
    assert outcomes[4] == {"r": "ok", "v": 1}
    said = [event for event in events if event["kind"] == "message_vouched"]
    assert [(e["hold"], e["operator"], e["labels"]) for e in said] == [(0, "op", ["secret"])]
    at = events.index(said[0])
    assert events[at + 1]["kind"] == "delivered" and events[at + 1]["labels"] == ["client:acme", "untrusted:@in"]
    assert not any(event["kind"] == "message_released" for event in events)


def test_nothing_is_taken_off_that_is_not_carried_or_that_the_rule_does_not_name() -> None:
    wrong = [
        vouch(0, "other"),
        vouch(0, "untrusted:@in"),
        vouch(0, "secret", "untrusted:@in"),
    ]
    outcomes, events = ran(SEND, *wrong, {"op": "recv", "actor": "b"})
    assert [outcome["r"] for outcome in outcomes[1:4]] == ["denied"] * 3
    assert outcomes[4]["v"] is None
    denied = [event for event in events if event["kind"] == "denied"]
    assert [event["labels"] for event in denied] == [["other"], ["untrusted:@in"], ["untrusted:@in"]]
    assert all(event["actor"] == "operator:op" and event["what"] == "vouch" and event["hold"] == 0 for event in denied)
    # Not said as it is to be said: an error, nothing recorded, and held still.
    odd = [vouch(0), vouch(0, "secret", "secret"), vouch(0, 5), vouch(0, "secret", operator=5), vouch(7, "secret")]
    odd += [{"op": "vouch", "hold": 0, "operator": "op"}, {"op": "vouch", "hold": True, "operator": "op", "labels": []}]
    outcomes, events = ran(SEND, *odd, vouch(0, "client:acme", "secret"))
    assert [outcome["r"] for outcome in outcomes[1:-1]] == ["error"] * len(odd)
    assert outcomes[-1]["r"] == "ok"
    assert [event["labels"] for event in events if event["kind"] == "message_vouched"] == [["client:acme", "secret"]]
    assert not any(event["kind"] == "denied" for event in events)


def test_a_held_file_is_recorded_as_leaving_without_the_marks_vouched_for() -> None:
    emit = {"op": "emit", "actor": "a", "name": "out.txt", "digest": DIGEST}
    mine = ["secret", "client:acme"]
    outcomes, events = ran(emit, emit, vouch(0, *FILE), vouch(0, *mine), vouch(1, "none"), vouch(1, "secret"))
    assert [outcome["r"] for outcome in outcomes[2:]] == ["denied", "ok", "denied", "ok"]
    kinds = [event["kind"] for event in events]
    assert "file_out_released" not in kinds and kinds.count("file_out_vouched") == 2
    left = [event for event in events if event["kind"] == "thing_left"]
    assert [event["labels"] for event in left] == [["untrusted:@in"], ["client:acme", "untrusted:@in"]]
    first = events[kinds.index("file_out_vouched")]
    assert (first["hold"], first["operator"], first["labels"]) == (0, "op", sorted(mine))
    assert kinds[kinds.index("file_out_vouched") + 1] == "thing_left"


def test_only_a_rule_that_holds_says_what_may_be_vouched_for_and_it_is_in_the_policys_digest() -> None:
    with_it = parse_policy(POLICY)
    assert with_it.messages[1].vouch == {"secret", "client:*"} and with_it.messages[0].vouch == frozenset()
    assert with_it.files_out[0].vouch == {"secret", "client:*"}
    without = copy.deepcopy(POLICY)
    del without["allow"]["message"][1]["vouch"], without["allow"]["file_out"][0]["vouch"]
    other = copy.deepcopy(POLICY)
    other["allow"]["message"][1]["vouch"] = ["secret"]
    digests = {parse_policy(policy).digest() for policy in (POLICY, without, other)}
    assert len(digests) == 3
    for kind, at in (("message", 0), ("message", 2), ("file_out", 0)):
        for hold in (False, None):
            wrong = copy.deepcopy(POLICY)
            wrong["allow"][kind][at] |= {"vouch": "secret", "hold": hold}
            if hold is None:
                del wrong["allow"][kind][at]["hold"]
            with pytest.raises(PolicyError, match="`vouch` goes with `hold`"):
                parse_policy(wrong)
    # That a thing is from outside is not vouched away, by its name or by a beginning that takes it in.
    for value in ("", "a*b", [], 5, ["ok", 5], "*", "u*", "untrusted:*", "untrusted:@in", ["secret", "untrusted:x"]):
        wrong = copy.deepcopy(POLICY)
        wrong["allow"]["message"][1]["vouch"] = value
        with pytest.raises(PolicyError):
            parse_policy(wrong)


def test_what_can_come_to_be_carried_counts_what_an_operator_may_take_off() -> None:
    policy, manifests = parse_policy(POLICY), [parse_manifest(one) for one in ACTORS]
    assert check(policy, manifests) == []
    result = carried(policy, manifests)
    # Through the held rule each mark can come without those that may be taken off: so what is from
    # outside reaches c through a rule that names `secret`, and `secret` itself does not.
    assert set(result.marks["b"]) == set(FILE)
    # A mark nothing is marked with, named to be taken off, is found as one named to pass over is.
    typo = copy.deepcopy(POLICY)
    typo["allow"]["message"][1]["vouch"] = ["secert"]
    assert [(f.code, f.text) for f in check(parse_policy(typo), manifests)] == [
        ("unmatched-label", "allow.message[1].vouch: nothing is ever marked 'secert'")
    ]
    assert set(result.marks["c"]) == {"client:acme", "untrusted:@in"}
    held = "a writes to b (m/1, allow.message[1], if an operator lets it through and takes off"
    assert result.marks["b"]["untrusted:@in"][-1] == f"{held} 'client:acme', 'secret')"
    assert result.marks["b"]["secret"][-1] == f"{held} 'client:acme')"
    assert result.marks["c"]["untrusted:@in"][-1] == "b writes to c (m/1, allow.message[2])"
    assert (
        "a to b (m/1), once a carries 'client:acme', 'secret', 'untrusted:@in': passed over by allow.message[0]; "
        "held for an operator by allow.message[1], who may take off 'client:acme', 'secret'"
    ) in result.closes
    # Without it nothing of the file gets past b.
    plain = copy.deepcopy(POLICY)
    del plain["allow"]["message"][1]["vouch"]
    assert carried(parse_policy(plain), manifests).marks["c"] == {}
    # A rule for files that passes one over, with another that holds and lets marks be taken off.
    files = copy.deepcopy(POLICY)
    files["allow"]["file_out"].insert(0, {"actor": "a", "types": "text/*", "max_bytes": 99, "not_with": "secret"})
    closes = carried(parse_policy(files), manifests).closes
    assert any(
        line.endswith("allow.file_out[1] (held for an operator, who may take off 'client:acme', 'secret')")
        for line in closes
    ), closes


def test_a_message_that_names_things_is_not_vouched_for() -> None:
    policy = copy.deepcopy(POLICY)
    policy["schema"]["pic/1"] = {"it": "thing"}
    policy["allow"]["message"].append({"from": "a", "to": "b", "schema": "pic/1", "hold": True, "vouch": "secret"})
    ports = {"in": {**PORTS["in"], "p": "pic/1"}, "out": {**PORTS["out"], "p": "pic/1"}}
    actors = [{"actor": {"id": name, "class": "deliberative"}, "ports": ports} for name in "abc"]
    pic = {"op": "send", "from": "a", "to": "b", "schema": "pic/1", "body": {"it": DIGEST}}
    ops = [*BEGIN, pic, vouch(0, "secret"), {"op": "approve", "hold": 0, "operator": "op"}]
    out = run_script({"name": "v", "policy": policy, "actors": actors, "ops": [{**op, "t": 0} for op in ops]})
    outcomes, events = out["outcomes"][len(BEGIN) :], out["events"]
    assert [outcome["r"] for outcome in outcomes] == ["ok", "denied", "ok"]
    denied = [event for event in events if event["kind"] == "denied"]
    assert [(event["hold"], event["what"]) for event in denied] == [(0, "vouch")]
    assert denied[0]["reason"].startswith("it names things") and "labels" not in denied[0]
    assert not any(event["kind"] == "message_vouched" for event in events)
