"""Scripts for `tools/gen_vectors.py`: what an actor asks of the run's knowledge, and what it is answered.

Kept apart only to keep each file of the tools small.
"""

from __future__ import annotations

import copy

from vectors_things import d

TASK = {"op": "send", "from": "planner", "to": "worker", "schema": "task/1", "body": {"text": "go"}}
REPORT = {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}}
ADD = {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}}


MEND = [
    {"op": "journal", "broken": False},
    {"op": "recover_journal", "operator": "op-1"},
    {"op": "operator_resume", "operator": "op-1", "target": "@all"},
]


def ask(actor: str, collection: str, query: str = "what is said of stops") -> dict:
    return {"op": "search", "actor": actor, "collection": collection, "query": query}


def passage(n: int, at: int = 0, text: str = "a passage") -> dict:
    return {"doc": d(n), "at": at, "text": text}


def answer(number: int, *passages: object) -> dict:
    return {"op": "search_answer", "ask": number, "passages": list(passages)}


def fail(number: int, reason: str = "the collection is not there") -> dict:
    return {"op": "search_fail", "ask": number, "reason": reason}


def search_parts(policy: dict) -> dict:
    """Rules for who searches which collection, and rules that pass over one who carries what was found."""
    searching = copy.deepcopy(policy)
    searching["allow"]["search"] = [
        # Answered from here, an actor carries the rule's mark and the kernel's own; an answer has two passages at most.
        {"actor": ["worker", "planner"], "collection": "laws", "labels": ["law"], "max_passages": 2},
        # What an operator vouched for is not from outside, and marks no one.
        {"actor": "worker", "collection": "notes", "returns_untrusted": False},
        {"actor": "reader", "collection": "web.2026_a-b"},
        # Never come to for the planner, who is named above; the holder goes by it.
        {"actor": ["planner", "holder"], "collection": "laws", "labels": ["z", "other"], "max_passages": 64},
    ]
    searching["allow"]["message"] = [
        {"from": "planner", "to": "worker", "schema": "task/1", "not_with": "law"},
        {"from": "worker", "to": "planner", "schema": "report/1", "not_with": "untrusted:search:*"},
    ]
    searching["stop"] = [
        *searching["stop"],
        {"when": {"budget": "searches", "over": 3, "window_ms": 60000}, "target": "planner", "level": "pause"},
    ]
    return searching


def search_scripts(start: dict, policy: dict) -> list[dict]:
    START = start
    POLICY = search_parts(policy)
    far = 2**63 - 1
    return [
        {
            "name": "an actor asks what a rule lets it ask, carries what the rule says, and what it was shown is recorded",
            "policy": POLICY,
            "ops": [
                # Before a run there is nothing to ask and nothing to answer.
                ask("worker", "laws"),
                answer(0),
                fail(0),
                START,
                # Carrying nothing yet, the worker calls a tool and reports.
                ADD,
                REPORT,
                # What an operator vouched for marks no one: the worker goes on as it did.
                ask("worker", "notes", ""),
                answer(1),
                ADD,
                REPORT,
                # Asked of the laws, it carries the rule's mark and the kernel's from then on, answered or not.
                ask("worker", "laws"),
                ADD,
                REPORT,
                # Two passages of one document: the document is named once.
                answer(3, passage(1), passage(1, 40, "another of the same")),
                # Answered, a question is open no longer.
                answer(3, passage(1)),
                fail(3),
                answer(99),
                fail(99),
                # Who may ask what: by the first rule that names the actor and the collection.
                ask("planner", "notes"),
                ask("reader", "laws"),
                ask("worker", "web.2026_a-b"),
                ask("ghost", "laws"),
                ask("reader", "web.2026_a-b", "є"),
                ask("holder", "laws"),
                # A collection is named as one is, and a question is a text of no more than a name's length.
                ask("worker", "Laws"),
                ask("worker", ""),
                ask("worker", "../laws"),
                ask("worker", ".laws"),
                ask("worker", "laws/x"),
                ask("worker", "l" * 65),
                ask("worker", "l" * 1025),
                ask("worker", "l" * 1025, "q" * 1025),
                # A name some system takes for a device, or that is no directory's name on some system.
                ask("worker", "nul"),
                ask("worker", "com1.txt"),
                ask("worker", "laws."),
                ask("worker", "-laws"),
                ask("worker", "_laws"),
                ask("worker", "la..ws"),
                ask("worker", "laws", "q" * 1025),
                ask("worker", "laws", "q" * 1024),
                # An answer is as an answer is written, and has no more passages than its rule lets it: one
                # that is not is refused, and the question stays open.
                answer(6, passage(1), passage(2), passage(3)),
                {"op": "search_answer", "ask": 6, "passages": {"doc": d(1), "at": 0, "text": "x"}},
                {"op": "search_answer", "ask": 6, "passages": None},
                {"op": "search_answer", "ask": 6, "passages": "none"},
                answer(6, {**passage(1), "more": 1}),
                answer(6, {"doc": d(1), "at": 0}),
                answer(6, {"doc": d(1), "text": "x"}),
                answer(6, {"at": 0, "text": "x"}),
                answer(6, {"doc": d(1)[:-1], "at": 0, "text": "x"}),
                answer(6, {"doc": d(1).upper(), "at": 0, "text": "x"}),
                answer(6, {"doc": 5, "at": 0, "text": "x"}),
                answer(6, passage(1, -1)),
                answer(6, passage(1, far + 1)),
                answer(6, {"doc": d(1), "at": 1.5, "text": "x"}),
                answer(6, {"doc": d(1), "at": True, "text": "x"}),
                answer(6, {"doc": d(1), "at": "0", "text": "x"}),
                answer(6, passage(1, 0, "x" * 4001)),
                answer(6, {"doc": d(1), "at": 0, "text": 5}),
                answer(6, [passage(1)]),
                answer(6, "passage"),
                # The longest passage there is, at the last place there is; its length is counted in letters.
                answer(6, passage(2, far, "є" * 4000)),
                # A search that could not be made is recorded as that, for a reason that is a text.
                ask("worker", "laws"),
                fail(7, "r" * 1025),
                fail(7),
                fail(7),
                # The holder's rule lets an answer be long, and marks with its own mark.
                answer(5, *[passage(n) for n in range(64)]),
                answer(4),
            ],
        },
        {
            "name": "what a search marks an actor with keeps it from what a rule says one so marked may not do",
            "policy": POLICY,
            "ops": [
                START,
                TASK,
                ask("planner", "laws"),
                # The planner carries the mark: its rule passes it over, and there is no other.
                TASK,
                # Asking is counted, and a budget of it stops the one who asks too much.
                ask("planner", "laws"),
                ask("planner", "laws"),
                ask("planner", "laws"),
                ask("planner", "laws"),
                # Paused, it can still be answered; stopped, it cannot, and that is recorded once.
                answer(1, passage(1)),
                {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "stop"},
                answer(2, passage(1)),
                answer(2, passage(1)),
                # That the one who asked is gone is said before anything is made of the reason.
                fail(0, "r" * 1025),
                fail(0),
                # The worker asked nothing: it carries nothing.
                REPORT,
                ask("worker", "laws"),
                REPORT,
                ADD,
                # After a full stop nothing is answered.
                {"op": "full_stop", "operator": "op-1"},
                answer(3, passage(1)),
                fail(3),
                ask("worker", "laws"),
            ],
        },
        {
            "name": "asking is counted before anything is made of what is asked",
            "policy": POLICY,
            "ops": [START, *[ask("planner", "laws", "q" * 1025)] * 4, ask("planner", "laws")],
        },
        {
            "name": "a journal that fails in the middle of a search leaves nothing half done",
            "policy": POLICY,
            "ops": [
                START,
                # The question could not be recorded: it is not open, and the one who asked carries nothing.
                {"op": "journal", "fail_kind": "search_asked"},
                ask("worker", "laws"),
                *MEND,
                answer(0, passage(1)),
                fail(0),
                ADD,
                REPORT,
                # Nor when what is asked could not be kept.
                {"op": "journal", "fail_keep": True},
                ask("worker", "laws"),
                *MEND,
                answer(1, passage(1)),
                ADD,
                ask("worker", "laws"),
                # An answer that could not be recorded, or kept, was not given: the question is open still.
                {"op": "journal", "fail_kind": "search_answered"},
                answer(2, passage(1)),
                *MEND,
                {"op": "journal", "fail_keep": True},
                answer(2, passage(1)),
                *MEND,
                answer(2, passage(1)),
                answer(2, passage(1)),
                # So with a search that could not be made.
                ask("worker", "laws"),
                {"op": "journal", "fail_kind": "search_failed"},
                fail(3),
                *MEND,
                fail(3),
                fail(3),
                # And with one whose asker is gone.
                ask("worker", "laws"),
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
                {"op": "journal", "fail_kind": "search_failed"},
                answer(4, passage(1)),
                # The journal is mended, and the worker is left stopped.
                *MEND[:2],
                answer(4, passage(1)),
                answer(4, passage(1)),
            ],
        },
    ]


def search_checks(policy: dict, actors: list[dict]) -> list[dict]:
    POLICY = search_parts(policy)
    # A rule for one nobody is; a rule after one that names all its actors for the same collection; and a
    # rule after one that names only some of them, which is come to for the rest.
    odd = copy.deepcopy(POLICY)
    odd["allow"]["search"] = [
        {"actor": ["worker", "nobody"], "collection": "laws"},
        {"actor": "worker", "collection": "laws", "max_passages": 1},
        {"actor": ["worker", "planner"], "collection": "laws"},
        {"actor": "worker", "collection": "other"},
        {"actor": ["planner", "worker"], "collection": "laws", "labels": "law"},
    ]
    # One rule for fewer actors after one for more of the same collection: never come to. The other way
    # round, the second is come to for those the first does not name.
    narrower = copy.deepcopy(POLICY)
    narrower["allow"]["search"] = [
        {"actor": ["worker", "planner"], "collection": "laws"},
        {"actor": "worker", "collection": "laws"},
    ]
    wider = copy.deepcopy(POLICY)
    wider["allow"]["search"] = narrower["allow"]["search"][::-1]
    # A mark a search gives is one a rule can name; one like it that nothing gives keeps no one back.
    unmatched = copy.deepcopy(POLICY)
    unmatched["allow"]["message"][0]["not_with"] = ["law", "lwa", "la*", "laws"]
    # The rules of searching are in the digest: each of these is another policy.
    fewer = copy.deepcopy(POLICY)
    fewer["allow"]["search"][0]["max_passages"] = 3
    trusted = copy.deepcopy(POLICY)
    trusted["allow"]["search"][2]["returns_untrusted"] = False
    unmarked = copy.deepcopy(POLICY)
    del unmarked["allow"]["search"][0]["labels"]
    said = copy.deepcopy(POLICY)
    said["allow"]["search"][1] |= {"returns_untrusted": True, "max_passages": 8, "labels": None}
    said["allow"]["search"][2] |= {"max_passages": 8}
    return [
        {"name": "a policy with rules of searching", "policy": POLICY, "actors": actors},
        {"name": "rules of searching for nobody and never come to", "policy": odd, "actors": actors},
        {"name": "a rule of searching for fewer after one for more", "policy": narrower, "actors": actors},
        {"name": "a rule of searching for more after one for fewer", "policy": wider, "actors": actors},
        {"name": "a mark a search gives is one a rule can name", "policy": unmatched, "actors": actors},
        {"name": "how many passages a rule lets an answer have is of the policy", "policy": fewer, "actors": actors},
        {"name": "whether what is found is from outside is of the policy", "policy": trusted, "actors": actors},
        {"name": "what a search marks with is of the policy", "policy": unmarked, "actors": actors},
        {"name": "what a rule of searching has when it does not say, said", "policy": said, "actors": actors},
    ]


def search_malformed() -> list[dict]:
    small = {
        "version": 1,
        "allow": {"search": [{"actor": "a", "collection": "laws"}]},
    }

    def with_rule(**changes) -> dict:
        changed = copy.deepcopy(small)
        changed["allow"]["search"][0] |= changes
        return changed

    wrong: list[dict] = []
    odd = ("nul", "con.x", "com1", "lpt9.txt", "aux", "laws.", "-laws", "_laws", "laws-", "la..ws", "٣")
    for value in (
        "",
        "Laws",
        ".laws",
        "a/b",
        "a b",
        "a~b",
        "a+b",
        "a,b",
        "l" * 65,
        "закони",
        "a\n",
        5,
        None,
        ["laws"],
        True,
        *odd,
    ):
        wrong.append(with_rule(collection=value))
    for value in (0, 65, -1, "3", 1.5, 8.0, True, None, [8], 2**63):
        wrong.append(with_rule(max_passages=value))
    for value in ("yes", 1, None, []):
        wrong.append(with_rule(returns_untrusted=value))
    for value in ("untrusted:search:laws", "law*", "", ["law", ""], [], ["x"] * 33, 5, " law", "x" * 201):
        wrong.append(with_rule(labels=value))
    for value in ([], 5, None, [5], {"a": 1}):
        wrong.append(with_rule(actor=value))
    wrong.append(with_rule(not_with="law"))
    wrong.append(with_rule(tool="search"))
    wrong.append(with_rule(max_bytes=9))
    for value in ({}, [5], "laws", 5, [[]], True):
        wrong.append({"version": 1, "allow": {"search": value}})
    missing = copy.deepcopy(small)
    del missing["allow"]["search"][0]["collection"]
    wrong.append(missing)
    missing = copy.deepcopy(small)
    del missing["allow"]["search"][0]["actor"]
    wrong.append(missing)
    # A budget counts what can be counted: this one, written wrongly, counts nothing.
    wrong.append(
        {
            "version": 1,
            "stop": [{"when": {"budget": "search", "over": 2, "window_ms": 5}, "target": "a", "level": "pause"}],
        }
    )
    return wrong
