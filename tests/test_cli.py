"""The command line: packing a run written as TOML for the Rust kernel."""

from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest

from palimpsests_script.cli import main

HELLO = Path(__file__).resolve().parent.parent / "examples" / "hello"


@pytest.fixture
def run_dir(tmp_path: Path) -> Path:
    for name in ("run.toml", "policy.toml", "planner.toml", "worker.toml"):
        shutil.copy(HELLO / name, tmp_path / name)
    return tmp_path


def test_a_run_is_packed_into_one_table(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["pack", str(run_dir / "run.toml")]) == 0
    packed = json.loads(capsys.readouterr().out)
    assert sorted(packed) == ["actors", "journal", "policy", "watchdog"]
    assert packed["journal"] == "journal.pala"
    assert packed["watchdog"] == {"dir": "watch", "silence_ms": 2000}
    assert [actor["manifest"]["actor"]["id"] for actor in packed["actors"]] == ["planner", "worker"]
    assert packed["actors"][0]["program"] == "python3"
    assert packed["actors"][0]["args"] == ["actor.py", "planner"]
    assert packed["policy"]["allow"]["message"][0] == {"from": "planner", "to": "worker", "schema": "task/1"}

    # To a file, it writes the same and prints nothing.
    out = run_dir / "run.json"
    assert main(["pack", str(run_dir / "run.toml"), "-o", str(out)]) == 0
    assert capsys.readouterr().out == ""
    assert json.loads(out.read_text(encoding="utf-8")) == packed


def test_a_head_file_kept_elsewhere_is_passed_on(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    run = run_dir / "run.toml"
    text = run.read_text(encoding="utf-8")
    run.write_text(
        text.replace('journal = "journal.pala"', 'journal = "journal.pala"\njournal_head = "kept/head"'),
        encoding="utf-8",
    )
    assert main(["pack", str(run)]) == 0
    assert json.loads(capsys.readouterr().out)["journal_head"] == "kept/head"


def test_what_an_actor_may_reach_is_passed_on(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    run = run_dir / "run.toml"
    text = run.read_text(encoding="utf-8")
    assert "bodies" not in json.loads((main(["pack", str(run)]), capsys.readouterr().out)[1])
    for kept, written in (("false", False), ('"kept/here"', "kept/here")):
        run.write_text(text.replace('policy = "policy.toml"', f'policy = "policy.toml"\nbodies = {kept}'), "utf-8")
        assert main(["pack", str(run)]) == 0
        assert json.loads(capsys.readouterr().out)["bodies"] == written
    text = text.replace('policy = "policy.toml"', 'policy = "policy.toml"\nconfine = "required"')
    text = text.replace('reads = ["actor.py"]', 'reads = ["actor.py"]\nwrites = ["own"]', 1)
    run.write_text(text, encoding="utf-8")
    assert main(["pack", str(run)]) == 0
    packed = json.loads(capsys.readouterr().out)
    assert packed["confine"] == "required"
    assert (packed["actors"][0]["reads"], packed["actors"][0]["writes"]) == (["actor.py"], ["own"])
    assert "limits" not in packed["actors"][0]
    # What an actor's processes are held to, where the run says: passed on as said, and refused if it is no limit.
    limited = text.replace(
        'writes = ["own"]', 'writes = ["own"]\nlimits = { memory_mb = 4096, cpu_s = 600, file_mb = 1 }'
    )
    run.write_text(limited, encoding="utf-8")
    assert main(["pack", str(run)]) == 0
    assert json.loads(capsys.readouterr().out)["actors"][0]["limits"] == {"memory_mb": 4096, "cpu_s": 600, "file_mb": 1}
    bad_ones = ("7", "{ processes = 4 }", "{ memory_mb = 15 }", "{ cpu_s = true }", "{ file_mb = 0 }")
    for bad in (*bad_ones, "{ cpu_s = 31622401 }", "{ memory_mb = 4194305 }"):
        run.write_text(text.replace('writes = ["own"]', f'writes = ["own"]\nlimits = {bad}'), encoding="utf-8")
        assert main(["pack", str(run)]) == 2, bad
        assert "an actor's 'limits' is a table of 'memory_mb' (16 to 4194304)" in capsys.readouterr().err, bad


def test_what_every_actor_may_read_is_added_to_each(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    run = run_dir / "run.toml"
    (run_dir / "installed").mkdir()
    there = str((run_dir / "installed").resolve())
    assert main(["pack", str(run), "--reads", str(run_dir / "installed"), "--reads", str(run_dir)]) == 0
    packed = json.loads(capsys.readouterr().out)
    for actor in packed["actors"]:
        assert actor["reads"] == ["actor.py", there, str(run_dir.resolve())]
    # A path that is not there is a mistake, and is said before anything is written.
    assert main(["pack", str(run), "--reads", str(run_dir / "nowhere")]) == 2
    assert "is not there" in capsys.readouterr().err


def test_a_run_with_findings_is_not_packed(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    run = (run_dir / "run.toml").read_text(encoding="utf-8")
    # Without the worker, the policy has rules about an actor that is not there.
    (run_dir / "run.toml").write_text(run[: run.rindex("[[actor]]")], encoding="utf-8")
    out = run_dir / "run.json"
    assert main(["pack", str(run_dir / "run.toml"), "-o", str(out)]) == 1
    assert "finding(s); this policy may not run" in capsys.readouterr().err
    assert not out.exists()


@pytest.mark.parametrize(
    ("change", "said"),
    [
        (lambda run: run + "\n[extra]\nx = 1\n", "not known"),
        (lambda run: run.replace('policy = "policy.toml"', ""), "needs 'policy'"),
        (lambda run: run.replace('policy = "policy.toml"', "policy = 7"), "'policy' is a path"),
        (lambda run: run.replace('policy = "policy.toml"', 'policy = "missing.toml"'), "missing.toml"),
        (lambda run: run.replace('manifest = "worker.toml"', 'manifest = "missing.toml"'), "missing.toml"),
        (lambda run: run.replace('program = "python3"', "", 1), "needs 'manifest' and 'program'"),
        (lambda run: run.replace('program = "python3"', 'program = "python3"\ncwd = "/"', 1), "an actor has"),
        (lambda run: run.replace("silence_ms = 2000", "silence_ms = 1979-05-27"), "'silence_ms' as a whole number"),
        (lambda run: run.replace("silence_ms = 2000", "silence_ms = 2000.0"), "'silence_ms' as a whole number"),
        (lambda run: run.replace("silence_ms = 2000", "silence_ms = true"), "'silence_ms' as a whole number"),
        (lambda run: run.replace("silence_ms = 2000", "silence_ms = 5"), "from 100 to 600000"),
        (lambda run: run.replace("silence_ms = 2000", "silence_ms = inf"), "'silence_ms' as a whole number"),
        (lambda run: run.replace('dir = "watch"', ""), "needs 'dir'"),
        (lambda run: run.replace('dir = "watch"', "dir = 7"), "are paths"),
        (lambda run: run.replace('dir = "watch"', 'dir = "watch"\nprogram = ""'), "are paths"),
        (lambda run: run.replace('dir = "watch"', 'dir = "watch"\nlatch = false'), "[watchdog] has"),
        (
            lambda run: run.replace("[watchdog]", "[kept]").replace("journal = ", 'watchdog = "w"\njournal = '),
            "not known",
        ),
        (
            lambda run: run.replace('journal = "journal.pala"', "journal = 7"),
            "'journal', 'journal_head' and 'journal_key' are paths",
        ),
        (
            lambda run: run.replace('journal = "journal.pala"', 'journal = ""'),
            "'journal', 'journal_head' and 'journal_key' are paths",
        ),
        (
            lambda run: run.replace('journal = "journal.pala"', 'journal = "journal.pala"\njournal_head = 7'),
            "are paths",
        ),
        (
            lambda run: run.replace(
                'journal = "journal.pala"', 'journal = "journal.pala"\njournal_head = "journal.pala"'
            ),
            "'journal_head' is the journal itself",
        ),
        (lambda run: run.replace('args = ["actor.py", "planner"]', 'args = ["actor.py", 7]'), "list of texts"),
        (lambda run: run.replace('reads = ["actor.py"]', 'reads = "actor.py"', 1), "'reads' is a list of paths"),
        (lambda run: run.replace('args = ["actor.py", "planner"]', 'writes = [""]'), "'writes' is a list of paths"),
        (lambda run: run.replace('args = ["actor.py", "planner"]', "cwd = 1"), "may have 'args', 'env', 'reads'"),
        (
            lambda run: run.replace('policy = "policy.toml"', 'policy = "policy.toml"\nconfine = "maybe"'),
            "'confine' is",
        ),
        (lambda run: run.replace('policy = "policy.toml"', 'policy = "policy.toml"\nbodies = 7'), "'bodies' is"),
        (lambda run: run.replace('policy = "policy.toml"', 'policy = "policy.toml"\nbodies = ""'), "'bodies' is"),
        (
            lambda run: run.replace('policy = "policy.toml"', 'policy = "policy.toml"\nbodies = "journal.pala"'),
            "'bodies' is",
        ),
        (lambda run: run.replace('args = ["actor.py", "planner"]', 'args = "actor.py"'), "list of texts"),
        (lambda run: run.replace('args = ["actor.py", "planner"]', "env = {A = 1}"), "table of texts"),
        (lambda run: run.replace('args = ["actor.py", "planner"]', 'env = {"A=B" = "c"}'), "table of texts"),
        (lambda run: run.replace('program = "python3"', 'program = ""', 1), "list of texts"),
        (lambda run: run.replace('manifest = "worker.toml"', 'manifest = "planner.toml"'), "there twice: ['planner']"),
        (lambda run: run.replace('policy = "policy.toml"', 'policy = "policy.toml"\nx = nan'), "not known"),
        (lambda run: run.replace("[watchdog]", "[watchdog]\nextra = 1"), "[watchdog] has"),
        (lambda run: run + "\n[[", "run.toml"),
    ],
)
def test_a_run_that_is_not_well_written_is_refused(
    run_dir: Path, capsys: pytest.CaptureFixture[str], change: object, said: str
) -> None:
    source = run_dir / "run.toml"
    source.write_text(change(source.read_text(encoding="utf-8")), encoding="utf-8")  # type: ignore[operator]
    assert main(["pack", str(source)]) == 2
    captured = capsys.readouterr()
    assert said in captured.err
    assert captured.out == ""


def test_the_json_is_written_only_beside_the_run(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    elsewhere = run_dir / "elsewhere"
    elsewhere.mkdir()
    assert main(["pack", str(run_dir / "run.toml"), "-o", str(elsewhere / "run.json")]) == 2
    assert "is written beside" in capsys.readouterr().err
    assert not (elsewhere / "run.json").exists()


def test_what_json_cannot_hold_is_refused(run_dir: Path, capsys: pytest.CaptureFixture[str]) -> None:
    policy = run_dir / "policy.toml"
    policy.write_text(policy.read_text(encoding="utf-8") + "\n[later]\nday = 1979-05-27\n", encoding="utf-8")
    assert main(["pack", str(run_dir / "run.toml")]) == 2
    assert capsys.readouterr().out == ""
