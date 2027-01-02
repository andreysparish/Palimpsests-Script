"""Things: what the kernel knows by a digest, who holds them, and the messages that name them."""

from __future__ import annotations

import copy
import hashlib
import json

import pytest

from conftest import build
from palimpsests_script import (
    ActorNotRunning,
    JournalUnavailable,
    Message,
    PolicyDenied,
    PolicyError,
    ScriptError,
    check,
    parse_manifest,
    parse_policy,
)
from palimpsests_script import journal as j
from palimpsests_script.cli import main
from palimpsests_script.model import (
    MAX_THING_BYTES,
    Schema,
    is_digest,
    is_media_type,
    is_type_pattern,
    thing_pattern,
    type_matches,
)
from palimpsests_script.script import _Journal, run_script


def d(n: int) -> str:
    return hashlib.sha256(f"thing {n}".encode()).hexdigest()


def actor(actor_id: str, ins: dict, outs: dict) -> dict:
    return {"actor": {"id": actor_id, "class": "deliberative"}, "ports": {"in": ins, "out": outs}}


ACTORS = [
    actor("planner", {"a": "any/1"}, {"p": "pic/1", "a": "any/1"}),
    actor("worker", {"p": "pic/1", "a": "any/1"}, {"a": "any/1"}),
]

POLICY = {
    "version": 1,
    "schema": {"pic/1": {"note": "str", "image": "thing:image/*"}, "any/1": {"it": "thing"}},
    "allow": {
        "message": [
            {"from": "planner", "to": "worker", "schema": "pic/1"},
            {"from": "planner", "to": "worker", "schema": "any/1"},
            {"from": "worker", "to": "planner", "schema": "any/1"},
        ],
        "thing": [
            {"actor": "planner", "types": ["image/*", "text/plain"], "max_bytes": 1000},
            {"actor": "worker", "types": "application/pdf", "max_bytes": 10},
        ],
    },
    "stop": [{"when": {"budget": "messages", "over": 50, "window_ms": 1000}, "target": "@all", "level": "pause"}],
}


def pic(n: int) -> Message:
    return Message("planner", "worker", "pic/1", {"note": "look", "image": d(n)})


def anything(sender: str, to: str, n: int) -> Message:
    return Message(sender, to, "any/1", {"it": d(n)})


@pytest.fixture
def things():
    kernel, journal = build(POLICY, ACTORS)
    kernel.start()
    return kernel, journal


def reasons(journal) -> list[str]:
    return [event.fields["reason"] for event in journal.events if event.kind == j.DENIED]


def test_what_a_text_is_taken_for():
    assert is_digest(d(1)) and not any(is_digest(x) for x in (d(1).upper(), d(1)[:63], d(1) + "0", "", 7, None))
    assert all(is_media_type(x) for x in ("image/png", "a/b", "image/vnd.x+y-z", "x/" + "y" * 63))
    wrong = ("image", "image/", "/png", "Image/png", "image/*", "*/*", "a/b/c", "image/p ng", "x/" + "y" * 64, "", 7)
    assert not any(is_media_type(x) for x in wrong)
    assert all(is_type_pattern(x) for x in ("image/png", "image/*", "*/*"))
    assert not any(is_type_pattern(x) for x in ("*/png", "image", "*", "image/**", "", None))
    assert type_matches("*/*", "a/b") and type_matches("image/*", "image/png") and type_matches("a/b", "a/b")
    assert not type_matches("image/*", "text/plain") and not type_matches("image/png", "image/jpeg")
    assert not type_matches("image/*", "image") and not type_matches("imag/*", "image/png")
    assert thing_pattern("thing") == "*/*" and thing_pattern("thing:image/*") == "image/*"
    assert all(thing_pattern(x) is None for x in ("things", "thing:", "thing:image", "str", "thing:*/png", 7))


def test_a_field_that_takes_a_thing_takes_a_digest():
    schema = Schema("two/1", {"b": "thing:text/plain", "a": "thing", "n": "int"})
    schema.validate({"a": d(1), "b": d(2), "n": 1})
    # In the order of the fields' names, whatever order the body is in.
    assert schema.things({"n": 1, "b": d(2), "a": d(1)}) == [("*/*", d(1)), ("text/plain", d(2))]
    for value in ("x", d(1).upper(), 7, None, [d(1)]):
        with pytest.raises(Exception, match="digest"):
            schema.validate({"a": value, "b": d(2), "n": 1})
    with pytest.raises(Exception, match="unknown type"):
        Schema("bad/1", {"a": "thing:"})
    with pytest.raises(Exception, match="unknown type"):
        Schema("bad/1", {"a": 7})


def test_a_policy_with_no_rule_for_things_has_the_digest_it_had():
    plain = copy.deepcopy(POLICY)
    del plain["allow"]["thing"]
    del plain["schema"]["pic/1"], plain["schema"]["any/1"]
    plain["allow"]["message"] = []
    with_none = parse_policy(plain)
    assert with_none.things == () and "things" not in json.dumps(with_none.digest())
    # Stated: the digest of this policy before there were things.
    assert with_none.digest() == parse_policy({**plain, "allow": {"message": []}}).digest()
    policy = parse_policy(POLICY)
    assert policy.digest() != with_none.digest()
    assert policy.thing_rule("planner", "image/png") == 0 and policy.thing_rule("planner", "text/plain") == 0
    assert policy.thing_rule("planner", "text/html") is None and policy.thing_rule("worker", "image/png") is None
    assert policy.thing_rule("worker", "application/pdf") == 1 and policy.thing_rule("nobody", "image/png") is None
    one = copy.deepcopy(POLICY)
    one["allow"]["thing"][0]["max_bytes"] = 999
    assert parse_policy(one).digest() != policy.digest()


@pytest.mark.parametrize(
    "rule",
    [
        {"actor": "planner", "types": "image", "max_bytes": 1},
        {"actor": "planner", "types": [], "max_bytes": 1},
        {"actor": "planner", "types": ["image/png", 3], "max_bytes": 1},
        {"actor": "planner", "max_bytes": 1},
        {"actor": "planner", "types": "image/png"},
        {"actor": "planner", "types": "image/png", "max_bytes": 0},
        {"actor": "planner", "types": "image/png", "max_bytes": MAX_THING_BYTES + 1},
        {"actor": "planner", "types": "image/png", "max_bytes": True},
        {"actor": "planner", "types": "image/png", "max_bytes": 1.0},
        {"types": "image/png", "max_bytes": 1},
        {"actor": "planner", "types": "image/png", "max_bytes": 1, "more": 1},
    ],
)
def test_a_rule_for_things_that_is_not_one_is_refused(rule):
    with pytest.raises(PolicyError):
        parse_policy({"version": 1, "allow": {"thing": [rule]}})


def test_the_largest_rule_is_taken_and_the_check_holds_a_made_policy_to_the_same():
    largest = {"actor": "planner", "types": "*/*", "max_bytes": MAX_THING_BYTES}
    policy = parse_policy({"version": 1, "allow": {"thing": [largest]}})
    manifests = [parse_manifest(a) for a in ACTORS]
    assert check(policy, manifests) == []
    rule = policy.things[0]
    for spoilt in (
        type(rule)(rule.actors, frozenset(), 1),
        type(rule)(rule.actors, frozenset({"image"}), 1),
        type(rule)(rule.actors, rule.types, 0),
        type(rule)(rule.actors, rule.types, True),
        type(rule)(rule.actors, rule.types, MAX_THING_BYTES + 1),
    ):
        found = check(type(policy)(version=1, things=(spoilt,)), manifests)
        assert [finding.code for finding in found] == ["bad-rule"]
    unknown = type(rule)(frozenset({"nobody"}), rule.types, 1)
    assert [f.code for f in check(type(policy)(version=1, things=(unknown,)), manifests)] == ["unknown-actor"]


def test_a_thing_is_kept_named_and_handed_over(things):
    kernel, journal = things
    assert not kernel.held(d(1)) and not kernel.holds("planner", d(1))
    kernel.put("planner", d(1), "image/png", 10)
    assert kernel.held(d(1)) and kernel.holds("planner", d(1))
    assert journal.events[-1].kind == j.THING_KEPT
    assert journal.events[-1].fields == {"actor": "planner", "digest": d(1), "type": "image/png", "size": 10, "rule": 0}
    kernel.send(pic(1))
    # Sent is not handed over.
    assert not kernel.holds("worker", d(1))
    with pytest.raises(PolicyDenied, match="does not hold"):
        kernel.send(anything("worker", "planner", 1))
    got = kernel.recv("worker")
    assert got.body["image"] == d(1) and kernel.holds("worker", d(1))
    assert [event.kind for event in journal.events[-2:]] == [j.THING_GIVEN, j.DELIVERED]
    given = journal.events[-2].fields
    sent = pic(1).digest()
    assert given == {
        "to": "worker",
        "from": "planner",
        "digest": d(1),
        "type": "image/png",
        "size": 10,
        "message": sent,
    }
    kernel.send(anything("worker", "planner", 1))
    kernel.drop_thing("planner", d(1))
    assert journal.events[-1].kind == j.THING_DROPPED and not kernel.holds("planner", d(1))
    with pytest.raises(PolicyDenied, match="does not hold"):
        kernel.send(pic(1))
    with pytest.raises(PolicyDenied, match="not held"):
        kernel.drop_thing("planner", d(1))
    # Handed back, it is the planner's again; the worker holds it all along.
    assert kernel.recv("planner").body == {"it": d(1)}
    assert kernel.holds("planner", d(1)) and kernel.holds("worker", d(1))


def test_what_cannot_be_kept_is_refused_in_fixed_words(things):
    kernel, journal = things
    tries = [
        (("planner", "no", "image/png", 1), "not named by a digest"),
        (("planner", d(1), "image", 1), "type is not a media type"),
        (("planner", d(1), "image/png", -1), "size is not one a thing can have"),
        (("planner", d(1), "image/png", MAX_THING_BYTES + 1), "size is not one a thing can have"),
        (("planner", d(1), "image/png", True), "size is not one a thing can have"),
        (("planner", d(1), "image/png", 1.0), "size is not one a thing can have"),
        (("planner", d(1), "text/html", 1), "no rule allows it"),
        (("worker", d(1), "image/png", 1), "no rule allows it"),
        (("planner", d(1), "image/png", 1001), "larger than its rule allows"),
        (("planner", 7, "image/png", 1), "digest is not text"),
        (("planner", d(1), None, 1), "type is not text"),
    ]
    for call, reason in tries:
        with pytest.raises(PolicyDenied):
            kernel.put(*call)
        assert reasons(journal)[-1] == reason
    kernel.put("planner", d(1), "image/png", 1000)
    kernel.put("planner", d(1), "image/png", 1000)
    for call, reason in [
        (("planner", d(1), "text/plain", 1000), "held as another type"),
        (("planner", d(1), "image/png", 999), "held with another size"),
    ]:
        with pytest.raises(PolicyDenied):
            kernel.put(*call)
        assert reasons(journal)[-1] == reason
    with pytest.raises(PolicyDenied):
        kernel.put("nobody", d(1), "image/png", 1)
    with pytest.raises(PolicyDenied, match="digest is not text"):
        kernel.drop_thing("planner", None)
    assert "digest" not in journal.events[-1].fields and "type" not in journal.events[-1].fields
    # What was refused says which thing it was about, once that can be said.
    denied = [event.fields for event in journal.events if event.kind == j.DENIED]
    assert denied[-3] == {
        "actor": "planner",
        "what": "thing",
        "reason": "held with another size",
        "digest": d(1),
        "type": "image/png",
    }


def test_a_message_names_things_of_the_kind_its_field_takes(things):
    kernel, journal = things
    kernel.put("planner", d(2), "text/plain", 5)
    with pytest.raises(PolicyDenied, match="another type"):
        kernel.send(pic(2))
    with pytest.raises(PolicyDenied, match="schema mismatch"):
        kernel.send(Message("planner", "worker", "pic/1", {"note": "look", "image": "x"}))
    kernel.send(anything("planner", "worker", 2))
    kernel.recv("worker")
    assert journal.events[-2].fields["type"] == "text/plain"


def test_an_operators_version_names_no_thing_the_sender_could_not():
    held = copy.deepcopy(POLICY)
    held["allow"]["message"][0]["hold"] = True
    kernel, _ = build(held, ACTORS)
    kernel.start()
    kernel.put("planner", d(1), "image/png", 10)
    kernel.put("planner", d(2), "text/plain", 10)
    hold = kernel.send(pic(1))
    for image, why in ((d(9), "does not hold"), (d(2), "another type"), ("x", "schema mismatch")):
        with pytest.raises(PolicyDenied, match=why):
            kernel.replace(hold, "op", {"note": "x", "image": image})
    kernel.replace(hold, "op", {"note": "instead", "image": d(1)})
    assert kernel.recv("worker").body["note"] == "instead" and kernel.holds("worker", d(1))


def test_a_budget_on_things_and_an_actor_that_is_not_running():
    bounded = copy.deepcopy(POLICY)
    bounded["stop"].append(
        {"when": {"budget": "things", "over": 1, "window_ms": 1000}, "target": "planner", "level": "pause"}
    )
    kernel, _ = build(bounded, ACTORS)
    kernel.start()
    kernel.put("planner", d(1), "image/png", 10)
    with pytest.raises(ActorNotRunning):
        kernel.put("planner", d(2), "image/png", 10)
    assert not kernel.held(d(2))
    for call in (lambda: kernel.drop_thing("planner", d(1)), lambda: kernel.refuse_thing("planner", "x")):
        with pytest.raises(ActorNotRunning):
            call()
    assert kernel.holds("planner", d(1))


def test_a_refusal_by_the_one_who_reads_the_file_is_on_the_record(things):
    kernel, journal = things
    with pytest.raises(PolicyDenied, match="no file"):
        kernel.refuse_thing("planner", "no file")
    assert journal.events[-1].fields == {"actor": "planner", "what": "thing", "reason": "no file"}
    with pytest.raises(ScriptError):
        kernel.refuse_thing("planner", 7)
    with pytest.raises(PolicyDenied):
        kernel.refuse_thing("nobody", "x")


def test_a_thing_that_cannot_be_handed_over_is_not_and_the_journal_is_down():
    journal = _Journal()
    kernel, _ = build(POLICY, ACTORS, journal=journal)
    kernel.start()
    kernel.put("planner", d(1), "image/png", 10)
    kernel.send(pic(1))
    journal.fail_give = True
    with pytest.raises(JournalUnavailable, match="hand a thing over"):
        kernel.recv("worker")
    assert not kernel.holds("worker", d(1)) and journal.given == []
    journal.broken = journal.fail_give = False
    kernel.recover_journal("op")
    kernel.operator_resume("op", "@all")
    assert kernel.recv("worker").body["image"] == d(1)
    assert journal.given == [("worker", d(1))] and kernel.holds("worker", d(1))
    assert [event.kind for event in journal.events[-2:]] == [j.THING_GIVEN, j.DELIVERED]


def test_a_new_run_begins_with_nothing_held(things):
    kernel, _ = things
    kernel.put("planner", d(1), "image/png", 10)
    kernel.full_stop("op")
    kernel.reset_full_stop("op")
    kernel.start()
    assert not kernel.held(d(1)) and not kernel.holds("planner", d(1))
    kernel.put("planner", d(1), "text/plain", 3)
    assert kernel.holds("planner", d(1))


def test_what_one_actor_holds_a_thing_as_is_nothing_to_another(things):
    kernel, journal = things
    kernel.put("planner", d(1), "image/png", 10)
    # The same bytes, said to be something else: kept, as if nobody had.
    kernel.put("worker", d(1), "application/pdf", 7)
    assert reasons(journal) == []
    kernel.send(pic(1))
    kernel.recv("worker")
    # Handed a thing it knows as something else, the worker holds it as what it knew.
    kernel.put("worker", d(1), "application/pdf", 7)
    with pytest.raises(PolicyDenied):
        kernel.put("worker", d(1), "application/pdf", 10)
    kernel.drop_thing("planner", d(1))
    # Given up, it is still what it was to the one who gave it up.
    with pytest.raises(PolicyDenied):
        kernel.put("planner", d(1), "text/plain", 10)
    assert reasons(journal) == ["held with another size", "held as another type"]
    kernel.put("planner", d(1), "image/png", 10)
    assert kernel.holds("planner", d(1)) and kernel.held(d(1))


def test_the_two_halves_of_having_a_thing_kept(things):
    kernel, journal = things
    assert kernel.ask_put("planner", "image/png") == 1000
    for kind, reason in (
        ("image", "type is not a media type"),
        ("text/html", "no rule allows it"),
        (7, "type is not text"),
    ):
        with pytest.raises(PolicyDenied):
            kernel.ask_put("planner", kind)
        assert reasons(journal)[-1] == reason
    # Asked for one kind, a thing is not kept as another its actor has no rule for.
    for kind in ("text/html", "image"):
        with pytest.raises(PolicyDenied, match="no rule"):
            kernel.kept("planner", d(1), kind, 1)
    kernel.kept("planner", d(1), "image/png", 1)
    assert kernel.holds("planner", d(1))


def test_the_script_runner_knows_the_calls():
    script = {
        "policy": POLICY,
        "actors": ACTORS,
        "ops": [
            {"op": "start", "t": 1},
            {"op": "put", "actor": "planner", "digest": d(1), "type": "image/png", "size": 10, "t": 2},
            {"op": "refuse_thing", "actor": "planner", "reason": "x", "t": 3},
            {"op": "drop", "actor": "planner", "digest": d(1), "t": 4},
            {"op": "journal", "fail_give": True, "t": 5},
        ],
    }
    result = run_script(script)
    assert [outcome["r"] for outcome in result["outcomes"]] == ["ok", "ok", "denied", "ok", "ok"]
    # A call that is not written as its call is written is an error, as any other is.
    assert run_script({**script, "ops": [{"op": "put", "actor": "planner", "t": 1}]})["outcomes"] == [{"r": "error"}]


def test_a_packed_run_names_its_directory_for_things(tmp_path, capsys):
    (tmp_path / "policy.toml").write_text(
        'version = 1\n[[allow.thing]]\nactor = "only"\ntypes = "image/png"\nmax_bytes = 10\n', encoding="utf-8"
    )
    (tmp_path / "only.toml").write_text('[actor]\nid = "only"\nclass = "deliberative"\n', encoding="utf-8")
    run = 'policy = "policy.toml"\njournal = "j.pala"\n{}[watchdog]\ndir = "w"\nsilence_ms = 5000\n'
    actor_table = '[[actor]]\nmanifest = "only.toml"\nprogram = "x"\n'
    file = tmp_path / "run.toml"
    file.write_text(run.format("") + actor_table, encoding="utf-8")
    assert main(["pack", str(file)]) == 2
    assert "needs 'things'" in capsys.readouterr().err
    file.write_text(run.format("things = 7\n") + actor_table, encoding="utf-8")
    assert main(["pack", str(file)]) == 2
    file.write_text(run.format('things = "kept"\n') + actor_table, encoding="utf-8")
    assert main(["pack", str(file), "-o", str(tmp_path / "run.json")]) == 0
    assert json.loads((tmp_path / "run.json").read_text(encoding="utf-8"))["things"] == "kept"
