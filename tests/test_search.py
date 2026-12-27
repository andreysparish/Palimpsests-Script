"""What an actor asks of the run's knowledge: the rule, the question on the record, the answer held to the rule."""

from __future__ import annotations

import copy

import pytest

from conftest import ACTORS, POLICY, build
from palimpsests_script import ActorNotRunning, PolicyDenied, PolicyError, ScriptError, parse_policy
from palimpsests_script import journal as j
from palimpsests_script._search import MAX_PASSAGE
from palimpsests_script.policy import SearchRule, check, is_collection

DOC = "ab" * 32


def searching(**rule) -> dict:
    policy = copy.deepcopy(POLICY)
    policy["allow"]["search"] = [{"actor": "worker", "collection": "laws", "labels": ["law"], **rule}]
    return policy


def passage(at: int = 0, text: str = "a passage", doc: str = DOC) -> dict:
    return {"doc": doc, "at": at, "text": text}


def test_a_question_is_recorded_and_marks_the_one_who_asked() -> None:
    kernel, journal = build(searching(max_passages=2))
    kernel.start()
    ask = kernel.search("worker", "laws", "what of stops")
    asked = journal.events[-1]
    assert asked.kind == j.SEARCH_ASKED
    assert asked.fields["labels"] == ["law", "untrusted:search:laws"] and asked.fields["rule"] == 0
    # It carries them from then on: what it may have read by then keeps it from a tool.
    with pytest.raises(PolicyDenied, match="untrusted"):
        kernel.tool_call("worker", "add", {})
    digest = kernel.search_answer(ask, [passage(), passage(9, "another")])
    answered = journal.events[-1]
    assert answered.fields["digest"] == digest
    assert answered.kind == j.SEARCH_ANSWERED
    assert (answered.fields["docs"], answered.fields["passages"]) == ([DOC], 2)
    with pytest.raises(ScriptError, match="no open search"):
        kernel.search_answer(ask, [])


def test_what_a_rule_does_not_let_through_is_refused_on_the_record() -> None:
    kernel, journal = build(searching())
    kernel.start()
    for actor, collection, why in [
        ("planner", "laws", "no rule allows it"),
        ("worker", "notes", "no rule allows it"),
        ("worker", "Laws", "not a collection's name"),
        ("worker", "x" * 1025, "collection is not text"),
    ]:
        with pytest.raises(PolicyDenied, match=why):
            kernel.search(actor, collection, "q")
        assert journal.events[-1].kind == j.DENIED
    with pytest.raises(PolicyDenied, match="query is not text"):
        kernel.search("worker", "laws", "\ud800")


def test_an_answer_is_held_to_what_an_answer_is_and_the_question_stays_open() -> None:
    kernel, journal = build(searching(max_passages=1, returns_untrusted=False))
    kernel.start()
    ask = kernel.search("worker", "laws", "q")
    assert journal.events[-1].fields["labels"] == ["law"]
    before = len(journal.events)
    wrong = [
        [passage(), passage()],
        (passage(),),
        {"doc": DOC},
        [passage(at=-1)],
        [passage(at=2**63)],
        [passage(at=True)],
        [passage(at=1.0)],
        [passage(text="x" * (MAX_PASSAGE + 1))],
        [passage(text="\ud800")],
        [passage(text=5)],
        [passage(doc=DOC.upper())],
        [passage(doc=5)],
        [{**passage(), "more": 1}],
        [{"doc": DOC, "at": 0}],
        ["passage"],
    ]
    for found in wrong:
        with pytest.raises(ScriptError, match="an answer is at most 1 passages"):
            kernel.search_answer(ask, found)
    assert len(journal.events) == before
    for number in (ask + 1, "0", True, None):
        with pytest.raises(ScriptError, match="no open search"):
            kernel.search_fail(number, "why")
    with pytest.raises(ScriptError, match="text"):
        kernel.search_fail(ask, 5)
    kernel.search_fail(ask, "the collection is not there")
    assert journal.events[-1].kind == j.SEARCH_FAILED
    with pytest.raises(ScriptError, match="no open search"):
        kernel.search_fail(ask, "again")


def test_one_who_was_stopped_is_not_answered() -> None:
    kernel, journal = build(searching())
    kernel.start()
    ask = kernel.search("worker", "laws", "q")
    from palimpsests_script import StopLevel

    kernel.operator_stop("op-1", "worker", StopLevel.STOP)
    with pytest.raises(ActorNotRunning, match="dropped: actor is stopped"):
        kernel.search_answer(ask, [])
    assert journal.events[-1].fields == {"actor": "worker", "ask": ask, "reason": "actor is stopped"}


def test_a_rule_is_read_and_checked() -> None:
    assert parse_policy(searching()).searches == (SearchRule(frozenset({"worker"}), "laws", frozenset({"law"})),)
    assert parse_policy(POLICY).digest() != parse_policy(searching()).digest()
    for name in ("laws", "a.b_c-1", "x" * 64):
        assert is_collection(name)
    odd = ("nul", "com1.x", "a.", "-a", "a-", "_a", "a..b", "٣")
    for name in ("", ".a", "A", "a/b", "x" * 65, "є", "a\n", 5, None, *odd):
        assert not is_collection(name)
    for wrong in (
        {"collection": 5},
        {"collection": "Laws"},
        {"max_passages": 0},
        {"max_passages": 65},
        {"max_passages": True},
        {"labels": "untrusted:x"},
        {"returns_untrusted": "no"},
        {"more": 1},
    ):
        with pytest.raises(PolicyError):
            parse_policy(searching(**wrong))
    policy = searching()
    del policy["allow"]["search"][0]["collection"]
    with pytest.raises(PolicyError, match="`collection` is required"):
        parse_policy(policy)
    # A rule for nobody, and one never come to; a rule made without the parser is held to what the parser holds one to.
    odd = searching()
    odd["allow"]["search"] += [{"actor": ["worker"], "collection": "laws"}, {"actor": "nobody", "collection": "x"}]
    from palimpsests_script import parse_manifest

    manifests = [parse_manifest(a) for a in ACTORS]
    codes = [found.code for found in check(parse_policy(odd), manifests)]
    assert codes == ["shadowed-rule", "unknown-actor"]
    made = parse_policy(searching())
    made = type(made)(version=1, searches=(SearchRule(frozenset(), "Laws", max_passages=0),))
    assert [found.code for found in check(made, manifests)] == ["bad-rule"]
    for labels in ({"untrusted:x"}, {"a*"}, {""}, {"x" * 201}, {5}, {str(n) for n in range(33)}):
        rule = SearchRule(frozenset({"worker"}), "laws", frozenset(labels))
        assert [found.code for found in check(type(made)(version=1, searches=(rule,)), manifests)] == ["bad-rule"]
    for passages, actors in ((65, {"worker"}), (True, {"worker"}), (8, set())):
        rule = SearchRule(frozenset(actors), "laws", max_passages=passages)
        assert [found.code for found in check(type(made)(version=1, searches=(rule,)), manifests)] == ["bad-rule"]
