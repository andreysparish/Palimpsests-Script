"""The unit file that begins a run as the machine starts."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import threading
import time

import pytest

from palimpsests_script.autostart import unit
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError

# A unit file is for systemd, and its paths are those of a system that has it.
pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="systemd is not on Windows")


@pytest.fixture
def run(tmp_path):
    """A run as `pscript pack` writes it, as far as a unit needs it, and a program to carry it out."""
    here = tmp_path / "site"
    here.mkdir()
    (here / "run.json").write_text(json.dumps({"watchdog": {"dir": "watch", "silence_ms": 5000}}), encoding="utf-8")
    program = here / "pscript-run"
    program.write_text("", encoding="utf-8")
    return here / "run.json", program


def fields(text: str) -> dict[str, str]:
    return dict(line.split("=", 1) for line in text.splitlines() if "=" in line and not line.startswith("#"))


def test_the_unit_begins_the_run_and_never_begins_it_again(run):
    run_file, program = run
    here = run_file.parent.resolve()
    text = unit(run_file, program=program, user="anna", path="/opt/run/bin:/usr/bin:/bin")
    said = fields(text)
    assert said["ExecStart"] == f"{here}/pscript-run --quiet {here}/run.json"
    assert said["WorkingDirectory"] == str(here) and said["User"] == "anna"
    assert said["Environment"] == "PATH=/opt/run/bin:/usr/bin:/bin"
    # Never again by itself; held off while the stop file is there; asked to end, not killed.
    assert said["Restart"] == "no" and said["Type"] == "exec"
    assert f"ConditionPathExists=!{here}/watch/stop\n" in text
    assert f"ConditionPathExists=!{here}/watch/running\n" in text
    assert said["RequiresMountsFor"] == f"{here} {here}/watch {here}/pscript-run"
    assert said["ExecStop"].endswith(f"sh {here}/watch/end $MAINPID") and "$$1" in said["ExecStop"]
    assert said["SuccessExitStatus"] == "6" and said["WantedBy"] == "multi-user.target"
    assert text.endswith("\n") and "[Unit]\n" in text and "[Service]\n" in text and "[Install]\n" in text
    # One of a user's own names no user and is wanted by that user's session.
    own = fields(unit(run_file, program=program, path="/usr/bin:/bin", own=True))
    assert "User" not in own and own["WantedBy"] == "default.target"


def test_what_is_not_given_is_taken_from_where_the_unit_is_made(run, monkeypatch):
    run_file, program = run
    monkeypatch.setenv("PATH", f"{program.parent}:/usr/bin:/bin")
    monkeypatch.setattr("getpass.getuser", lambda: "boris")
    os.chmod(program, 0o700)
    said = fields(unit(run_file))
    assert said["ExecStart"].startswith(f"{program.resolve()} ") and said["User"] == "boris"
    assert said["Environment"] == f"PATH={program.parent}:/usr/bin:/bin"
    monkeypatch.setenv("PATH", "/nowhere")
    with pytest.raises(ScriptError, match="--program"):
        unit(run_file)
    # The stop command's `sleep` has to be among the run's programs.
    with pytest.raises(ScriptError, match="sleep"):
        unit(run_file, program=program)
    monkeypatch.setenv("PATH", "")
    with pytest.raises(ScriptError, match="--path"):
        unit(run_file, program=program)


def test_what_a_unit_file_would_read_otherwise_is_refused(run, tmp_path):
    run_file, program = run
    for path in (
        "/usr/bin:/opt/my programs",
        "/usr/bin:/opt/100%",
        "/usr/bin:/opt/$HOME",
        '/usr/"bin"',
        "/usr/bin\n/x",
    ):
        with pytest.raises(ScriptError, match="unit file"):
            unit(run_file, program=program, path=path)
    # Where programs are looked for is named whole.
    for path in (":", "/usr/bin::/bin", "-/usr/bin", "bin:/usr/bin", "/usr/bin:."):
        with pytest.raises(ScriptError, match="from the root"):
            unit(run_file, program=program, path=path)
    assert unit(run_file, program=program, user="1000", path="/usr/bin:/bin")
    for user in ("", "anna b", "anna\nUser=root", "%u", "-", ".", "-anna"):
        with pytest.raises(ScriptError, match="not a name"):
            unit(run_file, program=program, user=user, path="/usr/bin:/bin")
    spaced = tmp_path / "a site"
    spaced.mkdir()
    shutil.copy(run_file, spaced / "run.json")
    with pytest.raises(ScriptError, match="unit file"):
        unit(spaced / "run.json", program=program, path="/usr/bin:/bin")
    with pytest.raises(ScriptError, match="not a file"):
        unit(run_file, program=tmp_path / "none", path="/usr/bin:/bin")
    # What is not a run.
    for text in ("{", "[]", "{}", '{"watchdog": {"dir": ""}}', '{"watchdog": {"dir": 5}}'):
        other = tmp_path / "other.json"
        other.write_text(text, encoding="utf-8")
        with pytest.raises(ScriptError):
            unit(other, program=program, path="/usr/bin:/bin")
    with pytest.raises(ScriptError):
        unit(tmp_path / "none.json", program=program, path="/usr/bin:/bin")
    # A watchdog's directory that leads out of the run's is named as it really is.
    run_file.write_text(json.dumps({"watchdog": {"dir": "../elsewhere/w"}}), encoding="utf-8")
    assert f"ConditionPathExists=!{tmp_path.resolve()}/elsewhere/w/stop\n" in unit(
        run_file, program=program, path="/usr/bin:/bin"
    )


def test_the_command_writes_the_unit_out(run, tmp_path, capsys):
    run_file, program = run
    args = ["unit", str(run_file), "--program", str(program), "--user", "anna", "--path", "/usr/bin:/bin"]
    assert main(args) == 0
    printed = capsys.readouterr().out
    assert printed == unit(run_file, program=program, user="anna", path="/usr/bin:/bin")
    out = tmp_path / "x.service"
    assert main([*args, "--own", "-o", str(out)]) == 0
    assert "WantedBy=default.target" in out.read_text(encoding="utf-8") and capsys.readouterr().out == ""
    assert main(["unit", str(tmp_path / "none.json"), "--program", str(program)]) == 2
    assert "error:" in capsys.readouterr().err


def test_the_stop_command_asks_the_run_to_end_and_waits_until_it_has(run):
    run_file, program = run
    watch = run_file.parent / "watch"
    watch.mkdir()
    end = watch / "end"
    # Something that takes the first wish to end for one left from before, as a run that
    # is just beginning does, and ends a moment after it is asked again.
    asked = [
        sys.executable,
        "-c",
        "import os,sys,time\n"
        "e=sys.argv[1]\n"
        "while not os.path.exists(e): time.sleep(0.02)\n"
        "os.remove(e)\n"
        "while not os.path.exists(e): time.sleep(0.02)\n"
        "time.sleep(0.3)",
    ]
    standing = subprocess.Popen([*asked, str(end)])
    # What began it takes its ending in, as systemd does: one that has ended is then gone.
    threading.Thread(target=standing.wait, daemon=True).start()
    stop = fields(unit(run_file, program=program, path="/usr/bin:/bin"))["ExecStop"]
    # As systemd reads the line: `$$` is a dollar, and `$MAINPID` is the process it began.
    assert stop.startswith("/bin/sh -c '") and stop.count("'") == 2
    script = stop.split("'")[1].replace("$$", "$")
    done = subprocess.run(["/bin/sh", "-c", script, "sh", str(end), str(standing.pid)], timeout=30)
    # It asked again, and came back only once the process had ended.
    assert done.returncode == 0 and end.exists() and standing.poll() is not None
    # With nothing to wait for it comes back at once, and asks nothing.
    end.unlink()
    began = time.monotonic()
    assert subprocess.run(["/bin/sh", "-c", script, "sh", str(end), str(standing.pid)], timeout=30).returncode == 0
    assert not end.exists() and time.monotonic() - began < 0.9
    # Where it cannot ask, it says so by how it ends, and does not wait the time out.
    here = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
    try:
        nowhere = str(watch / "none" / "end")
        assert subprocess.run(["/bin/sh", "-c", script, "sh", nowhere, str(here.pid)], timeout=30).returncode != 0
    finally:
        here.kill()
        here.wait()


@pytest.mark.skipif(shutil.which("systemd-analyze") is None, reason="no systemd here to read the unit")
def test_systemd_takes_the_unit_as_written(run, tmp_path):
    run_file, program = run
    os.chmod(program, 0o700)
    for own in (False, True):
        file = tmp_path / "pscript-test.service"
        file.write_text(unit(run_file, program=program, user="root", path="/usr/bin:/bin", own=own), encoding="utf-8")
        analyze = shutil.which("systemd-analyze")
        read = subprocess.run([analyze, "verify", str(file)], capture_output=True, text=True, timeout=60)
        assert read.returncode == 0 and "pscript-test.service" not in read.stderr, read.stderr
