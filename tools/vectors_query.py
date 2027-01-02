"""Scripts for `tools/gen_vectors.py`: what an actor asks of a source of records outside the run.

Kept apart only to keep each file of the tools small.
"""

from __future__ import annotations

import copy

from vectors_search import ADD, MEND, REPORT, TASK

BY_POLICY = "select no, state from claims where policy = %(policy)s and open = %(open)s limit %(most)s"
GIVEN = {"policy": "A-17", "open": True, "most": 5}


def ask(actor: str, source: str, query: str = "by_policy", params: object = None) -> dict:
    given = copy.deepcopy(GIVEN) if params is None else params
    return {"op": "query", "actor": actor, "source": source, "query": query, "params": given}


def free(actor: str, source: str, sql: str = "select count(*) from claims") -> dict:
    return {"op": "query_free", "actor": actor, "source": source, "sql": sql}


def answer(number: int, *rows: object, columns: object = ("no", "state")) -> dict:
    return {"op": "query_answer", "ask": number, "answer": {"columns": list(columns), "rows": list(rows)}}


def fail(number: int, reason: str = "the source does not answer") -> dict:
    return {"op": "query_fail", "ask": number, "reason": reason}


def query_parts(policy: dict) -> dict:
    """Rules for who asks which source what, and rules that pass over one who carries what came back."""
    asking = copy.deepcopy(policy)
    asking["allow"]["query"] = [
        # Answered from here, an actor carries the rule's mark and the kernel's own; an answer has two rows at most.
        {
            "actor": ["worker", "planner"],
            "source": "claims",
            "query": "by_policy",
            "sql": BY_POLICY,
            "params": {"policy": "text", "open": "boolean", "most": "integer"},
            "labels": ["client"],
            "max_rows": 2,
        },
        # A query that takes nothing, of what an operator vouched for: it marks no one.
        {
            "actor": "worker",
            "source": "rates",
            "query": "all",
            "sql": "select * from rates",
            "returns_untrusted": False,
        },
        # The reader writes what it asks itself.
        {"actor": "reader", "source": "claims", "free": True},
        # Never come to for the planner, who is named above; the holder goes by it.
        {
            "actor": ["planner", "holder"],
            "source": "claims",
            "query": "by_policy",
            "sql": "select 1",
            "labels": ["z", "other"],
            "max_rows": 60,
        },
        # The holder may also write what it asks: another rule than the one of that name.
        {"actor": "holder", "source": "claims", "free": True, "max_rows": 1},
        # One who carries what is from outside is passed over by this rule; for the worker there is
        # another after it, for the planner none.
        {
            "actor": ["worker", "planner"],
            "source": "rates",
            "free": True,
            "not_with": ["untrusted:*", "client"],
            "returns_untrusted": False,
        },
        {"actor": "worker", "source": "rates", "free": True, "max_rows": 1, "returns_untrusted": False},
    ]
    asking["allow"]["message"] = [
        {"from": "planner", "to": "worker", "schema": "task/1", "not_with": "client"},
        {"from": "worker", "to": "planner", "schema": "report/1", "not_with": "untrusted:query:*"},
    ]
    asking["stop"] = [
        *asking["stop"],
        {"when": {"budget": "queries", "over": 4, "window_ms": 60000}, "target": "planner", "level": "pause"},
        {"when": {"budget": "queries", "over": 9, "window_ms": 60000}, "target": "reader", "level": "pause"},
    ]
    return asking


def query_scripts(start: dict, policy: dict) -> list[dict]:
    START = start
    POLICY = query_parts(policy)
    far = 2**63 - 1
    return [
        {
            "name": "an actor asks a source what a rule lets it ask, carries what the rule says, and what it was shown is recorded",
            "policy": POLICY,
            "ops": [
                # Before a run there is nothing to ask and nothing to answer.
                ask("worker", "claims"),
                free("reader", "claims"),
                answer(0),
                fail(0),
                START,
                # Carrying nothing yet, the worker calls a tool and reports.
                ADD,
                REPORT,
                # What an operator vouched for marks no one: the worker goes on as it did.
                ask("worker", "rates", "all", {}),
                answer(1, columns=["rate"]),
                ADD,
                REPORT,
                # Asked of the claims, it carries the rule's mark and the kernel's from then on, answered or not.
                ask("worker", "claims"),
                ADD,
                REPORT,
                answer(3, [17, "open"], [18, None]),
                # Answered, a question is open no longer.
                answer(3, [17, "open"]),
                fail(3),
                answer(99),
                fail(99),
                # Who may ask what: by the first rule that names the actor, the source and the query.
                ask("planner", "rates", "all", {}),
                ask("reader", "claims"),
                ask("worker", "claims", "all", {}),
                ask("worker", "rates"),
                ask("ghost", "claims"),
                ask("holder", "claims", "by_policy", {}),
                free("worker", "claims"),
                free("reader", "rates"),
                free("ghost", "claims"),
                free("reader", "claims", "select є"),
                free("holder", "claims"),
                # A source is named as a collection is, and a query by its name.
                ask("worker", "Claims"),
                ask("worker", ""),
                ask("worker", "../claims"),
                ask("worker", "c" * 65),
                ask("worker", "c" * 1025),
                ask("worker", "nul"),
                ask("worker", "claims", "By_policy"),
                ask("worker", "claims", "by_Policy"),
                ask("worker", "claims", ""),
                ask("worker", "claims", "1st"),
                ask("worker", "claims", "_x"),
                ask("worker", "claims", "by-policy"),
                ask("worker", "claims", "q" * 65),
                ask("worker", "claims", "q" * 1025),
                free("reader", "Claims"),
                free("reader", "c" * 1025),
                # What the actor writes itself is something, and no longer than is taken.
                free("reader", "claims", ""),
                free("reader", "claims", "s" * 8001),
                free("reader", "claims", "s" * 7999 + "є"),
                # What is given is what the query takes: every name, no other, each of its kind.
                ask("worker", "claims", params={}),
                ask("worker", "claims", params={"policy": "A-17", "open": True}),
                ask("worker", "claims", params={**GIVEN, "more": 1}),
                ask("worker", "claims", params={**GIVEN, "policy": 17}),
                ask("worker", "claims", params={**GIVEN, "policy": None}),
                ask("worker", "claims", params={**GIVEN, "policy": "p" * 1025}),
                ask("worker", "claims", params={**GIVEN, "open": 1}),
                ask("worker", "claims", params={**GIVEN, "open": "true"}),
                ask("worker", "claims", params={**GIVEN, "most": True}),
                ask("worker", "claims", params={**GIVEN, "most": 5.0}),
                ask("worker", "claims", params={**GIVEN, "most": 1.5}),
                ask("worker", "claims", params={**GIVEN, "most": "5"}),
                ask("worker", "claims", params={**GIVEN, "most": far + 1}),
                ask("worker", "claims", params={**GIVEN, "most": [5]}),
                ask("worker", "claims", params={**GIVEN, "policy": {"a": 1}}),
                ask("worker", "rates", "all", {"x": 1}),
                # The longest and the farthest that are taken.
                ask("worker", "claims", params={"policy": "є" * 1024, "open": False, "most": far}),
                ask("worker", "claims", params={"policy": "", "open": False, "most": -far - 1}),
            ],
        },
        {
            "name": "what came back from a source is held to what an answer is and to what its rule lets it have",
            "policy": POLICY,
            "ops": [
                START,
                ask("worker", "claims"),
                ask("holder", "claims", "by_policy", {}),
                free("reader", "claims"),
                free("holder", "claims"),
                # An answer is as an answer is written, and has no more rows than its rule lets it: one
                # that is not is refused, and the question stays open.
                answer(0, [1, "a"], [2, "b"], [3, "c"]),
                {"op": "query_answer", "ask": 0, "answer": [[1, "a"]]},
                {"op": "query_answer", "ask": 0, "answer": None},
                {"op": "query_answer", "ask": 0, "answer": "none"},
                {"op": "query_answer", "ask": 0, "answer": {"columns": ["no", "state"]}},
                {"op": "query_answer", "ask": 0, "answer": {"rows": []}},
                {"op": "query_answer", "ask": 0, "answer": {"columns": ["no"], "rows": [], "more": 1}},
                {"op": "query_answer", "ask": 0, "answer": {"columns": "no", "rows": []}},
                {"op": "query_answer", "ask": 0, "answer": {"columns": ["no"], "rows": {}}},
                answer(0, columns=[]),
                answer(0, columns=["c"] * 65),
                answer(0, columns=["c" * 129]),
                answer(0, columns=[5]),
                answer(0, columns=[None]),
                answer(0, [1]),
                answer(0, [1, "a", "b"]),
                answer(0, []),
                answer(0, {"no": 1, "state": "a"}),
                answer(0, "row"),
                answer(0, [1.5, "a"]),
                answer(0, [far + 1, "a"]),
                answer(0, [[1], "a"]),
                answer(0, [{"a": 1}, "a"]),
                answer(0, [1, "x" * 4001]),
                # Every kind of thing a row has, the longest text, the farthest numbers; columns of one name.
                answer(0, [None, True], [-far - 1, "є" * 4000], columns=["c" * 128, "c" * 128]),
                # A question that could not be answered is recorded as that, for a reason that is a text.
                ask("worker", "claims"),
                fail(4, "r" * 1025),
                fail(4),
                fail(4),
                # One the reader wrote itself, answered with nothing found.
                answer(2, columns=["count"]),
                # The holder's rule by name lets an answer be long, and marks with its own marks; the one
                # by which it writes what it asks lets one row.
                answer(1, *[[n] for n in range(61)], columns=["n"]),
                answer(1, *[[n] for n in range(60)], columns=["n"]),
                answer(3, [1], [2], columns=["n"]),
                answer(3, [1], columns=["n"]),
            ],
        },
        {
            "name": "what a source's answer marks an actor with keeps it from what a rule says one so marked may not do",
            "policy": POLICY,
            "ops": [
                START,
                TASK,
                ask("planner", "claims"),
                # The planner carries the mark: its rule passes it over, and there is no other.
                TASK,
                # So with what it would ask of the rates in its own words: the rule for that names
                # what it carries, and that is said with what kept it back.
                free("planner", "rates"),
                # Asking is counted, and a budget of it stops the one who asks too much.
                ask("planner", "claims"),
                ask("planner", "claims"),
                ask("planner", "claims"),
                ask("planner", "claims"),
                # Paused, it can still be answered; stopped, it cannot, and that is recorded once.
                answer(1, [1, "a"]),
                {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "stop"},
                answer(2, [1, "a"]),
                answer(2, [1, "a"]),
                # That the one who asked is gone is said before anything is made of the reason.
                fail(0, "r" * 1025),
                fail(0),
                # The worker asked nothing: it carries nothing, and the first rule for the rates lets it
                # ask; what that rule says is not from outside marks no one.
                REPORT,
                free("worker", "rates"),
                answer(3, [1], [2], columns=["rate"]),
                REPORT,
                ask("worker", "claims"),
                REPORT,
                # Marked from outside, it calls no tool; it may ask the source again.
                ADD,
                ask("worker", "claims"),
                # Passed over by the first rule for the rates now, it goes by the one after: one row.
                free("worker", "rates"),
                answer(6, [1], [2], columns=["rate"]),
                answer(6, [1], columns=["rate"]),
                # The reader reads what is from outside already, and may ask.
                free("reader", "claims"),
                # After a full stop nothing is answered.
                {"op": "full_stop", "operator": "op-1"},
                answer(3, [1, "a"]),
                fail(3),
                ask("worker", "claims"),
                free("reader", "claims"),
            ],
        },
        {
            "name": "asking a source is counted before anything is made of what is asked",
            "policy": POLICY,
            "ops": [
                START,
                *[ask("planner", "claims", "q" * 1025)] * 4,
                ask("planner", "claims"),
                # So it is with what an actor writes itself.
                *[free("reader", "Claims")] * 10,
                free("reader", "claims"),
            ],
        },
        {
            "name": "a journal that fails in the middle of asking a source leaves nothing half done",
            "policy": POLICY,
            "ops": [
                START,
                # The question could not be recorded: it is not open, and the one who asked carries nothing.
                {"op": "journal", "fail_kind": "query_asked"},
                ask("worker", "claims"),
                *MEND,
                answer(0, [1, "a"]),
                fail(0),
                ADD,
                REPORT,
                # Nor when what is asked could not be kept.
                {"op": "journal", "fail_keep": True},
                ask("worker", "claims"),
                *MEND,
                answer(1, [1, "a"]),
                ADD,
                ask("worker", "claims"),
                # An answer that could not be recorded, or kept, was not given: the question is open still.
                {"op": "journal", "fail_kind": "query_answered"},
                answer(2, [1, "a"]),
                *MEND,
                {"op": "journal", "fail_keep": True},
                answer(2, [1, "a"]),
                *MEND,
                answer(2, [1, "a"]),
                answer(2, [1, "a"]),
                # So with a question that could not be answered.
                ask("worker", "claims"),
                {"op": "journal", "fail_kind": "query_failed"},
                fail(3),
                *MEND,
                fail(3),
                fail(3),
                # And with one whose asker is gone.
                ask("worker", "claims"),
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
                {"op": "journal", "fail_kind": "query_failed"},
                answer(4, [1, "a"]),
                # The journal is mended, and the worker is left stopped.
                *MEND[:2],
                answer(4, [1, "a"]),
                answer(4, [1, "a"]),
            ],
        },
    ]


def query_checks(policy: dict, actors: list[dict]) -> list[dict]:
    POLICY = query_parts(policy)
    named = {"source": "claims", "query": "by_policy", "sql": "select 1"}
    # A rule for one nobody is; rules after one that names all their actors for the same source and
    # query; one for another query, and one by which the actor writes what it asks, which are others.
    odd = copy.deepcopy(POLICY)
    odd["allow"]["query"] = [
        {"actor": ["worker", "nobody"], **named},
        {"actor": "worker", **named, "max_rows": 1},
        {"actor": ["worker", "planner"], **named},
        {"actor": "worker", **named, "query": "other"},
        {"actor": "worker", "source": "claims", "free": True},
        {"actor": ["planner", "worker"], "source": "claims", "free": True, "labels": "client"},
        {"actor": "worker", "source": "claims", "free": True, "max_rows": 3},
        {"actor": "worker", **named, "source": "other"},
    ]
    narrower = copy.deepcopy(POLICY)
    narrower["allow"]["query"] = [{"actor": ["worker", "planner"], **named}, {"actor": "worker", **named}]
    wider = copy.deepcopy(POLICY)
    wider["allow"]["query"] = narrower["allow"]["query"][::-1]
    # A mark an answer gives is one a rule can name; one like it that nothing gives keeps no one back.
    unmatched = copy.deepcopy(POLICY)
    unmatched["allow"]["message"][0]["not_with"] = ["client", "cleint", "cl*", "clients"]
    # The rules of asking are in the digest: each of these is another policy.
    fewer = copy.deepcopy(POLICY)
    fewer["allow"]["query"][0]["max_rows"] = 3
    trusted = copy.deepcopy(POLICY)
    trusted["allow"]["query"][2]["returns_untrusted"] = False
    unmarked = copy.deepcopy(POLICY)
    del unmarked["allow"]["query"][0]["labels"]
    reworded = copy.deepcopy(POLICY)
    reworded["allow"]["query"][0]["sql"] += " "
    renamed = copy.deepcopy(POLICY)
    renamed["allow"]["query"][1]["query"] = "every"
    other_kind = copy.deepcopy(POLICY)
    other_kind["allow"]["query"][0]["params"]["most"] = "text"
    other_name = copy.deepcopy(POLICY)
    other_name["allow"]["query"][0]["params"] = {"policy": "text", "open": "boolean", "least": "integer"}
    # A rule after one that passes some over is come to for those; one that passes the same over, or
    # more, is not. A mark it names that nothing gives keeps no one back.
    passing = copy.deepcopy(POLICY)
    passing["allow"]["query"] = [
        {"actor": "worker", **named, "not_with": "client"},
        {"actor": "worker", **named, "labels": "client"},
        {"actor": "worker", **named, "not_with": ["client", "untrusted:*"]},
        {"actor": "worker", "source": "claims", "free": True, "not_with": "cleint"},
    ]
    unpassing = copy.deepcopy(POLICY)
    del unpassing["allow"]["query"][5]["not_with"]
    unfree = copy.deepcopy(POLICY)
    unfree["allow"]["query"][2] = {"actor": "reader", "source": "claims", "query": "x", "sql": "select 1"}
    said = copy.deepcopy(POLICY)
    said["allow"]["query"][1] |= {"returns_untrusted": True, "max_rows": 50, "params": {}, "free": False}
    said["allow"]["query"][2] |= {"max_rows": 50, "returns_untrusted": True}
    return [
        {"name": "a policy with rules of asking a source", "policy": POLICY, "actors": actors},
        {"name": "rules of asking a source for nobody and never come to", "policy": odd, "actors": actors},
        {"name": "a rule of asking a source for fewer after one for more", "policy": narrower, "actors": actors},
        {"name": "a rule of asking a source for more after one for fewer", "policy": wider, "actors": actors},
        {"name": "a mark a source's answer gives is one a rule can name", "policy": unmatched, "actors": actors},
        {"name": "how many rows a rule lets an answer have is of the policy", "policy": fewer, "actors": actors},
        {"name": "whether what a source says is from outside is of the policy", "policy": trusted, "actors": actors},
        {"name": "what a source's answer marks with is of the policy", "policy": unmarked, "actors": actors},
        {"name": "what a rule asks of a source is of the policy, to the letter", "policy": reworded, "actors": actors},
        {"name": "a query's name is of the policy", "policy": renamed, "actors": actors},
        {"name": "the kind of what a query takes is of the policy", "policy": other_kind, "actors": actors},
        {"name": "the name of what a query takes is of the policy", "policy": other_name, "actors": actors},
        {"name": "whether the actor writes what it asks is of the policy", "policy": unfree, "actors": actors},
        {"name": "rules of asking a source that pass some over", "policy": passing, "actors": actors},
        {"name": "whom a rule of asking passes over is of the policy", "policy": unpassing, "actors": actors},
        {"name": "what a rule of asking a source has when it does not say, said", "policy": said, "actors": actors},
    ]


def query_malformed() -> list[dict]:
    small = {
        "version": 1,
        "allow": {"query": [{"actor": "a", "source": "claims", "query": "q", "sql": "select 1"}]},
    }

    def with_rule(**changes) -> dict:
        changed = copy.deepcopy(small)
        changed["allow"]["query"][0] |= changes
        return changed

    def without(key: str) -> dict:
        changed = copy.deepcopy(small)
        del changed["allow"]["query"][0][key]
        return changed

    wrong: list[dict] = []
    for value in ("", "Claims", ".claims", "a/b", "a b", "c" * 65, "джерело", 5, None, ["claims"], True, "nul", "a..b"):
        wrong.append(with_rule(source=value))
    for value in ("", "Q", "qQ", "1q", "_q", "q-1", "q.1", "q" * 65, "запит", "q\n", 5, None, ["q"], True):
        wrong.append(with_rule(query=value))
    for value in ("", "s" * 8001, 5, None, ["select 1"], True, {"sql": "select 1"}):
        wrong.append(with_rule(sql=value))
    kinds = ("number", "Text", "", "date", 5, None, True, ["text"], {"kind": "text"})
    for value in (
        5,
        "text",
        ["a"],
        [],
        True,
        *({"a": kind} for kind in kinds),
        {"A": "text"},
        {"aB": "text"},
        {"1a": "text"},
        {"": "text"},
        {"a-b": "text"},
        {"a" * 65: "text"},
        {f"p{n}": "text" for n in range(17)},
    ):
        wrong.append(with_rule(params=value))
    for value in (0, 1001, -1, "3", 1.5, 50.0, True, None, [50], 2**63):
        wrong.append(with_rule(max_rows=value))
    for key in ("returns_untrusted", "free"):
        for value in ("yes", 1, None, []):
            wrong.append(with_rule(**{key: value}))
    for value in ("untrusted:query:claims", "client*", "", ["client", ""], [], ["x"] * 33, 5, " client", "x" * 201):
        wrong.append(with_rule(labels=value))
    for value in ([], 5, None, [5], {"a": 1}):
        wrong.append(with_rule(actor=value))
    # A rule by which the actor writes what it asks writes nothing itself.
    wrong.append(with_rule(free=True))
    free = {"actor": "a", "source": "claims", "free": True}
    for more in ({"query": "q"}, {"sql": "select 1"}, {"params": {}}):
        wrong.append({"version": 1, "allow": {"query": [free | more]}})
    for value in ("", 5, ["client", ""], "cl*ent", [], ["x"] * 33, " client", "x" * 201, True):
        wrong.append(with_rule(not_with=value))
    wrong.append(with_rule(collection="claims"))
    wrong.append(with_rule(max_passages=9))
    for value in ({}, [5], "claims", 5, [[]], True):
        wrong.append({"version": 1, "allow": {"query": value}})
    wrong += [without(key) for key in ("source", "actor", "query", "sql")]
    # A budget counts what can be counted: this one, written wrongly, counts nothing.
    wrong.append(
        {
            "version": 1,
            "stop": [{"when": {"budget": "query", "over": 2, "window_ms": 5}, "target": "a", "level": "pause"}],
        }
    )
    return wrong
