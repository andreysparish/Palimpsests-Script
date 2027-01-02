"""What an actor asks of a source of records outside the run: the rule, and how large an answer is."""

from __future__ import annotations

import copy

import pytest

from palimpsests_script import _query, policy, rules
from palimpsests_script.errors import PolicyError

NAMED = {
    "actor": ["clerk"],
    "source": "claims",
    "query": "by_policy",
    "sql": "select no from claims where policy = %(policy)s",
    "params": {"policy": "text"},
}
FREE = {"actor": "reader", "source": "claims", "free": True}


def parsed(*rules_: dict) -> policy.Policy:
    return policy.parse_policy({"version": 1, "allow": {"query": [copy.deepcopy(rule) for rule in rules_]}})


def test_a_rule_writes_what_is_asked_or_lets_the_actor_write_it() -> None:
    named, free = parsed(NAMED, FREE).queries
    assert (named.query, named.sql, dict(named.params)) == ("by_policy", NAMED["sql"], {"policy": "text"})
    assert (named.max_rows, named.returns_untrusted, named.labels) == (policy.ROWS, True, frozenset())
    assert (free.query, free.sql, dict(free.params)) == (None, None, {})
    found = parsed(NAMED, FREE)
    assert found.query_rule("clerk", "claims", "by_policy") == 0
    assert found.query_rule("clerk", "claims", None) is None
    assert found.query_rule("reader", "claims", None) == 1
    assert found.query_rule("reader", "claims", "by_policy") is None
    assert found.query_rule("clerk", "rates", "by_policy") is None


@pytest.mark.parametrize(
    "change",
    [
        {"sql": "s" * (policy.MAX_SQL + 1)},
        {"sql": ""},
        {"query": "By_policy"},
        {"params": {"policy": "number"}},
        {"params": {f"p{n}": "text" for n in range(policy.MAX_PARAMS + 1)}},
        {"max_rows": policy.MAX_ROWS + 1},
        {"free": True},
        {"source": "Claims"},
    ],
)
def test_a_rule_that_is_not_as_one_is_written_is_refused(change: dict) -> None:
    with pytest.raises(PolicyError):
        parsed(NAMED | change)


def test_the_longest_and_the_most_that_a_rule_takes_are_taken() -> None:
    most = {f"p{n}": "boolean" for n in range(policy.MAX_PARAMS)}
    (rule,) = parsed(NAMED | {"sql": "є" * policy.MAX_SQL, "params": most, "max_rows": policy.MAX_ROWS}).queries
    assert len(rule.sql) == policy.MAX_SQL and len(rule.params) == policy.MAX_PARAMS


def test_what_is_asked_is_of_the_policy_to_the_letter() -> None:
    digests = {
        parsed(NAMED).digest(),
        parsed(NAMED | {"sql": NAMED["sql"] + " "}).digest(),
        parsed(NAMED | {"params": {"policy": "integer"}}).digest(),
        parsed(NAMED | {"query": "other"}).digest(),
        parsed(NAMED | {"max_rows": 7}).digest(),
        parsed(FREE | {"actor": ["clerk"]}).digest(),
        policy.parse_policy({"version": 1}).digest(),
    }
    assert len(digests) == 7
    # A policy with no such rule is the policy it was before there were any.
    assert (
        policy.parse_policy({"version": 1, "allow": {"query": []}}).digest()
        == policy.parse_policy({"version": 1}).digest()
    )


def test_the_rules_are_said_with_what_they_ask_and_what_they_take() -> None:
    found = parsed(NAMED | {"labels": ["client"]}, FREE | {"returns_untrusted": False})
    said = rules.described(found)["queries"]
    assert [(rule["query"], rule["sql"], rule["params"]) for rule in said] == [
        ("by_policy", NAMED["sql"], ["policy: text"]),
        (None, None, []),
    ]
    assert [(rule["labels"], rule["returns_untrusted"], rule["max_rows"]) for rule in said] == [
        (["client"], True, policy.ROWS),
        ([], False, policy.ROWS),
    ]


def test_an_answer_is_no_larger_than_can_be_handed_over() -> None:
    cell = "x" * _query.MAX_CELL
    # Each cell is its text, two quotes and a comma or a bracket: 4003 bytes.
    fits = {"columns": ["c"], "rows": [[cell]] * 50}
    assert _query._shape(fits, 1000) == (50, 1)
    many = _query.MAX_ANSWER_BYTES // (_query.MAX_CELL + 5) + 1
    assert _query._shape({"columns": ["c"], "rows": [[cell]] * many}, 1000) is None
    # To the byte: what is kept is the canonical text, and its length in UTF-8 is what counts.
    head = len('{"columns":["c"],"rows":[[""]]}')
    exact = {"columns": ["c"], "rows": [["x" * (_query.MAX_ANSWER_BYTES - head)]]}
    assert _query._shape(exact, 1) is None  # longer than a cell may be
    rows = [["x" * 4000] for _ in range(130)]
    base = len('{"columns":["c"],"rows":[' + ",".join('["' + "x" * 4000 + '"]' for _ in rows) + "]}")
    pad = _query.MAX_ANSWER_BYTES - base - len(',["' + '"]')
    assert 0 < pad <= 4000
    assert _query._shape({"columns": ["c"], "rows": [*rows, ["y" * pad]]}, 1000) == (131, 1)
    assert _query._shape({"columns": ["c"], "rows": [*rows, ["y" * (pad + 1)]]}, 1000) is None
    # Letters of more than one byte count as their bytes.
    assert _query._shape({"columns": ["c"], "rows": [*rows, ["є" * (pad // 2 + 1)]]}, 1000) is None


def test_a_rule_passes_over_one_who_carries_what_it_names() -> None:
    found = parsed(FREE | {"not_with": "untrusted:*"}, FREE | {"max_rows": 1})
    assert found.query_rule("reader", "claims", None, []) == 0
    assert found.query_rule("reader", "claims", None, ["untrusted:query:claims"]) == 1
    only = parsed(FREE | {"not_with": ["untrusted:*", "secret"]})
    assert only.query_rule("reader", "claims", None, ["secret", "other"]) is None
    assert only.query_kept_back("reader", "claims", None, ["secret", "other", "untrusted:x"]) == [
        "secret",
        "untrusted:x",
    ]
    assert only.query_kept_back("clerk", "claims", None, ["secret"]) is None
    assert parsed(FREE).digest() != only.digest()
