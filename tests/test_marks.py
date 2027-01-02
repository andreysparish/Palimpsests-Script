"""Before a run: which marks each actor can come to carry, and what the rules then close to it."""

from __future__ import annotations

import json
from pathlib import Path

from palimpsests_script import check, parse_manifest, parse_policy
from palimpsests_script.cli import main
from palimpsests_script.marks import carried, told

POLICY = {
    "version": 1,
    "schema": {
        "task/1": {"text": "str"},
        "report/1": {"text": "str"},
        "file/1": {"name": "str", "file": "thing:text/*"},
    },
    "allow": {
        "message": [
            {"from": "planner", "to": "worker", "schema": "task/1", "not_with": "untrusted:*"},
            {"from": "worker", "to": "planner", "schema": "report/1", "not_with": "secret"},
            {"from": "worker", "to": "planner", "schema": "report/1", "hold": True},
            {"from": "worker", "to": "clerk", "schema": "report/1", "not_with": "client:*"},
        ],
        "tool": [
            {"actor": ["planner", "worker"], "tool": "add"},
            {"actor": "clerk", "tool": "sum", "returns_untrusted": False},
        ],
        "file_in": [
            {
                "to": "worker",
                "schema": "file/1",
                "types": "text/*",
                "max_bytes": 1000,
                "labels": ["secret", "client:acme"],
            }
        ],
        "file_out": [
            {"actor": "worker", "types": "text/*", "max_bytes": 100, "not_with": "secret"},
            {"actor": "worker", "types": "text/plain", "max_bytes": 100, "hold": True},
            {"actor": "planner", "types": "text/*", "max_bytes": 100, "not_with": "secret"},
        ],
        "search": [
            {"actor": "clerk", "collection": "laws", "labels": ["law"]},
            {"actor": "clerk", "collection": "notes", "returns_untrusted": False},
        ],
        "board": [{"area": "notes", "write": ["worker"], "read": ["reader"]}],
    },
    "stop": [{"when": {"budget": "messages", "over": 50, "window_ms": 60000}, "target": "worker", "level": "pause"}],
}


def actor(name: str, **more: object) -> dict:
    return {"actor": {"id": name, "class": "deliberative"}, **more}


ACTORS = [
    actor("planner", ports={"out": {"t": "task/1"}, "in": {"r": "report/1"}}),
    actor("worker", ports={"in": {"t": "task/1", "f": "file/1"}, "out": {"r": "report/1"}}),
    actor("clerk", ports={"in": {"r": "report/1"}}),
    actor("reader", io={"reads_untrusted": True}),
    actor("idle"),
]


def worked(policy: dict = POLICY, actors: list[dict] = ACTORS):
    parsed, manifests = parse_policy(policy), [parse_manifest(one) for one in actors]
    assert check(parsed, manifests) == []
    return carried(parsed, manifests)


def test_what_each_actor_can_come_to_carry_and_one_way_it_comes() -> None:
    result = worked()
    marks = {name: set(labels) for name, labels in result.marks.items()}
    file = {"secret", "client:acme", "untrusted:@in"}
    assert marks["worker"] == file | {"untrusted:tool:add"}
    # What the worker carries reaches the planner only if an operator lets a held message through: a
    # file's marks come together, and the open rule names one of them.
    assert marks["planner"] == file | {"untrusted:tool:add"}
    # To the clerk nothing of the file gets: its rule names one of the marks that come together. What
    # came by itself does; its own searches mark it, and a tool said to hand back nothing from outside
    # does not.
    assert marks["clerk"] == {"untrusted:tool:add", "law", "untrusted:search:laws"}
    # A board hands on all its writers carry, to one marked from the first by its manifest.
    assert marks["reader"] == file | {"untrusted:tool:add", "untrusted:reader"}
    assert marks["idle"] == set()
    ways = result.marks
    assert ways["worker"]["secret"] == ("a file comes in to worker (allow.file_in[0])",)
    held = "worker writes to planner (report/1, allow.message[2], if an operator lets it through)"
    assert ways["planner"]["untrusted:@in"] == ("a file comes in to worker (allow.file_in[0])", held)
    assert ways["planner"]["secret"][-1] == held
    assert ways["planner"]["untrusted:tool:add"] == ("planner calls the tool add (allow.tool[0])",)
    assert ways["clerk"]["untrusted:tool:add"] == (
        "worker calls the tool add (allow.tool[0])",
        "worker writes to clerk (report/1, allow.message[3])",
    )
    assert ways["reader"]["untrusted:reader"] == ("reader reads what is from outside, by its manifest",)
    assert ways["reader"]["secret"][-1] == "worker writes on the board's notes, which reader reads (allow.board[0])"
    assert ways["clerk"]["law"] == ("clerk searches laws (allow.search[0])",)


def test_what_marks_close_hold_or_leave_open() -> None:
    closes = worked().closes
    file = "'client:acme', 'secret', 'untrusted:@in'"
    assert closes == [
        f"planner to worker (task/1), once planner carries {file}: passed over by allow.message[0]; "
        "no rule is left, and the message is refused",
        "planner to worker (task/1), once planner carries 'untrusted:tool:add': passed over by allow.message[0]; "
        "no rule is left, and the message is refused",
        f"worker to clerk (report/1), once worker carries {file}: passed over by allow.message[3]; "
        "no rule is left, and the message is refused",
        f"worker to planner (report/1), once worker carries {file}: passed over by allow.message[1]; "
        "held for an operator by allow.message[2]",
        f"worker writing out text/*, once it carries {file}: passed over by allow.file_out[0]; "
        "the other rules of such kinds open to it, by kind and size: allow.file_out[1] (held for an operator)",
        f"planner writing out text/*, once it carries {file}: passed over by allow.file_out[2]; "
        "no other rule of such kinds is open to it, and the file is refused",
        "clerk, once it carries what is from outside ('untrusted:search:laws', 'untrusted:tool:add'): "
        "refused calling a tool (sum)",
        "planner, once it carries what is from outside ('untrusted:@in', 'untrusted:tool:add'): "
        "refused calling a tool (add)",
        "worker, once it carries what is from outside ('untrusted:@in', 'untrusted:tool:add'): "
        "refused calling a tool (add)",
    ]


def chain(*rules: dict, **more: object) -> dict:
    """Actors a, b, c, d with one schema, a file that comes in to a, and these rules for messages."""
    allow = {"message": list(rules), "file_in": [{"to": "a", "schema": "file/1", "types": "text/*", "max_bytes": 9}]}
    schema = {"m/1": {"text": "str"}, "file/1": {"name": "str", "file": "thing:text/*"}}
    return {"version": 1, "schema": schema, "allow": {**allow, **more.pop("allow", {})}, **more}


ports = {"in": {"m": "m/1", "f": "file/1"}, "out": {"m": "m/1"}}
FOUR = [actor(name, ports=ports) for name in "abcd"]


def rule(sender: str, receiver: str, **more: object) -> dict:
    return {"from": sender, "to": receiver, "schema": "m/1", **more}


def test_a_mark_goes_as_far_as_the_rules_let_it_however_many_hands_it_passes() -> None:
    # Through a held rule, then on through open ones, then through another held one: each is followed.
    far = chain(rule("a", "b", hold=True), rule("b", "c"), rule("c", "d", hold=True))
    marks = worked(far, FOUR).marks
    assert all("untrusted:@in" in marks[name] for name in "abcd")
    assert len(marks["d"]["untrusted:@in"]) == 4
    assert marks["d"]["untrusted:@in"][1:] == (
        "a writes to b (m/1, allow.message[0], if an operator lets it through)",
        "b writes to c (m/1, allow.message[1])",
        "c writes to d (m/1, allow.message[2], if an operator lets it through)",
    )
    # A way that waits for no operator is the one given, where there is one, however long it is.
    open_too = chain(rule("a", "d", hold=True), rule("a", "b"), rule("b", "c"), rule("c", "d"))
    way = worked(open_too, FOUR).marks["d"]["untrusted:@in"]
    assert len(way) == 4 and not any("operator" in step for step in way)
    # A board hands on what a message brought, and a message what a board did.
    budget = {"when": {"budget": "board_patches", "over": 9, "window_ms": 1000}, "target": "b", "level": "pause"}
    board = chain(
        rule("a", "b"),
        rule("c", "d"),
        allow={"board": [{"area": "x", "write": ["b"], "read": ["c"]}]},
        stop=[budget],
    )
    marks = worked(board, FOUR).marks
    assert marks["d"]["untrusted:@in"][-2:] == (
        "b writes on the board's x, which c reads (allow.board[0])",
        "c writes to d (m/1, allow.message[1])",
    )
    # Each rule for files marks the one it is for, with its own marks.
    two = chain(rule("a", "b"))
    two["allow"]["file_in"].append(
        {"to": "c", "schema": "file/1", "types": "text/plain", "max_bytes": 9, "labels": "pic"}
    )
    marks = worked(two, FOUR).marks
    assert set(marks["c"]) == {"pic", "untrusted:@in"} and "pic" not in marks["a"]
    assert marks["c"]["pic"] == ("a file comes in to c (allow.file_in[1])",)


def test_marks_that_come_together_stay_together() -> None:
    # A file's own mark and the mark of what is from outside: a rule that names either passes over both.
    secret = chain(rule("a", "b", not_with="secret"), rule("a", "b", not_with="untrusted:*"))
    secret["allow"]["file_in"][0]["labels"] = "secret"
    result = worked(secret, FOUR)
    assert result.marks["b"] == {}
    assert result.closes == [
        "a to b (m/1), once a carries 'secret', 'untrusted:@in': passed over by allow.message[0], allow.message[1]; "
        "no rule is left, and the message is refused"
    ]
    # One that holds outside data from the first hands nothing on through a rule that names such data.
    reads = [actor("a", ports=ports, io={"reads_untrusted": True}), *FOUR[1:]]
    alone = chain(
        rule("a", "b", not_with="untrusted:a"),
        allow={"search": [{"actor": "a", "collection": "laws", "labels": ["law"], "returns_untrusted": False}]},
    )
    result = worked(alone, reads)
    assert set(result.marks["a"]) == {"law", "untrusted:a", "untrusted:@in"} and result.marks["b"] == {}
    # The rule that decides is the first that names nothing of what came together: only those before
    # it are said to pass the sender over.
    order = chain(rule("a", "b", not_with="none*"), rule("a", "b", not_with="untrusted:*"), rule("a", "b", hold=True))
    order["allow"]["file_in"][0]["labels"] = "none:1"
    assert worked(order, FOUR).closes == [
        "a to b (m/1), once a carries 'none:1', 'untrusted:@in': passed over by allow.message[0], allow.message[1]; "
        "held for an operator by allow.message[2]"
    ]
    # Whatever is given it, it is read once: what an actor always carries is not lost with a second look.
    parsed, manifests = parse_policy(alone), (parse_manifest(one) for one in reads)
    assert "untrusted:a" in carried(parsed, manifests).marks["a"]


def test_what_else_is_closed_to_one_that_holds_outside_data() -> None:
    policy = chain(rule("a", "b"))
    policy["allow"] |= {
        "stop_request": [{"from": "b", "target": "a", "level": "pause"}],
        "signal": [{"from": "b", "signal": "alarm"}, {"from": "b", "signal": "note"}],
    }
    policy["stop"] = [{"when": {"signal": "alarm"}, "target": "a", "level": "pause"}]
    assert worked(policy, FOUR).closes == [
        "b, once it carries what is from outside ('untrusted:@in'): refused asking for a stop; "
        "a signal that stops an actor (alarm)"
    ]
    # A name that could be taken for more than a name is said as what it is.
    odd = {"version": 1, "allow": {"tool": [{"actor": "a", "tool": "add\nb: can come to carry no mark"}]}}
    assert all("\n" not in line for line in told(worked(odd, FOUR[:1])))
    # A policy that says nothing of marks: only what the kernel gives of itself.
    plain = {"version": 1, "allow": {"tool": [{"actor": "idle", "tool": "add", "returns_untrusted": False}]}}
    result = worked(plain, [actor("idle")])
    assert result.marks == {"idle": {}} and result.closes == []
    assert told(result)[-1] == "no mark an actor can come to carry is named by a rule, and nothing is closed by one"
    # The first rule for an actor and a collection, or a tool, is the one that answers.
    first = {
        "version": 1,
        "allow": {
            "search": [
                {"actor": "a", "collection": "laws", "labels": ["one"]},
                {"actor": ["a", "b"], "collection": "laws", "labels": ["later"]},
            ]
        },
    }
    marks = worked(first, FOUR[:2]).marks
    assert "later" not in marks["a"] and "later" in marks["b"]


def test_the_command_says_it_in_lines_or_as_json(tmp_path: Path, capsys) -> None:
    policy = tmp_path / "policy.toml"
    policy.write_text(
        """
version = 1
[schema."report/1"]
text = "str"
[schema."file/1"]
name = "str"
file = "thing:text/*"
[[allow.message]]
from = "worker"
to = "planner"
schema = "report/1"
not_with = "secret"
[[allow.file_in]]
to = "worker"
schema = "file/1"
types = "text/*"
max_bytes = 1000
labels = ["secret"]
""",
        encoding="utf-8",
    )
    worker, planner = tmp_path / "worker.toml", tmp_path / "planner.toml"
    worker.write_text(
        '[actor]\nid = "worker"\nclass = "deliberative"\n[ports.in]\nf = "file/1"\n[ports.out]\nr = "report/1"\n',
        encoding="utf-8",
    )
    planner.write_text(
        '[actor]\nid = "planner"\nclass = "deliberative"\n[ports.in]\nr = "report/1"\n', encoding="utf-8"
    )
    args = ["marks", str(policy), str(worker), str(planner)]
    assert main(args) == 0
    said = capsys.readouterr().out.splitlines()
    assert said[:2] == ["planner: can come to carry no mark", "worker: can come to carry 2 mark(s)"]
    assert said[2] == "    'secret': a file comes in to worker (allow.file_in[0])" and said[4] == ""
    assert said[5:] == [
        "what marks close, hold or leave open, to one that carries those that came together and no others:",
        "    worker to planner (report/1), once worker carries 'secret', 'untrusted:@in': "
        "passed over by allow.message[0]; no rule is left, and the message is refused",
    ]
    assert main([*args, "--json"]) == 0
    out = capsys.readouterr().out
    as_json = json.loads(out)
    assert out.isascii() and set(as_json) == {"marks", "closes"}
    assert as_json["marks"]["worker"]["secret"] == ["a file comes in to worker (allow.file_in[0])"]
    assert len(as_json["closes"]) == 1
    # A policy that may not run is not worked out; nor is a file that is not there.
    assert main(["marks", str(policy), str(worker)]) == 2
    assert "the policy may not run as it is" in capsys.readouterr().err
    assert main(["marks", str(tmp_path / "none.toml"), str(worker)]) == 2
    assert "none.toml" in capsys.readouterr().err
    assert main([*args, str(worker)]) == 2 and "an actor is given twice" in capsys.readouterr().err
    planner.write_bytes(b'[actor]\nid = "planner\xff"\n')
    assert main(args) == 2 and "text in UTF-8" in capsys.readouterr().err


def test_what_a_source_s_answer_marks_with_is_carried_by_who_may_ask_it() -> None:
    asking = json.loads(json.dumps(POLICY))
    asking["allow"]["query"] = [
        {"actor": "clerk", "source": "claims", "free": True, "labels": ["rec"]},
        # Never come to for the clerk: the first rule for that actor, source and query answers.
        {"actor": ["clerk", "idle"], "source": "claims", "free": True, "labels": ["other"]},
        {"actor": "idle", "source": "rates", "query": "all", "sql": "select 1", "returns_untrusted": False},
    ]
    result = carried(parse_policy(asking), [parse_manifest(one) for one in ACTORS])
    marks = {name: set(labels) for name, labels in result.marks.items()}
    assert {"rec", "untrusted:query:claims"} <= marks["clerk"] and "other" not in marks["clerk"]
    assert marks["idle"] == {"other", "untrusted:query:claims"}
    ways = result.marks
    assert ways["clerk"]["rec"] == ("clerk asks the source claims (allow.query[0])",)
    assert ways["idle"]["other"] == ("idle asks the source claims (allow.query[1])",)
