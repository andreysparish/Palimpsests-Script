"""The key a journal's head file is marked with: made here, named in a run, made with a run from a profile."""

from __future__ import annotations

import json
import os
import shutil
import stat
import sys
from pathlib import Path

import pytest

from palimpsests_script import keys, starter
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError

HELLO = Path(__file__).resolve().parents[1] / "examples" / "hello"


def test_a_key_is_64_digits_in_a_new_file_of_its_owner_alone(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    path = tmp_path / "journal.key"
    assert main(["key", str(path)]) == 0
    said = capsys.readouterr().out
    text = path.read_text(encoding="ascii")
    assert len(text) == 65 and text.endswith("\n") and int(text, 16) >= 0
    # What is said names the file and holds nothing of the key.
    assert str(path) in said and text[:8] not in said
    if os.name == "posix":
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
    # No two are alike, and one that is there is not written over.
    other = keys.make_key(tmp_path / "other.key")
    assert other.read_text(encoding="ascii") != text
    assert main(["key", str(path)]) == 2
    assert "not written over" in capsys.readouterr().err
    assert path.read_text(encoding="ascii") == text
    with pytest.raises(ScriptError, match="cannot make the key"):
        keys.make_key(tmp_path / "no-such-directory" / "journal.key")


def test_a_key_that_cannot_be_written_whole_is_not_left(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    def full(*_: object, **__: object) -> None:
        raise OSError(28, "No space left on device")

    monkeypatch.setattr(keys.os, "fsync", full)
    path = tmp_path / "journal.key"
    with pytest.raises(ScriptError, match="cannot make the key: No space left"):
        keys.make_key(path)
    assert not path.exists()


def test_a_run_names_its_key_and_the_name_is_passed_on(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    for name in ("run.toml", "policy.toml", "planner.toml", "worker.toml"):
        shutil.copy(HELLO / name, tmp_path / name)
    run = tmp_path / "run.toml"
    text = run.read_text(encoding="utf-8")

    def packed(added: str) -> int:
        run.write_text(text.replace('journal = "journal.pala"', f'journal = "journal.pala"\n{added}'), encoding="utf-8")
        return main(["pack", str(run)])

    assert packed('journal_key = "keys/journal.key"') == 0
    assert json.loads(capsys.readouterr().out)["journal_key"] == "keys/journal.key"
    for added, why in [
        ("journal_key = 7", "are paths"),
        ('journal_key = ""', "are paths"),
        ('journal_key = "journal.pala"', "'journal_key' is the journal or its head file"),
        ('journal_key = "journal.pala.head"', "'journal_key' is the journal or its head file"),
        ('journal_head = "h"\njournal_key = "h"', "'journal_key' is the journal or its head file"),
        ('journal_key = "k"\nbodies = "k"', "'bodies' is"),
    ]:
        assert packed(added) == 2, added
        assert why in capsys.readouterr().err, added
    # With the head file elsewhere, the name beside the journal is free.
    assert packed('journal_head = "h"\njournal_key = "journal.pala.head"') == 0


def test_a_run_made_from_a_profile_has_a_key_that_no_actor_is_given(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    where = tmp_path / "site"
    assert main(["init", str(where), "--profile", "pair"]) == 0
    said = capsys.readouterr().out
    assert "kept with the key in keys/journal.key" in said
    run = json.loads((where / "run.json").read_text(encoding="utf-8"))
    assert run["journal_key"] == starter.KEY == "keys/journal.key"
    key = where / "keys" / "journal.key"
    assert len(key.read_text(encoding="ascii")) == 65
    if os.name == "posix":
        assert stat.S_IMODE(key.stat().st_mode) == 0o600
        assert stat.S_IMODE(key.parent.stat().st_mode) == 0o700
    # What each actor is given is its own description, where Python is, and where it writes.
    install = {str(Path(path).resolve()) for path in starter._everyone_reads()}
    for actor in run["actors"]:
        name = actor["manifest"]["actor"]["id"]
        assert set(actor["reads"]) - install == {f"{name}.json"} and actor["writes"] == ["out"]
        for given in set(actor["reads"]) - install | set(actor["writes"]):
            assert not (where / given).resolve().is_relative_to(key.parent)
            assert not key.is_relative_to((where / given).resolve())
    # Each run made has a key of its own.
    assert main(["init", str(tmp_path / "other"), "--profile", "pair"]) == 0
    assert (tmp_path / "other" / "keys" / "journal.key").read_bytes() != key.read_bytes()
    assert sys.prefix  # where Python is installed is not where the run is
