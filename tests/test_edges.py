from __future__ import annotations

import json

import pytest

from palimpsests_script import FileJournal, Watchdog
from palimpsests_script.cli import main


def test_file_journal_appends_and_continues_numbering(tmp_path):
    path = tmp_path / "run.jsonl"
    journal = FileJournal(path)
    journal.append(1, "a", {"x": 1})
    journal.append(2, "b", {})
    journal.close()

    again = FileJournal(path)
    assert again.append(3, "c", {}).seq == 2
    again.close()

    lines = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    assert [line["kind"] for line in lines] == ["a", "b", "c"]
    assert lines[0]["x"] == 1


def test_watchdog_kills_what_does_not_reach_a_safe_state():
    killed: list[str] = []
    watchdog = Watchdog(clock=lambda: 7)

    def refuses() -> bool:
        return False

    def crashes() -> bool:
        raise RuntimeError("hung")

    watchdog.register("good", lambda: True, lambda: killed.append("good"))
    watchdog.register("slow", refuses, lambda: killed.append("slow"))
    watchdog.register("hung", crashes, lambda: killed.append("hung"))

    def cannot_kill() -> None:
        raise RuntimeError("no such process")

    watchdog.register("gone", refuses, cannot_kill)
    watchdog.register("last", refuses, lambda: killed.append("last"))
    watchdog.register("spare", refuses, lambda: killed.append("spare"), stays=True)
    assert watchdog.self_test()

    report = watchdog.full_stop("op-1", "button")
    assert report.safe == ("good",)
    assert report.killed == ("slow", "hung", "gone", "last")
    assert report.left_running == ("spare",)  # a fallback is not touched, and the report says so
    assert killed == ["slow", "hung", "last"]  # one kill that fails does not spare the rest
    assert watchdog.latched and report.ts_ns == 7 and watchdog.generation == 1

    watchdog.reset()
    assert not watchdog.latched


def test_watchdog_stops_even_with_a_broken_clock():
    def broken() -> int:
        raise OSError("no clock")

    watchdog = Watchdog(clock=broken)
    watchdog.register("a", lambda: True, lambda: None)
    assert watchdog.full_stop("op-1").ts_ns == -1 and watchdog.latched


def test_file_journal_survives_a_torn_line_and_refuses_after_a_failed_write(tmp_path, monkeypatch):
    path = tmp_path / "run.jsonl"
    path.write_text('{"seq": 0, "kind": "a"}\n{"seq": 1, "ki', encoding="utf-8")
    journal = FileJournal(path)
    assert journal.append(5, "b", {}).seq == 2
    assert path.read_text(encoding="utf-8").count("\n") == 3  # the torn line was closed off, not joined

    def fails(fd):
        raise OSError("io error")

    monkeypatch.setattr("os.fsync", fails)
    with pytest.raises(OSError, match="io error"):
        journal.append(6, "c", {})
    monkeypatch.undo()
    with pytest.raises(OSError, match="reopen"):
        journal.append(7, "d", {})
    journal.close()
    again = FileJournal(path)
    assert again.append(8, "e", {}).seq == 4
    again.close()


def test_cli_demo_and_check(tmp_path, capsys):
    assert main(["demo"]) == 0
    out = capsys.readouterr().out
    assert "policy_loaded" in out and "denied" in out and "stop_refused" in out

    assert main(["demo", "--json"]) == 0
    first = json.loads(capsys.readouterr().out.splitlines()[0])
    assert first["kind"] == "policy_loaded"

    policy = tmp_path / "policy.toml"
    policy.write_text(
        'version = 1\n[[allow.tool]]\nactor = "a"\ntool = "t"\n',
        encoding="utf-8",
    )
    actor = tmp_path / "a.toml"
    actor.write_text('[actor]\nid = "a"\nclass = "tool"\n', encoding="utf-8")
    assert main(["check", str(policy), str(actor)]) == 0

    actor.write_text('[actor]\nid = "a"\nclass = "tool"\n[io]\nreads_untrusted = true\n', encoding="utf-8")
    assert main(["check", str(policy), str(actor)]) == 1
    assert "quarantine" in capsys.readouterr().out

    actor.write_text("[actor]\n", encoding="utf-8")
    assert main(["check", str(policy), str(actor)]) == 2
