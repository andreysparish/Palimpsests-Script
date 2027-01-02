"""What a packed run's policy lets, said for a program to show."""

from __future__ import annotations

import dataclasses
import json
from pathlib import Path

from palimpsests_script import policy as policies
from palimpsests_script import rules, starter
from palimpsests_script.cli import main
from palimpsests_script.policy import parse_policy


def test_the_policy_a_run_carries_is_given_rule_by_rule(tmp_path: Path, capsys) -> None:
    starter.make(tmp_path / "run", "documents", files=3, remember=6, ask_out=True)
    run_file = tmp_path / "run" / "run.json"
    assert main(["rules", str(run_file)]) == 0
    out = capsys.readouterr().out
    # One line, in ASCII, as a program that reads lines takes it.
    assert out.isascii() and out.count("\n") == 1
    told = json.loads(out)
    # Named as the kernel names it when the run begins.
    carried = parse_policy(json.loads(run_file.read_text(encoding="utf-8"))["policy"])
    assert told["digest"] == carried.digest() and told["more"] == 0
    sent = {"from": ["reader"], "to": ["checker"], "schema": "summary/1", "hold": False, "not_with": [], "vouch": []}
    assert sent in told["messages"] and told["names_more"] == 0
    # What was asked for when the run was made is what is said: files wait, and a board remembers.
    assert told["files_out"] and all(rule["hold"] is True for rule in told["files_out"])
    assert [rule["area"] for rule in told["boards"]] == ["said-before"]
    assert told["boards"][0]["writers"] == ["reader"] and told["boards"][0]["mode"] == "latest"
    converted = {rule["by"]: rule["makes"] for rule in told["files_in"]}
    assert converted["docx"] == "text/markdown" and all(rule["to"] == "reader" for rule in told["files_in"])
    # How much may be made of a file is said with how large the file may be.
    assert all(0 < rule["max_made_bytes"] < rule["max_bytes"] for rule in told["files_in"])
    stop = told["stops"][0]
    assert set(stop) == {"target", "level", "budget", "over", "window_ms", "signal"}
    assert stop["level"] in {"pause", "stop", "switch", "emergency"} and stop["over"] > 0
    # Every kind of rule is there, as a list, whether or not the policy has any of it.
    kinds = ("messages", "boards", "files_in", "files_out", "tools", "searches", "queries", "things", "signals")
    assert all(isinstance(told[kind], list) for kind in (*kinds, "stop_requests", "stops"))


def test_every_profile_s_policy_can_be_said(tmp_path: Path) -> None:
    beside = tmp_path / "bin"
    beside.mkdir()
    for name in ("pscript-journal-text", "pscript-journal-text.exe"):
        (beside / name).write_text("", encoding="utf-8")
        (beside / name).chmod(0o755)
    for profile in starter.listed():
        where = tmp_path / profile["name"]
        starter.make(where, profile["name"], beside=beside)
        told = rules.of_run(where / "run.json")
        json.dumps(told, ensure_ascii=True)
        named = {name for rule in told["messages"] for name in (*rule["from"], *rule["to"])}
        assert named and named <= set(profile["actors"]), (profile["name"], named)
        assert len(told["digest"]) == 64


def test_no_more_is_given_than_a_program_is_to_show(tmp_path: Path) -> None:
    many = [{"from": f"a{n}", "to": "b", "schema": "s/1"} for n in range(rules.RULES_AT_MOST + 7)]
    wide = {"from": [f"w{n}" for n in range(rules.NAMES_AT_MOST + 9)], "to": "b", "schema": "s/1"}
    policy = parse_policy({"version": 1, "schema": {"s/1": {"text": "str"}}, "allow": {"message": [wide, *many]}})
    told = rules.described(policy)
    assert len(told["messages"]) == rules.RULES_AT_MOST and told["more"] == 8
    # Names cut from a rule are counted, so that no one is said not to be let who is.
    assert len(told["messages"][0]["from"]) == rules.NAMES_AT_MOST and told["names_more"] == 9


def test_what_is_no_packed_run_is_said_to_be_none(tmp_path: Path, capsys) -> None:
    cases = {
        "none.json": None,
        "text.json": "not json",
        "list.json": "[]",
        "bare.json": '{"actors": []}',
        "odd.json": '{"policy": {"version": 1, "allow": {"message": [{"from": 3}]}}}',
        "deep.json": "[" * 100_000,
        # A name that cannot be written as UTF-8 is no name.
        "lone.json": '{"policy": {"version": 1, "schema": {"s/1": {"t": "str"}}, "allow": {"message": '
        '[{"from": "a\\ud800", "to": "b", "schema": "s/1"}]}}}',
    }
    for name, text in cases.items():
        path = tmp_path / name
        if text is not None:
            path.write_text(text, encoding="utf-8")
        assert main(["rules", str(path)]) == 2, name
        assert name in capsys.readouterr().err


def test_every_part_of_every_rule_is_said_or_is_named_as_left_out() -> None:
    # A policy with one rule of every kind, each part of it unlike what it is when nothing is written.
    p, some = policies, frozenset
    policy = p.Policy(
        version=1,
        messages=(p.MessageRule(some({"a"}), some({"b"}), "s/1", True, some({"x:*"}), some({"y:*"})),),
        boards=(p.BoardRule("notes", some({"a"}), some({"b"}), "latest"),),
        tools=(p.ToolRule(some({"a"}), "clock", False),),
        things=(p.ThingRule(some({"a"}), some({"text/plain"}), 10),),
        files_in=(p.FileInRule("a", "f/1", some({"application/pdf"}), 90, ("pdf", "text/plain", 50), some({"seen"})),),
        files_out=(p.FileOutRule(some({"a"}), some({"text/plain"}), 9, some({"x:*"}), True, some({"z:*"})),),
        searches=(p.SearchRule(some({"a"}), "laws", some({"read:laws"}), False, 3),),
        queries=(
            p.QueryRule(
                some({"a"}), "claims", "by_no", "select 1", {"no": "integer"}, some({"client"}), False, 3, some({"x:*"})
            ),
        ),
        signals=(p.SignalRule(some({"a"}), "alarm"),),
        stop_requests=(p.StopRequestRule(some({"a"}), some({"b"}), some({p.StopLevel.PAUSE})),),
        stops=(p.StopRule("a", p.StopLevel.PAUSE, "messages", 3, 1000, None),),
    )
    told = rules.described(policy)
    kinds = {
        "messages": "messages",
        "boards": "boards",
        "tools": "tools",
        "things": "things",
        "files_in": "files_in",
        "files_out": "files_out",
        "searches": "searches",
        "queries": "queries",
        "signals": "signals",
        "stop_requests": "stop_requests",
        "stops": "stops",
    }
    for field in dataclasses.fields(policies.Policy):
        assert field.name in kinds or f"Policy.{field.name}" in rules.LEFT_OUT, field.name
    # A part of a rule is said if changing it changes what is said.
    flat = json.dumps(told, sort_keys=True)
    for field, kind in kinds.items():
        (rule,) = getattr(policy, field)
        for part in dataclasses.fields(rule):
            value = getattr(rule, part.name)
            other = {
                bool: lambda v: not v,
                int: lambda v: v + 1,
                str: lambda v: v + "x",
                dict: lambda v: {**v, "more": "text"},
                frozenset: lambda v: frozenset(
                    {*v, "more"} if isinstance(next(iter(v)), str) else set(policies.StopLevel)
                ),
                tuple: lambda v: (*v[:-1], v[-1] + 1),
                policies.StopLevel: lambda v: policies.StopLevel.STOP,
                type(None): lambda v: "now",
            }[type(value)](value)
            changed = dataclasses.replace(policy, **{field: (dataclasses.replace(rule, **{part.name: other}),)})
            said = dict(rules.described(changed), digest=told["digest"])
            assert json.dumps(said, sort_keys=True) != flat, f"{kind}: {part.name} is not said"


def test_what_a_run_of_a_profile_would_be_let_is_what_the_run_made_is(tmp_path: Path, capsys) -> None:
    # Said before a run is made, it is what the run then carries: the same rules, under the same name.
    asked = [
        ("pair", {}),
        ("documents", {}),
        ("documents", {"files": 40}),
        ("documents", {"files": 3, "remember": 6, "ask_out": True}),
        ("pictures", {"files": 2, "ask_out": True}),
        ("sound", {"files": 200}),
    ]
    for at, (profile, how) in enumerate(asked):
        starter.make(tmp_path / str(at), profile, **how)
        assert rules.of_profile(profile, **how) == rules.of_run(tmp_path / str(at) / "run.json"), (profile, how)
    # And for every profile there is, each way it can be asked to be made.
    beside = tmp_path / "bin"
    beside.mkdir()
    for name in ("pscript-journal-text", "pscript-journal-text.exe"):
        (beside / name).write_text("", encoding="utf-8")
        (beside / name).chmod(0o755)
    for told in starter.listed():
        ways = [{}]
        if told["takes_files"]:
            ways.append({"files": 200})
        if told["remembers"]:
            ways.append({"files": 200, "remember": 6})
        if told["asks_out"]:
            ways.append({"files": 200, "ask_out": True})
        for at, how in enumerate(ways):
            where = tmp_path / f"{told['name']}-{at}"
            starter.make(where, told["name"], beside=beside, **how)
            assert rules.of_profile(told["name"], **how) == rules.of_run(where / "run.json"), (told["name"], how)
    assert main(["rules", "--profile", "documents", "--files", "3", "--remember", "--ask-before-out"]) == 0
    out = capsys.readouterr().out
    assert out.isascii() and out.count("\n") == 1
    assert json.loads(out) == rules.of_run(tmp_path / "3" / "run.json")
    # Nothing is made by it, and what cannot be asked of a profile is refused as where a run is made.
    refused = [
        (["rules"], "one of the two"),
        (["rules", str(tmp_path / "0" / "run.json"), "--profile", "pair"], "one of the two"),
        (["rules", str(tmp_path / "0" / "run.json"), "--files", "3"], "go with --profile"),
        (["rules", "--profile", "none"], "no profile named"),
        (["rules", "--profile", "pair", "--files", "3"], "takes no files"),
        (["rules", "--profile", "pair", "--ask-before-out"], "writes no files out"),
        (["rules", "--profile", "documents", "--remember"], "2 or more"),
        (["rules", "--profile", "documents", "--files", "0"], "from 1 to"),
    ]
    for args, why in refused:
        assert main(args) == 2, args
        assert why in capsys.readouterr().err, args
