"""The models' files of a run, as its description says them."""

from __future__ import annotations

import hashlib
import json
import os
import tomllib
from pathlib import Path

import pytest

from palimpsests_script import starter, weights
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError

BYTES = b"GGUF" + bytes(range(256)) * 9
SHA = hashlib.sha256(BYTES).hexdigest()


def a_model(where: Path, name: str = "toy.gguf", data: bytes = BYTES) -> Path:
    file = where / name
    file.write_bytes(data)
    return file


def test_what_a_file_is_is_found_by_reading_it_whole(tmp_path: Path) -> None:
    file = a_model(tmp_path)
    about = file.stat()
    told: list[str] = []
    said = weights.said_of(file, None, told.append)
    assert said == {"file": str(file.resolve()), "sha256": SHA, "bytes": len(BYTES), "modified_ns": about.st_mtime_ns}
    assert weights.is_said(said) and len(told) == 1 and "reckon its SHA-256" in told[0]
    assert weights.sha256_of(a_model(tmp_path, "empty.bin", b"")) == hashlib.sha256(b"").hexdigest()
    seen: list[int] = []
    long = a_model(tmp_path, "long.bin", b"a" * (weights.AT_ONCE * 2 + 5))
    assert weights.sha256_of(long, seen.append) == hashlib.sha256(b"a" * (weights.AT_ONCE * 2 + 5)).hexdigest()
    assert seen == [weights.AT_ONCE, weights.AT_ONCE * 2, weights.AT_ONCE * 2 + 5]
    for missing in (tmp_path / "none.gguf", tmp_path):
        with pytest.raises(ScriptError, match="a model's file"):
            weights.said_of(missing)


def test_a_file_that_is_known_is_not_read_again_unless_it_was_written_since(tmp_path: Path, monkeypatch) -> None:
    file = a_model(tmp_path)
    about = file.stat()
    claimed = "ab" * 32
    known = {file.resolve(): (claimed, about.st_size, about.st_mtime_ns)}
    read: list[Path] = []
    whole = weights.sha256_of
    monkeypatch.setattr(weights, "sha256_of", lambda file, told=None: read.append(file) or whole(file))
    # Still that long and that old: what is known of it is taken, and it is not read.
    assert weights.said_of(file, known)["sha256"] == claimed and read == []
    # Another length, or another date, or not known at all: read whole.
    for other in (
        {file.resolve(): (claimed, about.st_size + 1, about.st_mtime_ns)},
        {file.resolve(): (claimed, about.st_size, about.st_mtime_ns + 1)},
        {tmp_path / "other.gguf": (claimed, about.st_size, about.st_mtime_ns)},
        {},
    ):
        assert weights.said_of(file, other)["sha256"] == SHA
    assert len(read) == 4

    # Written while it was read: refused, and to be packed again.
    def written_meanwhile(file: Path, told=None) -> str:
        os.utime(file, ns=(about.st_atime_ns, about.st_mtime_ns + 1_000_000_000))
        return whole(file)

    monkeypatch.setattr(weights, "sha256_of", written_meanwhile)
    with pytest.raises(ScriptError, match="written while it was read"):
        weights.said_of(file)


def test_what_is_known_of_a_file_is_given_as_one_word() -> None:
    file, known = weights.known_of(f"{SHA.upper()}:2304:1767000000000000000=/models/toy=q4.gguf")
    assert file == Path("/models/toy=q4.gguf").resolve() and known == (SHA, 2304, 1767000000000000000)
    for wrong in (
        "",
        SHA,
        f"{SHA}=/m.gguf",
        f"{SHA}:1=/m.gguf",
        f"{SHA[:-1]}:1:1=/m.gguf",
        f"{SHA}:1:1=",
        f"{SHA}:-1:1=/m",
        f"{SHA}:1:x=/m",
    ):
        with pytest.raises(ScriptError, match="--model-digest"):
            weights.known_of(wrong)


def test_where_a_file_came_from_is_taken_from_the_file_beside_it_if_it_speaks_of_the_same(tmp_path: Path) -> None:
    file = a_model(tmp_path)
    beside = tmp_path / "toy.gguf.origin.json"
    url = "https://models.example.org/org/toy/toy.gguf"
    beside.write_text(json.dumps({"sha256": SHA, "url": url, "bytes": len(BYTES)}))
    assert weights.said_of(file)["from"] == url
    for other in (
        {"sha256": "00" * 32, "url": url},
        {"sha256": SHA},
        {"sha256": SHA, "url": 7},
        {"sha256": SHA, "url": ""},
        {"sha256": SHA, "url": "https://h/" + "a" * 1000},
        {"sha256": SHA, "url": "https://h/a b"},
        {"sha256": SHA, "url": "https://h/\u00e9"},
        [SHA, url],
        "text",
    ):
        beside.write_text(json.dumps(other))
        assert "from" not in weights.said_of(file), other
    beside.write_bytes(b"\xff not json")
    assert "from" not in weights.said_of(file)


def packed(tmp_path: Path, lines: str, *more: str) -> tuple[int, dict | None]:
    """Pack a run of one actor whose table ends with these lines."""
    (tmp_path / "policy.toml").write_text("version = 1\n")
    (tmp_path / "a.toml").write_text('[actor]\nid = "a"\nclass = "deliberative"\n')
    head, _, actor = lines.partition("---\n")
    (tmp_path / "run.toml").write_text(
        f'policy = "policy.toml"\njournal = "journal.pala"\n{head}'
        '[watchdog]\ndir = "watch"\nsilence_ms = 5000\n'
        f'[[actor]]\nmanifest = "a.toml"\nprogram = "/bin/true"\n{actor}'
    )
    out = tmp_path / "run.json"
    out.unlink(missing_ok=True)
    code = main(["pack", str(tmp_path / "run.toml"), "-o", str(out), *more])
    return code, json.loads(out.read_text()) if out.exists() else None


def test_a_run_is_packed_with_what_its_models_files_are(tmp_path: Path, capsys) -> None:
    file = a_model(tmp_path)
    a_model(tmp_path, "tiny.bin", b"lmgg")
    code, run = packed(tmp_path, f'---\nmodels = ["toy.gguf", {json.dumps(str(tmp_path / "tiny.bin"))}]\n')
    assert code == 0 and "check_models" not in run
    models = run["actors"][0]["models"]
    assert [one["sha256"] for one in models] == [SHA, hashlib.sha256(b"lmgg").hexdigest()]
    assert models[0] == weights.said_of(file) and all(weights.is_said(one) for one in models)
    assert capsys.readouterr().err.count("reckon its SHA-256") == 2
    # What is known of a file is taken, and the file is not read; how they are checked is carried.
    about = file.stat()
    known = f"{'cd' * 32}:{about.st_size}:{about.st_mtime_ns}={file}"
    code, run = packed(tmp_path, 'check_models = "sha256"\n---\nmodels = ["toy.gguf"]\n', "--model-digest", known)
    assert code == 0 and run["check_models"] == "sha256"
    assert run["actors"][0]["models"][0]["sha256"] == "cd" * 32
    assert "reckon" not in capsys.readouterr().err
    # A run that names none says nothing of them.
    code, run = packed(tmp_path, "---\n")
    assert code == 0 and "models" not in run["actors"][0]
    for lines, why in [
        ('---\nmodels = "toy.gguf"\n', "'models' is a list"),
        ("---\nmodels = [7]\n", "'models' is a list"),
        ('---\nmodels = [""]\n', "'models' is a list"),
        ("---\nmodels = [" + ", ".join(['"toy.gguf"'] * 17) + "]\n", "at most 16"),
        ('---\nmodels = ["none.gguf"]\n', "cannot be read"),
        ('check_models = "by-eye"\n---\n', "'check_models' is"),
        ("check_models = true\n---\n", "'check_models' is"),
    ]:
        code, run = packed(tmp_path, lines)
        assert code == 2 and run is None and why in capsys.readouterr().err, lines
    code, _ = packed(tmp_path, "---\n", "--model-digest", "what")
    assert code == 2 and "--model-digest" in capsys.readouterr().err


def test_a_run_made_from_a_profile_names_each_actors_models(tmp_path: Path, capsys) -> None:
    one, other = a_model(tmp_path, "one.gguf"), a_model(tmp_path, "other.gguf", BYTES + b"!")
    about = other.stat()
    known = f"{'ef' * 32}:{about.st_size}:{about.st_mtime_ns}={other}"
    asked = ["init", str(tmp_path / "run"), "--profile", "pair", "--model", str(one)]
    assert main([*asked, "--model-for", f"checker={other}", "--model-digest", known, "--check-models", "sha256"]) == 0
    run = json.loads((tmp_path / "run" / "run.json").read_text())
    assert run["check_models"] == "sha256"
    models = {actor["manifest"]["actor"]["id"]: actor["models"] for actor in run["actors"]}
    assert [one["sha256"] for one in models["author"]] == [SHA]
    assert [one["sha256"] for one in models["checker"]] == ["ef" * 32]
    assert models["author"][0]["file"] == str(one.resolve())
    # Each of them is a file the actor is given to read.
    for actor in run["actors"]:
        assert {one["file"] for one in actor["models"]} <= set(actor["reads"])
    toml = tomllib.loads((tmp_path / "run" / "run.toml").read_text())
    assert toml["check_models"] == "sha256" and toml["actor"][0]["models"] == [str(one.resolve())]
    capsys.readouterr()
    # With the toy model there is no file, and nothing is said of one.
    assert main(["init", str(tmp_path / "toy"), "--profile", "pair"]) == 0
    run = json.loads((tmp_path / "toy" / "run.json").read_text())
    assert "check_models" not in run and all("models" not in actor for actor in run["actors"])
    assert "check_models" not in (tmp_path / "toy" / "run.toml").read_text()
    # A model that looks is two files, and both are named.
    eye, proj = a_model(tmp_path, "eye.gguf"), a_model(tmp_path, "mmproj.gguf", b"GGUF proj")
    assert starter.make(tmp_path / "pics", "pictures", one, eye=(eye, proj)).is_file()
    run = json.loads((tmp_path / "pics" / "run.json").read_text())
    models = {
        actor["manifest"]["actor"]["id"]: [Path(m["file"]).name for m in actor["models"]] for actor in run["actors"]
    }
    assert models["eye"] == ["eye.gguf", "mmproj.gguf"] and models["writer"] == ["one.gguf"]


def test_every_models_file_of_a_run_can_be_read_whole_and_held_to_what_the_run_says(tmp_path: Path, capsys) -> None:
    file = a_model(tmp_path)
    code, _ = packed(tmp_path, '---\nmodels = ["toy.gguf"]\n')
    run_file = tmp_path / "run.json"
    capsys.readouterr()
    assert code == 0 and main(["check-models", str(run_file)]) == 0
    assert f"is the file the run was made for (SHA-256 {SHA})" in capsys.readouterr().out
    # Other bytes of the same length, whatever its date: not the file.
    about = file.stat()
    file.write_bytes(BYTES[:-1] + b"!")
    os.utime(file, ns=(about.st_atime_ns, about.st_mtime_ns))
    assert main(["check-models", str(run_file)]) == 1
    said = capsys.readouterr()
    assert "has the SHA-256" in said.out and "1 model's file(s) are not what the run was made for" in said.err
    file.write_bytes(b"GGUF")
    assert main(["check-models", str(run_file)]) == 1
    assert "bytes long" in capsys.readouterr().out
    file.unlink()
    assert main(["check-models", str(run_file)]) == 1
    assert "cannot be read" in capsys.readouterr().out
    # A run with none, and what is no run.
    code, _ = packed(tmp_path, "---\n")
    assert code == 0 and main(["check-models", str(run_file)]) == 0
    assert "names no model's file" in capsys.readouterr().out
    for text in ("{", "[]", '{"actors": [7]}', '{"actors": [{"models": [{"file": "x"}]}]}'):
        run_file.write_text(text)
        assert main(["check-models", str(run_file)]) == 2
    assert main(["check-models", str(tmp_path / "none.json")]) == 2
