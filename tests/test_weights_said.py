"""`pscript model-digest`: what a model's file is, said so that a run can be made without reading it again."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from palimpsests_script import weights
from palimpsests_script.cli import main

BYTES = b"GGUF" + bytes(range(256)) * 9


def test_what_a_file_is_said_as_pack_takes_it_back(tmp_path: Path, capsys) -> None:
    file = tmp_path / "toy.gguf"
    file.write_bytes(BYTES)
    other = tmp_path / "other.gguf"
    other.write_bytes(BYTES + b"more")
    assert main(["model-digest", str(file), str(other)]) == 0
    printed = capsys.readouterr()
    lines = [json.loads(line) for line in printed.out.splitlines()]
    assert [line["file"] for line in lines] == [str(file.resolve()), str(other.resolve())]
    one = lines[0]
    assert one["sha256"] == hashlib.sha256(BYTES).hexdigest() and one["bytes"] == len(BYTES)
    assert one["known"] == f"{one['sha256']}:{one['bytes']}:{file.stat().st_mtime_ns}"
    # That it was read whole is said aside, not among the lines.
    assert printed.err.count("reckon its SHA-256") == 2
    # Given back, it spares the reading: for as long as the file is that long and that old.
    known = dict([weights.known_of(f"{one['known']}={file}")])
    said: list[str] = []
    assert weights.said_of(file, known, said.append)["sha256"] == one["sha256"] and said == []
    file.write_bytes(BYTES + b"!")
    assert weights.said_of(file, known, said.append)["sha256"] != one["sha256"] and len(said) == 1


def test_what_is_no_file_is_refused_and_what_came_before_it_is_still_said(tmp_path: Path, capsys) -> None:
    file = tmp_path / "toy.gguf"
    file.write_bytes(BYTES)
    assert main(["model-digest", str(file), str(tmp_path / "nothing"), str(file)]) == 2
    printed = capsys.readouterr()
    assert len(printed.out.splitlines()) == 1 and "nothing" in printed.err
    assert main(["model-digest", str(tmp_path)]) == 2
    assert capsys.readouterr().out == ""
