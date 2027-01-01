"""Profiles, and the run made ready from one."""

from __future__ import annotations

import importlib.util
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
from palimpsests_script.ear.actor import read_config as read_ear
from palimpsests_script.errors import ScriptError
from palimpsests_script.eye.actor import read_config as read_eye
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


# Every profile there is: those above, whose actors only write to each other, and those that are given a file.
GIVEN = ["documents", "investigation", "pictures", "sound"]
PROFILES = sorted([*SAID, *GIVEN])


def read(profile: str) -> tuple[dict, list[dict], dict[str, dict]]:
    """A profile's policy, its manifests, and what each actor is told, as they are kept."""
    kept = starter.profiles()[profile]
    policy = tomllib.loads(kept["policy"])
    manifests = [tomllib.loads(actor["manifest"]) for actor in kept["actor"]]
    told = {actor["id"]: reader_of(actor)(json.dumps(actor["told"])) for actor in kept["actor"]}
    return policy, manifests, told


def reader_of(actor: dict):
    """What checks an actor's description: the program the actor is."""
    return {starter.EYE: read_eye, starter.EAR: read_ear}.get(actor.get("module"), read_config)


def test_there_are_the_profiles_that_are_said_to_be() -> None:
    known = starter.profiles()
    assert sorted(known) == PROFILES
    # Nothing else is kept with them.
    assert sorted(file.name for file in ROOT.iterdir()) == [f"{name}.toml" for name in PROFILES]
    for name, kept in known.items():
        assert kept["about"] and not kept["about"].endswith("."), name
        # What a run has besides its actors, and what is said once it is made, only where there is such.
        assert {"about", "policy", "actor"} <= set(kept) <= {"about", "policy", "actor", "run", "then"}, name
        assert ("run" in kept) == ("then" in kept) == (name in GIVEN), name
        for actor in kept["actor"]:
            # A manifest is the manifest of the actor it is kept under, and ends as a file does.
            # And, of an actor that is not a model that writes, which program it is.
            assert {"id", "manifest", "told"} <= set(actor) <= {"id", "manifest", "told", "module"}, name
            assert actor.get("module", starter.EYE) in (starter.EYE, starter.EAR), name
            assert tomllib.loads(actor["manifest"])["actor"]["id"] == actor["id"]
            assert actor["manifest"].endswith("\n") and kept["policy"].endswith("\n")


@pytest.mark.parametrize("profile", PROFILES)
def test_a_profile_passes_the_check_and_its_actors_are_told_what_its_policy_allows(profile: str) -> None:
    policy, manifests, told = read(profile)
    parsed = parse_policy(policy)
    actors = [parse_manifest(manifest) for manifest in manifests]
    assert check(parsed, actors) == []
    assert [actor.id for actor in actors] == list(told)
    for name, config in told.items():
        # As it comes, a profile is the toy model, and what an actor sends is what the policy has.
        assert config["backend"]["kind"] == "toy"
        if "fields" in config:
            assert config["fields"] == policy["schema"][config["schema"]]
        else:
            # An actor that looks writes one field of text, and carries others on as they came.
            assert set(policy["schema"][config["schema"]]) == {config["field"], *config["carries"]}
            assert set(policy["schema"][config["schema"]].values()) == {"str"}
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


def test_an_actor_that_writes_can_be_given_a_model_of_its_own(tmp_path: Path, capsys) -> None:
    files = {}
    for name in ("all", "own"):
        files[name] = tmp_path / f"{name}.gguf"
        files[name].write_bytes(b"GGUF")
    # The checker has its own, the author has the one for all; with none for all, the others are the toy.
    packed = starter.make(tmp_path / "both", "pair", files["all"], models_for={"checker": files["own"]})
    told = {
        name: json.loads((packed.parent / f"{name}.json").read_text(encoding="utf-8")) for name in ("author", "checker")
    }
    assert told["author"]["backend"]["model"] == str(files["all"].resolve())
    assert told["checker"]["backend"]["model"] == str(files["own"].resolve())
    run = json.loads(packed.read_text(encoding="utf-8"))
    reads = {actor["manifest"]["actor"]["id"]: actor["reads"] for actor in run["actors"]}
    assert reads["checker"][:2] == ["checker.json", str(files["own"].resolve())]
    assert str(files["own"].resolve()) not in reads["author"]
    packed = starter.make(tmp_path / "one", "pair", models_for={"checker": files["own"]})
    assert json.loads((packed.parent / "author.json").read_text(encoding="utf-8"))["backend"]["kind"] == "toy"
    assert json.loads((packed.parent / "checker.json").read_text(encoding="utf-8"))["backend"]["kind"] == "llamacpp"
    # Only an actor of the profile that writes, and only a file that is there.
    for refused, said in [
        (
            lambda: starter.make(tmp_path / "x", "pair", models_for={"nobody": files["own"]}),
            "no actor 'nobody' that writes",
        ),
        (lambda: starter.make(tmp_path / "x", "sound", models_for={"ear": files["own"]}), "no actor 'ear' that writes"),
        (lambda: starter.make(tmp_path / "x", "pair", models_for={"checker": tmp_path / "none.gguf"}), "no such file"),
    ]:
        with pytest.raises(ScriptError, match=said):
            refused()
    assert not (tmp_path / "x").exists()
    # As it is asked for by a person or a program.
    given = ["--model-for", f"checker={files['own']}", "--model-for", f"author={files['all']}"]
    assert main(["init", "--profile", "pair", *given, "--", str(tmp_path / "asked")]) == 0
    said = capsys.readouterr().out
    assert f"checker has a model of its own: {files['own'].resolve()}" in said
    assert "the toy model for those not named below" in said
    assert json.loads((tmp_path / "asked" / "author.json").read_text(encoding="utf-8"))["backend"]["model"] == str(
        files["all"].resolve()
    )
    for wrong in ("checker", "=file", "checker="):
        assert main(["init", "--profile", "pair", "--model-for", wrong, "--", str(tmp_path / "w")]) != 0
    twice = ["--model-for", f"checker={files['own']}", "--model-for", f"checker={files['all']}"]
    assert main(["init", "--profile", "pair", *twice, "--", str(tmp_path / "w")]) != 0
    assert "once for an actor" in capsys.readouterr().err


def test_a_run_can_be_made_to_take_several_files(tmp_path: Path, capsys) -> None:
    packed = starter.make(tmp_path / "many", "documents", files=5)
    told = {
        name: json.loads((packed.parent / f"{name}.json").read_text(encoding="utf-8")) for name in ("reader", "checker")
    }
    # Each does for every file what it did for the one, and waits as long as a run may be left open.
    assert (told["reader"]["turns"], told["checker"]["turns"]) == (5, 5)
    assert (told["reader"]["wait_s"], told["checker"]["wait_s"]) == (86_400, 86_400)
    # The reader answers documents: what the checker says back is heard, and is not a turn.
    # It stays for what is said back of each, however they come.
    assert told["reader"]["answers"] == ["document/1"] and told["reader"]["then_hears"] == 5
    assert "then_hears" not in told["checker"]
    one = starter.make(tmp_path / "one", "documents")
    reader = json.loads((one.parent / "reader.json").read_text(encoding="utf-8"))
    assert (reader["turns"], reader["wait_s"], reader["answers"]) == (1, 3600, ["document/1"])
    # In every profile that takes files, whoever is answered back answers only what comes from outside.
    for profile, actor, schema in [("pictures", "eye", "picture/1"), ("sound", "ear", "sound/1")]:
        made = starter.make(tmp_path / profile, profile, files=2)
        assert json.loads((made.parent / f"{actor}.json").read_text(encoding="utf-8"))["answers"] == [schema], profile
    # The same is written in a profile that needs a program that may not be here to be made.
    analyst = next(actor for actor in starter.profiles()["investigation"]["actor"] if actor["id"] == "analyst")
    assert analyst["told"]["answers"] == ["journal/1"]
    for files, said in [(0, "from 1 to 1000"), (1001, "from 1 to 1000"), (-1, "from 1 to 1000")]:
        with pytest.raises(ScriptError, match=said):
            starter.make(tmp_path / "x", "documents", files=files)
    with pytest.raises(ScriptError, match="takes no files"):
        starter.make(tmp_path / "x", "pair", files=2)
    assert not (tmp_path / "x").exists()
    assert starter.make(tmp_path / "top", "documents", files=1000).is_file()
    assert main(["init", "--profile", "sound", "--files", "3", "--", str(tmp_path / "asked")]) == 0
    assert "it takes up to 3 files" in capsys.readouterr().out
    assert main(["init", "--profile", "sound", "--", str(tmp_path / "plain")]) == 0
    assert "it takes up to" not in capsys.readouterr().out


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
    names = PROFILES
    shown: list[str] = []
    answers = iter([str(names.index("pair") + 1), "  ~/models/m.gguf "])
    profile, model = starter.choose(lambda _: next(answers), shown.append)
    assert profile == "pair" and model == Path("~/models/m.gguf").expanduser()
    assert shown[0] == "Profiles:" and [line.split(". ")[1].split(":")[0] for line in shown[1:]] == names
    # By name as well, and no model is the toy model.
    answers = iter(["pair", ""])
    assert starter.choose(lambda _: next(answers), shown.append) == ("pair", None)
    # With a model given already, only the profile is asked for.
    answers = iter(["pair"])
    assert starter.choose(lambda _: next(answers), shown.append, model_given=True) == ("pair", None)
    for bad in ("0", str(len(names) + 1), "", "council", "²"):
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


def test_a_profile_that_needs_things_and_a_converter_is_made_with_them(tmp_path, monkeypatch, capsys) -> None:
    # The program its converter is, looked for where programs are found: here it is found.
    program = tmp_path / "bin" / "pscript-journal-text"
    program.parent.mkdir()
    program.write_text("", encoding="utf-8")
    found = {"pscript-journal-text": str(program)}
    monkeypatch.setattr(starter.shutil, "which", lambda name, path=None: None if path else found.get(name))
    packed = starter.make(tmp_path / "site", "investigation")
    where = packed.parent
    run = json.loads(packed.read_text(encoding="utf-8"))
    assert run["things"] == "things"
    assert run["converters"] == {
        "journal": {"program": str(program.resolve()), "args": ["--at-most", "24000"], "wait_ms": 60000}
    }
    # Where a journal is put is there before the run begins.
    assert (where / "things" / "in").is_dir()
    # The analyst is told which field of what it is handed names a thing, and each what of its own leaves the run.
    # (Where its things are, the kernel tells each actor's process.)
    analyst = read_config((where / "analyst.json").read_text(encoding="utf-8"))
    reviewer = read_config((where / "reviewer.json").read_text(encoding="utf-8"))
    assert analyst["things"] == ["file"] and analyst["writes_out"]["name"] == "finding-{n}.md"
    assert reviewer["things"] == [] and reviewer["writes_out"]["name"] == "verdict-{n}.md"
    # The analyst answers the journal once and hears what is said of that: it is not asked to write of a
    # journal it no longer holds. The reviewer waits longer than the analyst does for a journal.
    assert (analyst["turns"], analyst["then_hears"], reviewer["turns"]) == (1, 1, 1)
    assert reviewer["wait_s"] > analyst["wait_s"]
    # The converter is the policy's and makes no more than its rule allows; the analyst reads the beginning of
    # that, a letter being a byte or more.
    policy = parse_policy(tomllib.loads((where / "policy.toml").read_text(encoding="utf-8")))
    assert [rule.made for rule in policy.files_in] == [("journal", "text/markdown", 24000)]
    assert run["converters"]["journal"]["args"] == ["--at-most", str(policy.files_in[0].made[2])]
    assert analyst["read_at_most"] <= policy.files_in[0].made[2]
    # The run's file says the same, and packs again by hand.
    text = (where / "run.toml").read_text(encoding="utf-8")
    assert 'things = "things"' in text and "[converters.journal]" in text
    reads = [x for r in starter._everyone_reads() for x in ("--reads", r)]
    assert main(["pack", str(where / "run.toml"), *reads]) == 0
    capsys.readouterr()
    # And `init` says what to do with it.
    assert main(["init", str(tmp_path / "said"), "--profile", "investigation"]) == 0
    assert "put one journal (a .pala file) into things/in" in capsys.readouterr().out

    # Beside the program that is to begin the run, the converter is looked for first.
    other = tmp_path / "built" / "pscript-journal-text"
    other.parent.mkdir()
    other.write_text("", encoding="utf-8")
    monkeypatch.setattr(starter.shutil, "which", lambda name, path=None: str(other) if path else found.get(name))
    packed = starter.make(tmp_path / "beside", "investigation", beside=other.parent)
    assert json.loads(packed.read_text(encoding="utf-8"))["converters"]["journal"]["program"] == str(other.resolve())
    run_program = other.parent / "pscript-run"
    assert main(["init", str(tmp_path / "begun"), "--profile", "investigation", "--program", str(run_program)]) == 0
    capsys.readouterr()
    begun = json.loads((tmp_path / "begun" / "run.json").read_text(encoding="utf-8"))
    assert begun["converters"]["journal"]["program"] == str(other.resolve())
    monkeypatch.setattr(starter.shutil, "which", lambda name, path=None: None if path else found.get(name))
    # Where the program is not found the run is not made, and that is said; nothing is left.
    found.clear()
    with pytest.raises(ScriptError, match="needs the program 'pscript-journal-text'"):
        starter.make(tmp_path / "none", "investigation")
    assert not (tmp_path / "none").exists()
    assert sorted(p.name for p in tmp_path.iterdir()) == ["begun", "beside", "bin", "built", "said", "site"]
    # A profile whose run has what a run does not have is not made either.
    odd = starter.profiles()["investigation"]
    for spoilt in ({"things": "things", "more": 1}, {"things": 7}, {"converters": {"journal": {"reads": ["/"]}}}):
        monkeypatch.setattr(starter, "profiles", lambda spoilt=spoilt: {"investigation": {**odd, "run": spoilt}})
        with pytest.raises(ScriptError, match="and no more"):
            starter.make(tmp_path / "odd", "investigation")
    monkeypatch.undo()
    # A profile that needs none is made as before.
    assert "things" not in json.loads(starter.make(tmp_path / "pair", "pair").read_text(encoding="utf-8"))


def test_a_profile_whose_converters_are_this_packages_own_runs_them_with_this_python(tmp_path, capsys) -> None:
    packed = starter.make(tmp_path / "desk", "documents")
    where = packed.parent
    run = json.loads(packed.read_text(encoding="utf-8"))
    # Each is run by the Python the run was made with, and may read where that is installed: no more.
    reads = starter._everyone_reads()
    assert set(run["converters"]) == {"docx", "pdf", "plain", "xlsx"}
    for name, converter in run["converters"].items():
        assert converter["program"] == sys.executable
        assert converter["args"] == ["-m", f"palimpsests_script.convert.{name}", "--at-most", "8000"]
        assert converter["reads"] == reads and 100 <= converter["wait_ms"] <= 600_000
        # And is there to be run.
        assert importlib.util.find_spec(f"palimpsests_script.convert.{name}") is not None
    # The policy has a rule for each, and takes no file as it is; what is made is no more than the rule allows.
    policy = parse_policy(tomllib.loads((where / "policy.toml").read_text(encoding="utf-8")))
    assert sorted(rule.made[0] for rule in policy.files_in) == ["docx", "pdf", "plain", "xlsx"]
    assert all(rule.made[1:] == ("text/markdown", 8000) for rule in policy.files_in)
    reader = read_config((where / "reader.json").read_text(encoding="utf-8"))
    checker = read_config((where / "checker.json").read_text(encoding="utf-8"))
    assert reader["things"] == ["file"] and reader["writes_out"]["name"] == "summary-{n}.md"
    assert (reader["turns"], reader["then_hears"], checker["turns"]) == (1, 1, 1)
    assert checker["writes_out"]["name"] == "check-{n}.md" and checker["wait_s"] > reader["wait_s"]
    # The reader reads all a converter writes: to its end, where what was left out is said.
    assert reader["read_at_most"] == 8000
    # What is written can be read back and packed again as it is.
    assert main(["pack", str(where / "run.toml"), "-o", str(where / "again.json")]) == 0
    capsys.readouterr()
    assert json.loads((where / "again.json").read_text(encoding="utf-8"))["converters"] == run["converters"]
    assert main(["init", str(tmp_path / "said"), "--profile", "documents"]) == 0
    assert "put one document (.docx, .pdf, .xlsx, .txt or .md) into things/in" in capsys.readouterr().out
    # A converter is a program or a module, and not both.
    odd = starter.profiles()["documents"]
    spoilt = {"things": "things", "converters": {"docx": {"module": "m", "program": "p"}}}
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(starter, "profiles", lambda: {"documents": {**odd, "run": spoilt}})
        with pytest.raises(ScriptError, match="`program` or `module`"):
            starter.make(tmp_path / "odd", "documents")


def test_a_profile_with_an_actor_that_looks_is_made_with_the_program_that_looks(tmp_path, capsys) -> None:
    packed = starter.make(tmp_path / "desk", "pictures")
    where = packed.parent
    run = json.loads(packed.read_text(encoding="utf-8"))
    eye, writer = run["actors"]
    assert eye["args"] == ["-m", "palimpsests_script.eye", "eye.json"]
    assert writer["args"] == ["-m", "palimpsests_script.language", "writer.json"]
    assert eye["manifest"]["actor"]["class"] == "perception"
    # A picture comes in only as the pixels the converter made of it, and all of those are read.
    assert run["converters"]["image"]["args"][:2] == ["-m", "palimpsests_script.convert.image"]
    policy = parse_policy(tomllib.loads((where / "policy.toml").read_text(encoding="utf-8")))
    (rule,) = policy.files_in
    assert rule.made == ("image", "image/x-portable-pixmap", 3_200_000)
    assert run["converters"]["image"]["args"][2:] == ["--at-most", "3200000", "--side", "1024"]
    told = read_eye((where / "eye.json").read_text(encoding="utf-8"))
    assert told["backend"] == {"kind": "toy"} and told["max_image_bytes"] == 3_200_000
    assert (told["turns"], told["then_hears"], told["report"]) == (1, 1, "out/eye.json")
    # The largest picture the converter writes at that side is one the rule and the actor take.
    assert len(b"P6\n1024 1024\n255\n") + 1024 * 1024 * 3 <= 3_200_000
    # A model that writes is not what looks: the eye is left as it was.
    model, sees, mmproj = (tmp_path / name for name in ("m.gguf", "v.gguf", "p.gguf"))
    for file in (model, sees, mmproj):
        file.write_bytes(b"GGUF")
    packed = starter.make(tmp_path / "one", "pictures", model)
    assert json.loads((packed.parent / "eye.json").read_text(encoding="utf-8"))["backend"] == {"kind": "toy"}
    assert json.loads((packed.parent / "writer.json").read_text(encoding="utf-8"))["backend"]["kind"] == "llamacpp"
    run = json.loads(packed.read_text(encoding="utf-8"))
    assert str(model) not in run["actors"][0]["reads"] and str(model) in run["actors"][1]["reads"]
    # A model that takes pictures is the eye's, both its files, and nobody else's.
    packed = starter.make(tmp_path / "two", "pictures", n_ctx=8192, eye=(sees, mmproj))
    told = json.loads((packed.parent / "eye.json").read_text(encoding="utf-8"))
    assert told["backend"] == {"kind": "llamacpp", "model": str(sees), "mmproj": str(mmproj), "n_ctx": 8192}
    read_eye(json.dumps(told))
    run = json.loads(packed.read_text(encoding="utf-8"))
    assert run["actors"][0]["reads"][:3] == ["eye.json", str(sees), str(mmproj)]
    assert str(sees) not in run["actors"][1]["reads"]
    assert json.loads((packed.parent / "writer.json").read_text(encoding="utf-8"))["backend"]["kind"] == "toy"
    # It is two files that are there, and for a profile in which something looks.
    with pytest.raises(ScriptError, match="no such file"):
        starter.make(tmp_path / "three", "pictures", eye=(sees, tmp_path / "none.gguf"))
    with pytest.raises(ScriptError, match="no actor that looks"):
        starter.make(tmp_path / "four", "pair", eye=(sees, mmproj))
    assert not (tmp_path / "three").exists() and not (tmp_path / "four").exists()
    # By the command, the two are named together.
    capsys.readouterr()
    given = ["--vision-model", str(sees), "--mmproj", str(mmproj)]
    assert main(["init", str(tmp_path / "five"), "--profile", "pictures", *given]) == 0
    said = capsys.readouterr().out
    assert f"what looks is {sees}, with {mmproj}" in said and "into things/in" in said
    assert main(["init", str(tmp_path / "six"), "--profile", "pictures", "--mmproj", str(mmproj)]) == 2
    assert "name both" in capsys.readouterr().err and not (tmp_path / "six").exists()
    # An actor of a profile is a model that writes or the program that looks, and nothing else.
    odd = starter.profiles()["pictures"]
    spoilt = [{**odd["actor"][0], "module": "os"}, odd["actor"][1]]
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(starter, "profiles", lambda: {"pictures": {**odd, "actor": spoilt}})
        with pytest.raises(ScriptError, match="a model that writes, or"):
            starter.make(tmp_path / "odd", "pictures")


def test_a_profile_with_an_actor_that_listens_is_made_with_the_program_that_listens(tmp_path, capsys) -> None:
    packed = starter.make(tmp_path / "desk", "sound")
    where = packed.parent
    run = json.loads(packed.read_text(encoding="utf-8"))
    ear, writer = run["actors"]
    assert ear["args"] == ["-m", "palimpsests_script.ear", "ear.json"]
    assert writer["args"] == ["-m", "palimpsests_script.language", "writer.json"]
    assert ear["manifest"]["actor"]["class"] == "perception"
    # A recording comes in only as the samples the converter made of it, and all of those are read.
    most = 44 + 600 * 16000 * 2
    assert run["converters"]["sound"]["args"][:2] == ["-m", "palimpsests_script.convert.sound"]
    assert run["converters"]["sound"]["args"][2:] == ["--at-most", str(most), "--seconds", "600"]
    policy = parse_policy(tomllib.loads((where / "policy.toml").read_text(encoding="utf-8")))
    (rule,) = policy.files_in
    assert rule.made == ("sound", "audio/vnd.wave", most)
    told = read_ear((where / "ear.json").read_text(encoding="utf-8"))
    assert told["backend"] == {"kind": "toy", "window_s": 30} and told["max_sound_bytes"] == most
    # As many stretches as the longest recording has, and room for what is said in them.
    assert told["max_windows"] * told["backend"]["window_s"] == 600 and told["max_text"] == 16000
    assert (told["turns"], told["then_hears"], told["report"]) == (1, 1, "out/ear.json")
    # A model that writes, and one that takes pictures, are not what listens.
    model, hears, mmproj = (tmp_path / name for name in ("m.gguf", "ggml-base.bin", "p.gguf"))
    for file in (model, hears, mmproj):
        file.write_bytes(b"x")
    packed = starter.make(tmp_path / "one", "sound", model)
    assert json.loads((packed.parent / "ear.json").read_text(encoding="utf-8"))["backend"] == {"kind": "toy"}
    with pytest.raises(ScriptError, match="no actor that looks"):
        starter.make(tmp_path / "two", "sound", eye=(model, mmproj))
    # A model that writes down speech is the ear's, and nobody else's.
    packed = starter.make(tmp_path / "three", "sound", ear=hears)
    told = json.loads((packed.parent / "ear.json").read_text(encoding="utf-8"))
    assert told["backend"] == {"kind": "whispercpp", "model": str(hears)}
    read_ear(json.dumps(told))
    run = json.loads(packed.read_text(encoding="utf-8"))
    assert run["actors"][0]["reads"][:2] == ["ear.json", str(hears)] and str(hears) not in run["actors"][1]["reads"]
    with pytest.raises(ScriptError, match="no such file"):
        starter.make(tmp_path / "four", "sound", ear=tmp_path / "none.bin")
    with pytest.raises(ScriptError, match="no actor that listens"):
        starter.make(tmp_path / "five", "pictures", ear=hears)
    assert not (tmp_path / "four").exists() and not (tmp_path / "five").exists()
    capsys.readouterr()
    assert main(["init", str(tmp_path / "six"), "--profile", "sound", "--speech-model", str(hears)]) == 0
    said = capsys.readouterr().out
    assert f"what listens is {hears}" in said and "into things/in" in said


def test_the_profiles_are_told_to_a_program_that_offers_them(capsys) -> None:
    assert main(["profiles"]) == 0
    printed = capsys.readouterr().out
    assert printed.count("\n") == 1
    told = {profile["name"]: profile for profile in json.loads(printed)["profiles"]}
    assert sorted(told) == sorted(starter.profiles())
    for name, profile in told.items():
        assert set(profile) == {
            "name",
            "about",
            "then",
            "actors",
            "takes_files",
            "models",
            "kinds",
            "takes_text",
            "remembers",
            "asks_out",
        }, name
        assert sorted(profile["kinds"]) == sorted(profile["actors"]), name
        assert profile["about"] == starter.profiles()[name]["about"] and profile["actors"], name
        assert set(profile["models"]) == {"language", "vision", "speech"}, name
    # Which models a profile's actors can be given, and whether files are put in.
    assert told["pair"]["models"] == {"language": True, "vision": False, "speech": False}
    assert told["pictures"]["models"] == {"language": True, "vision": True, "speech": False}
    assert told["sound"]["models"] == {"language": True, "vision": False, "speech": True}
    assert told["sound"]["actors"] == ["ear", "writer"] and "things/in" in told["sound"]["then"]
    assert told["sound"]["kinds"] == {"ear": "speech", "writer": "language"}
    # A text file is among what the documents profile takes, and not among what the others do.
    assert [name for name, profile in told.items() if profile["takes_text"]] == ["documents"]
    # Which can be made to ask a person before a file is written out: those that take files.
    assert {name for name, profile in told.items() if profile["asks_out"]} == {
        name for name, profile in told.items() if profile["takes_files"]
    }
    # Who can be given again what was said before, in a run made to remember: where one answers in writing.
    assert {name: profile["remembers"] for name, profile in told.items() if profile["remembers"]} == {
        "documents": "reader",
        "investigation": "analyst",
    }
    assert told["pictures"]["kinds"] == {"eye": "vision", "writer": "language"}
    assert told["documents"]["takes_files"] and not told["pair"]["takes_files"] and told["pair"]["then"] == ""
