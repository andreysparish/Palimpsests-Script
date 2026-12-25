"""Profiles, and the run made ready from one."""

from __future__ import annotations

import json
import os
import sys
import threading
import tomllib
from pathlib import Path

import pytest

from conftest import build
from palimpsests_script import starter
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError
from palimpsests_script.language.actor import LanguageActor, read_config
from palimpsests_script.language.toy import ToyBackend
from palimpsests_script.model import parse_manifest
from palimpsests_script.policy import check, parse_policy
from test_language import Inside, events

ROOT = Path(starter.__file__).parent / "profiles"

# Who writes to whom, in the order it happens, when every actor does what it is told.
SAID = {
    "pair": [("author", "checker"), ("checker", "author"), ("author", "checker"), ("checker", "author")],
    "pipeline": [("author", "editor"), ("editor", "checker"), ("checker", "author")] * 2,
    "hierarchy": [("lead", "worker-a"), ("worker-a", "lead"), ("lead", "worker-b"), ("worker-b", "lead")],
}


def read(profile: str) -> tuple[dict, list[dict], dict[str, dict]]:
    """A profile's policy, its manifests, and what each actor is told, as they are kept."""
    kept = starter.profiles()[profile]
    policy = tomllib.loads(kept["policy"])
    manifests = [tomllib.loads(actor["manifest"]) for actor in kept["actor"]]
    told = {actor["id"]: read_config(json.dumps(actor["told"])) for actor in kept["actor"]}
    return policy, manifests, told


def test_there_are_the_profiles_that_are_said_to_be() -> None:
    known = starter.profiles()
    assert sorted(known) == sorted(SAID)
    # Nothing else is kept with them.
    assert sorted(file.name for file in ROOT.iterdir()) == [f"{name}.toml" for name in sorted(SAID)]
    for name, kept in known.items():
        assert kept["about"] and not kept["about"].endswith("."), name
        assert set(kept) == {"about", "policy", "actor"}, name
        for actor in kept["actor"]:
            # A manifest is the manifest of the actor it is kept under, and ends as a file does.
            assert set(actor) == {"id", "manifest", "told"}, name
            assert tomllib.loads(actor["manifest"])["actor"]["id"] == actor["id"]
            assert actor["manifest"].endswith("\n") and kept["policy"].endswith("\n")


@pytest.mark.parametrize("profile", sorted(SAID))
def test_a_profile_passes_the_check_and_its_actors_are_told_what_its_policy_allows(profile: str) -> None:
    policy, manifests, told = read(profile)
    parsed = parse_policy(policy)
    actors = [parse_manifest(manifest) for manifest in manifests]
    assert check(parsed, actors) == []
    assert [actor.id for actor in actors] == list(told)
    for name, config in told.items():
        # As it comes, a profile is the toy model, and what an actor sends is what the policy has.
        assert config["backend"]["kind"] == "toy"
        assert config["fields"] == policy["schema"][config["schema"]]
        for to in config["to"] if isinstance(config["to"], list) else [config["to"]]:
            assert any(
                name in rule.senders and to in rule.receivers and rule.schema == config["schema"]
                for rule in parsed.messages
            ), (name, to)
    # Every loop of messages is bounded for everyone, and every model's steps are.
    stops = {(rule.target, rule.budget) for rule in parsed.stops}
    assert ("@all", "messages") in stops and {(name, "steps") for name in told} <= stops


@pytest.mark.parametrize("profile", sorted(SAID))
def test_a_profile_runs_to_its_end_in_the_kernel_with_nothing_refused(profile: str) -> None:
    policy, manifests, told = read(profile)
    kernel, _ = build(policy, manifests)
    kernel.start()
    # One call into the kernel at a time, as the broker has it.
    one = threading.Lock()

    class Door(Inside):
        def call(self, op: str, **fields):
            with one:
                return super().call(op, **fields)

    failed: list[BaseException] = []

    def carry(name: str, config: dict) -> None:
        try:
            LanguageActor(Door(kernel, name), ToyBackend(config["backend"]["seed"]), config).run()
        except BaseException as error:
            failed.append(error)

    threads = [threading.Thread(target=carry, args=item) for item in told.items()]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(60)
    assert not failed and not any(thread.is_alive() for thread in threads), failed
    assert [(m["from"], m["to"]) for m in events(kernel, "message")] == SAID[profile]
    assert len(events(kernel, "delivered")) == len(SAID[profile])
    assert not events(kernel, "denied") and not events(kernel, "stop_effect")


def test_a_run_is_made_ready_from_a_profile(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    where = tmp_path / "site"
    packed = starter.make(where, "hierarchy")
    assert packed == where.resolve() / "run.json"
    run = json.loads(packed.read_text(encoding="utf-8"))
    assert [actor["manifest"]["actor"]["id"] for actor in run["actors"]] == ["lead", "worker-a", "worker-b"]
    assert "confine" not in run
    here = str(Path(sys.prefix).resolve())
    for actor in run["actors"]:
        name = actor["manifest"]["actor"]["id"]
        assert actor["program"] == sys.executable
        assert actor["args"] == ["-m", "palimpsests_script.language", f"{name}.json"]
        # Its own description, and where Python is; what it writes is its report.
        assert actor["reads"][0] == f"{name}.json" and here in actor["reads"] and actor["writes"] == ["out"]
        told = read_config((where / f"{name}.json").read_text(encoding="utf-8"))
        assert told["backend"]["kind"] == "toy" and told["report"] == f"out/{name}.json"
    assert (where / "out").is_dir()
    # The policy and the manifests are the profile's, to the letter.
    kept = starter.profiles()["hierarchy"]
    assert (where / "policy.toml").read_bytes() == kept["policy"].encode()
    assert (where / "lead.toml").read_bytes() == kept["actor"][0]["manifest"].encode()
    # The run's file is one that packs to the same again.
    assert main(["pack", str(where / "run.toml"), *(x for r in starter._everyone_reads() for x in ("--reads", r))]) == 0
    assert json.loads(capsys.readouterr().out) == run


def test_with_a_model_every_actor_is_that_model_and_may_read_it(tmp_path: Path) -> None:
    # A name that has to be written with care into a run's files, and that every system takes.
    model = tmp_path / "models" / "a model's ю.gguf"
    model.parent.mkdir()
    model.write_bytes(b"GGUF")
    packed = starter.make(tmp_path / "site", "pair", model, n_ctx=2048)
    run = json.loads(packed.read_text(encoding="utf-8"))
    for actor in run["actors"]:
        name = actor["manifest"]["actor"]["id"]
        assert actor["reads"][:2] == [f"{name}.json", str(model.resolve())]
        told = json.loads((packed.parent / f"{name}.json").read_text(encoding="utf-8"))
        assert told["backend"] == {"kind": "llamacpp", "model": str(model.resolve()), "n_ctx": 2048}


def test_what_cannot_be_made_is_refused_and_nothing_is_left(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    model = tmp_path / "in" / "model.gguf"
    model.parent.mkdir()
    model.write_bytes(b"GGUF")
    full = tmp_path / "full"
    full.mkdir()
    (full / "something").write_text("", encoding="utf-8")
    file = tmp_path / "file"
    file.write_text("", encoding="utf-8")
    for refused, said in [
        (lambda: starter.make(tmp_path / "a", "council"), "no profile named 'council'"),
        (lambda: starter.make(full, "pair"), "not an empty directory"),
        (lambda: starter.make(file, "pair"), "not an empty directory"),
        (lambda: starter.make(tmp_path / "a", "pair", tmp_path / "none.gguf"), "no such file"),
        (lambda: starter.make(tmp_path / "a", "pair", tmp_path), "no such file"),
        (lambda: starter.make(tmp_path / "in", "pair", model), "not an empty directory"),
        (lambda: starter.make(tmp_path / "a", "pair", n_ctx=0), "from 1 to"),
    ]:
        with pytest.raises(ScriptError, match=said):
            refused()
    assert not (tmp_path / "a").exists() and sorted(p.name for p in full.iterdir()) == ["something"]
    assert sorted(p.name for p in model.parent.iterdir()) == ["model.gguf"]
    # What fails half-way leaves nothing either: not the run, and not what it was being made in.
    before = sorted(p.name for p in tmp_path.iterdir())
    if sys.platform == "linux":
        odd = Path(os.fsdecode(bytes(tmp_path) + b"/m\xff.gguf"))
        odd.write_bytes(b"GGUF")
        with pytest.raises(ScriptError, match="not text"):
            starter.make(tmp_path / "a", "pair", odd)
        odd.unlink()
    monkeypatch.setattr("palimpsests_script.cli._pack", lambda _: 1)
    with pytest.raises(ScriptError, match="did not pass its check"):
        starter.make(tmp_path / "a", "pair")
    (tmp_path / "empty").mkdir()
    with pytest.raises(ScriptError, match="did not pass its check"):
        starter.make(tmp_path / "empty", "pair")
    assert sorted(p.name for p in tmp_path.iterdir()) == sorted([*before, "empty"])
    assert not any((tmp_path / "empty").iterdir())
    monkeypatch.undo()
    # An empty directory that is there is taken, and so is one left from a try that was cut short.
    (tmp_path / f".pscript-making-{os.getpid()}").mkdir()
    (tmp_path / f".pscript-making-{os.getpid()}" / "left").write_text("", encoding="utf-8")
    if os.name == "posix":
        (tmp_path / "empty").chmod(0o700)
    assert starter.make(tmp_path / "empty", "pair").is_file()
    assert sorted(p.name for p in tmp_path.iterdir()) == sorted([*before, "empty"])
    assert not (tmp_path / "empty" / "left").exists()
    # It is filled as it is, not put aside for another: it is whose it was.
    if os.name == "posix":
        assert (tmp_path / "empty").stat().st_mode & 0o777 == 0o700
    # Where a run cannot be made, that is said in words: under a file, and under a name too long to be one.
    for where in (file / "under", tmp_path / ("n" * 300)):
        with pytest.raises(ScriptError, match="cannot be made there"):
            starter.make(where, "pair")
    # A name as long as a name may be is taken: what it is made in has a name of its own length.
    if os.name == "posix":
        assert starter.make(tmp_path / ("n" * 250), "pair").is_file()


def test_whoever_is_there_is_asked_which_profile_and_which_model() -> None:
    names = sorted(SAID)
    shown: list[str] = []
    answers = iter(["2", "  ~/models/m.gguf "])
    profile, model = starter.choose(lambda _: next(answers), shown.append)
    assert profile == names[1] and model == Path("~/models/m.gguf").expanduser()
    assert shown[0] == "Profiles:" and [line.split(". ")[1].split(":")[0] for line in shown[1:]] == names
    # By name as well, and no model is the toy model.
    answers = iter(["pair", ""])
    assert starter.choose(lambda _: next(answers), shown.append) == ("pair", None)
    # With a model given already, only the profile is asked for.
    answers = iter(["pair"])
    assert starter.choose(lambda _: next(answers), shown.append, model_given=True) == ("pair", None)
    for bad in ("0", "4", "", "council", "²"):
        with pytest.raises(ScriptError, match="not one of them"):
            starter.choose(lambda _, bad=bad: bad, shown.append)


def test_the_command_makes_the_run_and_says_how_to_begin_it(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    where = tmp_path / "site"
    assert main(["init", str(where), "--profile", "pair", "--program", "/opt/pscript-run"]) == 0
    said = capsys.readouterr().out
    assert f"made {where.resolve()}: the pair profile, the toy model" in said
    assert f"begin it with: /opt/pscript-run {where.resolve() / 'run.json'}" in said
    # Nobody to ask, and no profile named: refused, with the names.
    monkeypatch.setattr("sys.stdin.isatty", lambda: False)
    assert main(["init", str(tmp_path / "b")]) == 2
    assert "--profile" in capsys.readouterr().err and not (tmp_path / "b").exists()
    # Somebody to ask: asked, and what they say is what is made.
    monkeypatch.setattr("sys.stdin.isatty", lambda: True)
    answers = iter(["hierarchy", ""])
    monkeypatch.setattr("builtins.input", lambda _: next(answers))
    assert main(["init", str(tmp_path / "c")]) == 0
    assert "the hierarchy profile" in capsys.readouterr().out and (tmp_path / "c" / "lead.json").is_file()
    # A model named on the command line is the one used, whatever else is asked.
    model = tmp_path / "m.gguf"
    model.write_bytes(b"GGUF")
    answers = iter(["pair"])
    assert main(["init", str(tmp_path / "with"), "--model", str(model)]) == 0
    assert f"the pair profile, {model}" in capsys.readouterr().out
    told = json.loads((tmp_path / "with" / "author.json").read_text(encoding="utf-8"))
    assert told["backend"]["model"] == str(model.resolve())

    def nobody(_: str) -> str:
        raise EOFError

    monkeypatch.setattr("builtins.input", nobody)
    assert main(["init", str(tmp_path / "d")]) == 2
    assert "nothing was chosen" in capsys.readouterr().err
    # Begun at once only with a program to begin it, which is looked for before anything is made.
    monkeypatch.setattr("shutil.which", lambda _: None)
    assert main(["init", str(tmp_path / "e"), "--profile", "pair", "--start"]) == 2
    assert "pscript-run is not among the programs" in capsys.readouterr().err and not (tmp_path / "e").exists()


@pytest.mark.skipif(sys.platform == "win32", reason="the stand-in for pscript-run is a shell script")
def test_begun_at_once_the_command_ends_with_what_the_run_ended_with(tmp_path: Path) -> None:
    program = tmp_path / "pscript-run"
    program.write_text(f'#!/bin/sh\necho "$1" > "{tmp_path}/given"\nexit 7\n', encoding="utf-8")
    program.chmod(0o700)
    where = tmp_path / "site"
    assert main(["init", str(where), "--profile", "pair", "--start", "--program", str(program)]) == 7
    assert (tmp_path / "given").read_text(encoding="utf-8").strip() == str(where.resolve() / "run.json")
