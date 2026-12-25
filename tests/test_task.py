"""The task that begins a run as a Windows machine starts, and the one that asks it to end."""

from __future__ import annotations

import getpass
import json
import os
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest

from palimpsests_script.autostart import ending_task, task
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError

NS = {"t": "http://schemas.microsoft.com/windows/2004/02/mit/task"}


@pytest.fixture
def run(tmp_path: Path) -> tuple[Path, Path]:
    """A run as `pscript pack` writes it, as far as a task needs it, and a program to carry it out."""
    here = tmp_path / "a site"
    here.mkdir()
    (here / "run.json").write_text(json.dumps({"watchdog": {"dir": "watch", "silence_ms": 5000}}), encoding="utf-8")
    program = here / "pscript-run.exe"
    program.write_text("", encoding="utf-8")
    return here / "run.json", program


def read(text: str) -> ET.Element:
    # The file says UTF-16, which is how it is written out; as text it is read as it is.
    return ET.fromstring(text.split("?>", 1)[1])  # noqa: S314 - written by this package


def shape(root: ET.Element) -> dict[str, list[str]]:
    """What a task is made of: the children of each part that says what is done, when and as whom."""
    name = lambda node: node.tag.split("}")[1]  # noqa: E731
    parts = {name(node): [name(child) for child in node] for node in root.iter()}
    kept = ("Task", "Triggers", "BootTrigger", "LogonTrigger", "EventTrigger", "Principal", "Actions", "Exec")
    return {part: parts[part] for part in kept if part in parts} | {"Settings": sorted(parts["Settings"])}


def said(root: ET.Element, path: str) -> str | None:
    found = root.find(path, NS)
    return None if found is None else found.text


def test_the_task_begins_the_run_and_has_nothing_that_begins_it_again(run: tuple[Path, Path]) -> None:
    run_file, program = run
    here = run_file.parent.resolve()
    root = read(task(run_file, program=program, user="anna"))
    assert said(root, "t:Actions/t:Exec/t:Command") == str(here / "pscript-run.exe")
    # A path with a space in it is one argument.
    assert said(root, "t:Actions/t:Exec/t:Arguments") == f'--quiet "{here / "run.json"}"'
    assert said(root, "t:Actions/t:Exec/t:WorkingDirectory") == str(here)
    assert root.find("t:Triggers/t:BootTrigger", NS) is not None and len(root.find("t:Triggers", NS)) == 1
    assert said(root, "t:Principals/t:Principal/t:UserId") == "anna"
    assert said(root, "t:Principals/t:Principal/t:LogonType") == "S4U"
    assert said(root, "t:Principals/t:Principal/t:RunLevel") == "LeastPrivilege"
    settings = {child.tag.split("}")[1]: child.text for child in root.find("t:Settings", NS)}
    # Never again by itself: no restart, no making up for a missed start, no second one, no end by the clock.
    assert "RestartOnFailure" not in settings
    assert settings["StartWhenAvailable"] == "false" and settings["MultipleInstancesPolicy"] == "IgnoreNew"
    assert settings["ExecutionTimeLimit"] == "PT0S" and settings["WakeToRun"] == "false"
    assert settings["DisallowStartIfOnBatteries"] == "false" and settings["StopIfGoingOnBatteries"] == "false"
    assert settings["RunOnlyIfIdle"] == "false" and settings["Enabled"] == "true"
    assert settings["Priority"] == "5"
    # And nothing else is in it: one trigger with nothing that repeats, one action.
    assert shape(root) == {
        "Task": ["RegistrationInfo", "Triggers", "Principals", "Settings", "Actions"],
        "Triggers": ["BootTrigger"],
        "BootTrigger": ["Enabled"],
        "Principal": ["UserId", "LogonType", "RunLevel"],
        "Settings": sorted(settings),
        "Actions": ["Exec"],
        "Exec": ["Command", "Arguments", "WorkingDirectory"],
    }
    assert sorted(settings) == sorted(
        [
            "MultipleInstancesPolicy",
            "DisallowStartIfOnBatteries",
            "StopIfGoingOnBatteries",
            "AllowHardTerminate",
            "StartWhenAvailable",
            "RunOnlyIfNetworkAvailable",
            "AllowStartOnDemand",
            "Enabled",
            "Hidden",
            "RunOnlyIfIdle",
            "WakeToRun",
            "ExecutionTimeLimit",
            "Priority",
        ]
    )
    # One of a user's own is begun when that user signs in.
    own = read(task(run_file, program=program, user="anna", own=True))
    assert said(own, "t:Triggers/t:LogonTrigger/t:UserId") == "anna" and len(own.find("t:Triggers", NS)) == 1
    assert said(own, "t:Principals/t:Principal/t:LogonType") == "InteractiveToken"


def test_the_other_task_asks_the_run_to_end_when_a_shutdown_is_asked_for(run: tuple[Path, Path]) -> None:
    run_file, _ = run
    here = run_file.parent.resolve()
    root = read(ending_task(run_file, user="anna"))
    query = said(root, "t:Triggers/t:EventTrigger/t:Subscription")
    asked = ET.fromstring(query)  # noqa: S314 - written by this package
    assert asked.find("Query/Select").text == "*[System[Provider[@Name='User32'] and EventID=1074]]"
    assert asked.find("Query").get("Path") == "System"
    assert said(root, "t:Actions/t:Exec/t:Command") == "%SystemRoot%\\System32\\cmd.exe"
    assert said(root, "t:Actions/t:Exec/t:Arguments") == f'/d /v:off /c type nul > "{here / "watch" / "end"}"'
    assert said(root, "t:Principals/t:Principal/t:LogonType") == "S4U"
    whole = shape(read(task(run_file, program=run[1], user="anna")))
    del whole["BootTrigger"]
    assert shape(root) == whole | {"Triggers": ["EventTrigger"], "EventTrigger": ["Enabled", "Subscription"]}


def test_what_is_not_given_is_taken_from_where_the_task_is_made(
    run: tuple[Path, Path], monkeypatch: pytest.MonkeyPatch
) -> None:
    run_file, program = run
    monkeypatch.setattr("palimpsests_script.autostart.shutil.which", lambda name, path=None: str(program))
    root = read(task(run_file))
    assert said(root, "t:Actions/t:Exec/t:Command") == str(program.resolve())
    # Whoever asks: on Windows with where the account is from before the name.
    for made in (root, read(ending_task(run_file))):
        user = said(made, "t:Principals/t:Principal/t:UserId")
        assert user is not None and user.rsplit("\\", 1)[-1].lower() == getpass.getuser().lower()
        assert ("\\" in user) == (os.name == "nt")
    monkeypatch.setattr("palimpsests_script.autostart.shutil.which", lambda name, path=None: None)
    with pytest.raises(ScriptError, match="name it with --program"):
        task(run_file)


def test_what_a_task_would_read_otherwise_is_refused(run: tuple[Path, Path], tmp_path: Path) -> None:
    run_file, program = run
    for user in ["", " ", 'an"na', "an<na", "an%na", "an\nna", "a/b", "SYSTEM", "nt authority\\system", "S-1-5-18"]:
        with pytest.raises(ScriptError, match="not a name a task takes"):
            task(run_file, program=program, user=user)
        with pytest.raises(ScriptError, match="not a name a task takes"):
            ending_task(run_file, user=user)
    # A name with a domain before it is one, and so is one with a space or an & in it.
    for user in ["OFFICE\\anna", "anna@office.example", "Anna Maria", "R&D"]:
        assert said(read(task(run_file, program=program, user=user)), "t:Principals/t:Principal/t:UserId") == user
    with pytest.raises(ScriptError, match="not a file"):
        task(run_file, program=run_file.parent / "nothing.exe", user="anna")
    for name in ["50%", "a $(Arg0)", "a \ufffe"] + ([] if sys.platform == "win32" else ["a\tb", 'say "x"']):
        there = tmp_path / name
        there.mkdir()
        (there / "run.json").write_text(json.dumps({"watchdog": {"dir": "watch"}}), encoding="utf-8")
        for make in (
            lambda file: task(file, program=program, user="anna"),
            lambda file: ending_task(file, user="anna"),
        ):
            with pytest.raises(ScriptError, match="cannot be written into a task"):
                make(there / "run.json")
    # What XML reads otherwise is written so that it reads as it is.
    there = tmp_path / "a & b"
    there.mkdir()
    (there / "run.json").write_text(json.dumps({"watchdog": {"dir": "watch"}}), encoding="utf-8")
    text = task(there / "run.json", program=program, user="anna")
    assert "a &amp; b" in text and said(read(text), "t:Actions/t:Exec/t:WorkingDirectory") == str(there.resolve())
    for not_a_run in ["[]", "{}", '{"watchdog": {"dir": ""}}', '{"watchdog": 7}', "not json"]:
        (there / "run.json").write_text(not_a_run, encoding="utf-8")
        for make in (
            lambda file: task(file, program=program, user="anna"),
            lambda file: ending_task(file, user="anna"),
        ):
            with pytest.raises(ScriptError):
                make(there / "run.json")
    with pytest.raises(ScriptError):
        task(tmp_path / "nowhere" / "run.json", program=program, user="anna")


def test_the_command_writes_the_task_out_as_the_scheduler_reads_it(
    run: tuple[Path, Path], tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    run_file, program = run
    assert main(["task", str(run_file), "--program", str(program), "--user", "anna"]) == 0
    shown = capsys.readouterr().out
    assert shown == task(run_file, program=program, user="anna")
    out = tmp_path / "run.xml"
    assert main(["task", str(run_file), "--program", str(program), "--user", "anna", "--own", "-o", str(out)]) == 0
    raw = out.read_bytes()
    assert raw[:2] in (b"\xff\xfe", b"\xfe\xff") and capsys.readouterr().out == ""
    assert out.read_text(encoding="utf-16").replace("\r\n", "\n") == task(
        run_file, program=program, user="anna", own=True
    )
    assert main(["task", str(run_file), "--ending", "--user", "anna"]) == 0
    assert capsys.readouterr().out == ending_task(run_file, user="anna")
    assert main(["task", str(tmp_path / "none.json"), "--user", "anna"]) == 2
    for extra in (["--own"], ["--program", str(program)]):
        assert main(["task", str(run_file), "--ending", "--user", "anna", *extra]) == 2


@pytest.mark.skipif(sys.platform != "win32", reason="the Task Scheduler is on Windows")
def test_the_task_scheduler_takes_both_tasks_as_written(run: tuple[Path, Path], tmp_path: Path) -> None:
    run_file, program = run
    for name, words in [("pscript-test-run", []), ("pscript-test-end", ["--ending"])]:
        out = tmp_path / f"{name}.xml"
        assert (
            main(["task", str(run_file), *([] if words else ["--program", str(program)]), *words, "-o", str(out)]) == 0
        )
        made = subprocess.run(
            ["schtasks", "/Create", "/TN", name, "/XML", str(out), "/F"],  # noqa: S607
            capture_output=True,
            text=True,
            check=False,
        )
        denied = made.returncode != 0 and "denied" in (made.stdout + made.stderr).lower()
        if denied and not os.environ.get("CI"):
            pytest.skip("making a task here takes rights this user does not have")
        try:
            assert made.returncode == 0, made.stdout + made.stderr
            kept = subprocess.run(
                ["schtasks", "/Query", "/TN", name, "/XML"],  # noqa: S607
                capture_output=True,
                text=True,
                check=False,
            )
            assert kept.returncode == 0, kept.stdout + kept.stderr
            assert "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>" in kept.stdout
            assert "RestartOnFailure" not in kept.stdout
            assert ("EventTrigger" if words else "BootTrigger") in kept.stdout
            assert "<LogonType>S4U</LogonType>" in kept.stdout and "<Priority>5</Priority>" in kept.stdout
            assert ("/v:off /c type nul" if words else "--quiet") in kept.stdout
        finally:
            subprocess.run(["schtasks", "/Delete", "/TN", name, "/F"], capture_output=True, check=False)  # noqa: S607
