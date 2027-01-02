"""The models' files of a run: what is not taken at its word, and what is kept off the record."""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path

import pytest

from palimpsests_script import kernel, weights
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError

BYTES = b"GGUF" + bytes(range(256)) * 5
SHA = hashlib.sha256(BYTES).hexdigest()


def a_model(where: Path, name: str = "toy.gguf") -> Path:
    file = where / name
    file.write_bytes(BYTES)
    return file


def origin(file: Path, url: object, sha256: str = SHA) -> None:
    Path(str(file) + ".origin.json").write_text(json.dumps({"sha256": sha256, "url": url}), encoding="utf-8")


def test_where_a_file_came_from_is_recorded_without_what_lets_one_in(tmp_path: Path) -> None:
    file = a_model(tmp_path)
    for url, kept in (
        ("https://h.example/m.gguf", "https://h.example/m.gguf"),
        ("https://h.example/m.gguf?token=abc&sig=1", "https://h.example/m.gguf"),
        ("https://h.example/m.gguf#part", "https://h.example/m.gguf"),
        ("https://h.example/a@b/m.gguf", "https://h.example/a@b/m.gguf"),
        ("https://someone:word@h.example/m.gguf", None),
        ("https://someone@h.example/m.gguf?x=1", None),
        ("https://h.example/a b", None),
        ("https://h.example/" + "a" * weights.FROM_AT_MOST, None),
        ("?only", None),
        (7, None),
    ):
        origin(file, url)
        assert weights.said_of(file).get("from") == kept, url
    # Of another SHA-256, too deep to be read, or not a file: it says nothing, and packing goes on.
    origin(file, "https://h.example/m.gguf", "0" * 64)
    assert "from" not in weights.said_of(file)
    Path(str(file) + ".origin.json").write_text("[" * 30000, encoding="utf-8")
    assert "from" not in weights.said_of(file)
    Path(str(file) + ".origin.json").unlink()
    Path(str(file) + ".origin.json").mkdir()
    assert "from" not in weights.said_of(file)


@pytest.mark.skipif(os.name != "posix", reason="links and pipes as POSIX has them")
def test_a_link_is_the_file_it_leads_to_and_a_pipe_is_no_models_file(tmp_path: Path) -> None:
    kept = tmp_path / "kept"
    kept.mkdir()
    blob = a_model(kept, "blob-1")
    link = tmp_path / "toy.gguf"
    link.symlink_to(blob)
    origin(link, "https://h.example/toy.gguf")
    said = weights.said_of(link)
    # Said by the path of the file itself; where it came from may stand beside the link.
    assert said["file"] == str(blob.resolve()) and said["from"] == "https://h.example/toy.gguf"
    pipe = tmp_path / "pipe"
    os.mkfifo(pipe)
    with pytest.raises(ScriptError, match="a model's file is a file"):
        weights.said_of(pipe)
    # A packed run that names a pipe is told so, and is not waited on.
    run = tmp_path / "run.json"
    one = {"file": str(pipe), "sha256": SHA, "bytes": 0, "modified_ns": 1}
    run.write_text(json.dumps({"actors": [{"manifest": {"actor": {"id": "a"}}, "models": [one]}]}), encoding="utf-8")
    told: list[str] = []
    assert weights.checked(run, told.append) == 1 and told == [f"a: {pipe}: is not a file"]


def test_a_packed_run_that_is_amiss_is_refused_and_not_fallen_over(tmp_path: Path, capsys) -> None:
    run = tmp_path / "run.json"
    one = {"file": "a.gguf", "sha256": SHA, "bytes": 1, "modified_ns": 1}
    for amiss in (
        "[" * 100000,
        json.dumps({"actors": [{"manifest": {"actor": 7}, "models": [{**one, "file": "a\u0000b"}]}]}),
        json.dumps({"actors": [{"manifest": {"actor": {"id": 7}}, "models": [{**one, "bytes": -1}]}]}),
        json.dumps({"actors": [{"manifest": 7, "models": 7}]}),
        json.dumps({"actors": 7}),
    ):
        run.write_text(amiss, encoding="utf-8")
        assert main(["check-models", str(run)]) == 2, amiss[:40]
    capsys.readouterr()
    # An actor that is said amiss is still looked at for its models.
    a_model(tmp_path, "a.gguf")
    here = {**one, "bytes": len(BYTES)}
    run.write_text(json.dumps({"actors": [{"manifest": {"actor": 7}, "models": [here]}]}), encoding="utf-8")
    assert main(["check-models", str(run)]) == 0
    assert capsys.readouterr().out.startswith("?: ")


def test_what_is_said_of_a_model_is_bounded_as_the_kernel_bounds_it() -> None:
    assert weights.CHECKS == kernel.MODEL_CHECKS
    assert weights.FROM_AT_MOST == kernel.MODEL_FROM_AT_MOST


def test_a_file_two_actors_work_from_is_read_once_and_what_is_not_used_is_said(tmp_path: Path, capsys) -> None:
    file = a_model(tmp_path)
    (tmp_path / "policy.toml").write_text("version = 1\n")
    actors = ""
    for name in ("a", "b"):
        (tmp_path / f"{name}.toml").write_text(f'[actor]\nid = "{name}"\nclass = "deliberative"\n')
        actors += f'[[actor]]\nmanifest = "{name}.toml"\nprogram = "/bin/true"\nmodels = ["toy.gguf"]\n'
    head = 'policy = "policy.toml"\njournal = "journal.pala"\n{}[watchdog]\ndir = "watch"\nsilence_ms = 5000\n'
    (tmp_path / "run.toml").write_text(head.format("") + actors)
    out = tmp_path / "run.json"
    other = f"{'ab' * 32}:1:1={tmp_path / 'other.gguf'}"
    assert main(["pack", str(tmp_path / "run.toml"), "-o", str(out), "--model-digest", other]) == 0
    said = capsys.readouterr().err
    assert said.count("reckon its SHA-256") == 1
    assert f"--model-digest: {(tmp_path / 'other.gguf').resolve()} is no model's file of this run" in said
    run = json.loads(out.read_text())
    assert run["actors"][0]["models"] == run["actors"][1]["models"] == [weights.said_of(file)]
    # How they are to be checked is looked at before any file is read.
    (tmp_path / "run.toml").write_text(head.format('check_models = "md5"\n') + actors)
    assert main(["pack", str(tmp_path / "run.toml"), "-o", str(out)]) == 2
    assert "reckon" not in capsys.readouterr().err
