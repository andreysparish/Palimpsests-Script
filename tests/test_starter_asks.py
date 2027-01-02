"""A run made to ask a person before a file is written out."""

from __future__ import annotations

import json
import tomllib
from pathlib import Path

import pytest

from palimpsests_script import starter
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError


def beside(tmp_path: Path) -> Path:
    """What a profile needs besides its actors, stood in for: it is not what is tried here."""
    place = tmp_path / "bin"
    place.mkdir()
    for name in ("pscript-journal-text", "pscript-journal-text.exe"):
        (place / name).write_text("", encoding="utf-8")
        (place / name).chmod(0o755)
    return place


def test_every_rule_for_files_written_out_holds_and_nothing_else_is_changed(tmp_path: Path) -> None:
    plain, asks = tmp_path / "plain", tmp_path / "asks"
    starter.make(plain, "documents", files=3)
    starter.make(asks, "documents", files=3, ask_out=True)
    before = tomllib.loads((plain / "policy.toml").read_text(encoding="utf-8"))
    after = tomllib.loads((asks / "policy.toml").read_text(encoding="utf-8"))
    rules = after["allow"]["file_out"]
    assert rules and all(rule["hold"] is True for rule in rules)
    for rule in rules:
        del rule["hold"]
    assert after == before
    # The run names where what waits is shown, and gives that place to no actor.
    run = json.loads((asks / "run.json").read_text(encoding="utf-8"))
    assert run["held"] == starter.HELD and "held" not in json.loads((plain / "run.json").read_text(encoding="utf-8"))
    for actor in run["actors"]:
        given = [*actor.get("reads", []), *actor.get("writes", [])]
        assert not any(Path(place).name == starter.HELD for place in given), actor
    assert "held" in tomllib.loads((asks / "run.toml").read_text(encoding="utf-8"))


def test_what_is_listed_as_able_to_ask_is_what_a_run_can_be_made_from(tmp_path: Path) -> None:
    stood = beside(tmp_path)
    for told in starter.listed():
        name, where = told["name"], tmp_path / told["name"]
        if not told["asks_out"]:
            with pytest.raises(ScriptError, match="writes no files out"):
                starter.make(where, name, files=2 if told["takes_files"] else 1, ask_out=True, beside=stood)
            continue
        starter.make(where, name, files=2, ask_out=True, beside=stood)
        policy = tomllib.loads((where / "policy.toml").read_text(encoding="utf-8"))
        assert all(rule.get("hold") is True for rule in policy["allow"]["file_out"]), name


def test_a_run_of_one_file_is_not_made_to_ask(tmp_path: Path, capsys) -> None:
    # It would end before anyone could answer.
    with pytest.raises(ScriptError, match="2 or more"):
        starter.make(tmp_path / "one", "documents", ask_out=True)
    assert not (tmp_path / "one").exists()
    assert main(["init", str(tmp_path / "one"), "--profile", "documents", "--ask-before-out"]) == 2
    assert "2 or more" in capsys.readouterr().err
    assert main(["init", str(tmp_path / "two"), "--profile", "documents", "--files", "2", "--ask-before-out"]) == 0
    out = capsys.readouterr().out
    assert "it asks before it writes out" in out and str(tmp_path / "two" / "held") in out
    # With remembering too: the two are asked for together, and each has its rules.
    starter.make(tmp_path / "both", "documents", files=4, remember=6, ask_out=True)
    policy = tomllib.loads((tmp_path / "both" / "policy.toml").read_text(encoding="utf-8"))
    assert policy["allow"]["file_out"][0]["hold"] is True and policy["allow"]["board"]


def test_a_policy_with_no_rule_for_files_written_out_has_nothing_to_hold() -> None:
    with pytest.raises(ScriptError, match="nothing to hold"):
        starter.asked_out('version = 1\n\n[[allow.message]]\nfrom = "a"\nto = "b"\n')
    held = starter.asked_out("[[allow.file_out]]\nactor = 'a'\n\n  [[allow.file_out]]  \nactor = 'b'\n")
    assert held.count("hold = true") == 2 and tomllib.loads(held)["allow"]["file_out"][1] == {
        "hold": True,
        "actor": "b",
    }
    # A rule written so that it would be left unheld, or held twice, is said, and no policy is given.
    for odd in (
        "[[allow.file_out]] # the first\nactor = 'a'\n\n[[allow.file_out]]\nactor = 'b'\n",
        "[[ allow.file_out ]]\nactor = 'a'\n",
        "[[allow.file_out]]\nactor = 'a'\nhold = true\n",
        "[[allow.file_out]]\nactor = 'a'\nhold = false\n",
        "[allow]\nfile_out = [{ actor = 'a' }]\n",
    ):
        with pytest.raises(ScriptError, match=r"cannot be made to hold|nothing to hold"):
            starter.asked_out(odd)
