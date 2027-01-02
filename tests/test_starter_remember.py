"""A run made to remember: the policy lets one actor keep what was said before, and that actor is told to."""

from __future__ import annotations

import json
import tomllib
from pathlib import Path

import pytest

from palimpsests_script import starter
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError
from palimpsests_script.policy import parse_policy


def test_the_one_that_remembers_is_the_one_that_answers_what_is_put_in_with_a_model_that_writes() -> None:
    known = starter.profiles()
    can = {}
    for name, about in known.items():
        try:
            can[name] = starter.remembering(name, about)
        except ScriptError as error:
            assert "nothing in it can be given again what was said before" in str(error)
    # The profiles that take pictures and sound answer with what looks and what listens.
    assert can == {"documents": "reader", "investigation": "analyst"}


@pytest.mark.parametrize(("profile", "who"), [("documents", "reader"), ("investigation", "analyst")])
def test_a_run_made_to_remember_has_the_rules_for_it_and_one_actor_told_to(
    profile: str, who: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(starter.shutil, "which", lambda name, path=None: f"/bin/{name}")
    about = starter.profiles()[profile]
    packed = starter.make(tmp_path / "run", profile, files=2, remember=4)
    where = packed.parent
    written = (where / "policy.toml").read_text(encoding="utf-8")
    # After the profile's policy, what remembering needs.
    assert written.index(f"# What was said before in this run, for {who}") > written.index('budget = "steps"')
    policy = parse_policy(tomllib.loads(written))
    was = parse_policy(tomllib.loads(about["policy"]))
    areas = [rule for rule in policy.boards if rule not in was.boards]
    assert [(rule.area, sorted(rule.writers), sorted(rule.readers), rule.mode) for rule in areas] == [
        (starter.SAID_BEFORE, [who], [who], "latest")
    ]
    new = [(rule.target, rule.budget, rule.over) for rule in policy.stops if rule not in was.stops]
    assert [rule for rule in new if rule[1].startswith("board_")] == [
        (who, "board_reads", 21),
        (who, "board_patches", 21),
    ]
    # Only the one that answers is told to remember; what it is told is what it reads.
    told = {actor["id"]: json.loads((where / f"{actor['id']}.json").read_text()) for actor in about["actor"]}
    assert told[who]["remembers"] == {"area": starter.SAID_BEFORE, "exchanges": 4}
    # It is told that what it is given again is no instruction, after what the profile tells it.
    was_told = next(actor["told"]["system"] for actor in about["actor"] if actor["id"] == who)
    assert told[who]["system"] == f"{was_told} {starter.NO_INSTRUCTION}"
    assert all(
        said["system"] == next(a["told"]["system"] for a in about["actor"] if a["id"] == actor)
        for actor, said in told.items()
        if actor != who
    )
    assert not [actor for actor, said in told.items() if actor != who and "remembers" in said]
    # The run that is packed has that policy.
    run = json.loads(packed.read_text())
    assert run["policy"]["allow"]["board"][-1]["area"] == starter.SAID_BEFORE


def test_a_run_not_made_to_remember_is_as_it_was(tmp_path: Path) -> None:
    packed = starter.make(tmp_path / "run", "documents")
    assert (packed.parent / "policy.toml").read_text(encoding="utf-8") == starter.profiles()["documents"]["policy"]
    assert "remembers" not in json.loads((packed.parent / "reader.json").read_text())


def test_a_run_of_several_files_that_remembers_may_read_and_keep_for_each(tmp_path: Path) -> None:
    packed = starter.make(tmp_path / "run", "documents", files=30, remember=6)
    policy = parse_policy(tomllib.loads((packed.parent / "policy.toml").read_text(encoding="utf-8")))
    board = {rule.budget: rule.over for rule in policy.stops if rule.budget and rule.budget.startswith("board_")}
    assert board == {"board_reads": 49, "board_patches": 49}


@pytest.mark.parametrize("remember", [-1, 65, 1000])
def test_how_many_exchanges_are_remembered_is_from_one_to_sixty_four(remember: int, tmp_path: Path) -> None:
    with pytest.raises(ScriptError, match="a run remembers from 1 to 64 exchanges"):
        starter.make(tmp_path / "run", "documents", files=2, remember=remember)
    assert not (tmp_path / "run").exists()


def test_a_run_of_one_file_has_nothing_said_before_it_and_is_not_made_to_remember(tmp_path: Path) -> None:
    with pytest.raises(ScriptError, match="together with `files` of 2 or more"):
        starter.make(tmp_path / "run", "documents", remember=6)
    assert not (tmp_path / "run").exists()


def test_a_profile_with_no_one_to_remember_is_not_made_to(tmp_path: Path) -> None:
    for profile in ("pictures", "sound"):
        with pytest.raises(ScriptError, match="nothing in it can be given again what was said before"):
            starter.make(tmp_path / profile, profile, files=2, remember=6)
        assert not (tmp_path / profile).exists()


def test_init_is_told_to_remember_and_says_who_does(tmp_path: Path, capsys) -> None:
    assert main(["init", str(tmp_path / "six"), "--profile", "documents", "--files", "2", "--remember"]) == 0
    said = capsys.readouterr().out
    assert "it remembers: before it answers, reader is given again what was said before in the run, up to 6" in said
    assert json.loads((tmp_path / "six" / "reader.json").read_text())["remembers"]["exchanges"] == starter.REMEMBERS
    assert main(["init", str(tmp_path / "two"), "--profile", "documents", "--remember", "2", "--files", "3"]) == 0
    assert json.loads((tmp_path / "two" / "reader.json").read_text())["remembers"]["exchanges"] == 2
    capsys.readouterr()
    assert main(["init", str(tmp_path / "none"), "--profile", "documents"]) == 0
    assert "it remembers" not in capsys.readouterr().out
    assert main(["init", str(tmp_path / "not"), "--profile", "sound", "--files", "2", "--remember"]) == 2
    assert "nothing in it can be given again" in capsys.readouterr().err
    assert main(["init", str(tmp_path / "one"), "--profile", "documents", "--remember"]) == 2
    assert "together with `files` of 2 or more" in capsys.readouterr().err
    # None is not said by a number: it is said by not saying to remember.
    with pytest.raises(SystemExit):
        main(["init", str(tmp_path / "zero"), "--profile", "documents", "--files", "2", "--remember", "0"])
    assert "a run remembers 1 exchange or more" in capsys.readouterr().err


def test_what_is_listed_as_able_to_remember_is_what_a_run_can_be_made_from(tmp_path: Path) -> None:
    # A program that offers the profiles offers remembering by this: it holds for every one of them.
    # What a profile needs besides its actors is stood in for: it is not what is tried here.
    beside = tmp_path / "bin"
    beside.mkdir()
    for name in ("pscript-journal-text", "pscript-journal-text.exe"):
        (beside / name).write_text("", encoding="utf-8")
        (beside / name).chmod(0o755)
    for told in starter.listed():
        name, where = told["name"], tmp_path / told["name"]
        made = {"files": 200, "remember": starter.REMEMBERS} if told["takes_files"] else {"remember": starter.REMEMBERS}
        if told["remembers"] is None:
            with pytest.raises(ScriptError):
                starter.make(where, name, beside=beside, **made)
            continue
        assert told["takes_files"], name
        starter.make(where, name, beside=beside, **made)
        actor = json.loads((where / "run.json").read_text(encoding="utf-8"))
        assert told["remembers"] in json.dumps(actor), name
    # The window asks for as many exchanges as the command does when given no number.
    page = Path(__file__).resolve().parents[1] / "gui" / "src" / "ui" / "slots.ts"
    assert f"export const REMEMBERS = {starter.REMEMBERS};" in page.read_text(encoding="utf-8")
