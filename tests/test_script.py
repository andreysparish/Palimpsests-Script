"""The script runner, and the vectors a kernel in another language is held to."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from palimpsests_script.script import MAX_FILE_DEPTH, load_scripts, run_script

ROOT = Path(__file__).resolve().parent.parent
VECTORS: dict = {"scripts": []}
for _path in sorted((ROOT / "vectors").glob("kernel-*.json")):
    _part = json.loads(_path.read_text(encoding="utf-8"))
    VECTORS["scripts"] += _part.pop("scripts", [])
    VECTORS.update(_part)


@pytest.mark.parametrize("script", VECTORS["scripts"], ids=lambda script: script["name"])
def test_the_reference_kernel_still_does_what_the_vectors_say(script):
    assert run_script(script) == script["expect"]


@pytest.mark.parametrize("item", VECTORS["checks"], ids=lambda item: item["name"])
def test_the_check_still_finds_what_the_vectors_say(item):
    result = run_script(item)
    assert {"policy": result["policy"], "findings": result["findings"]} == item["expect"]


def test_malformed_policies_and_actors_are_refused():
    for policy in VECTORS["malformed"]:
        assert run_script({"policy": policy, "actors": [], "ops": []}) == {"policy": "invalid"}
    for actors in VECTORS["malformed_actors"]:
        assert run_script({"policy": {"version": 1}, "actors": actors, "ops": []}) == {"actors": "invalid"}
    for script in VECTORS["malformed_scripts"]:
        assert run_script(script) == {"script": "invalid"}


def test_the_vectors_on_disk_are_what_the_generator_writes(monkeypatch):
    monkeypatch.syspath_prepend(str(ROOT / "tools"))
    import gen_vectors

    wanted = gen_vectors.files()
    on_disk = {path.name: path.read_text(encoding="utf-8") for path in (ROOT / "vectors").glob("kernel-*.json")}
    assert on_disk == wanted, "run tools/gen_vectors.py"
    assert all(len(text.encode("utf-8")) < 64_000 for text in wanted.values())
    assert gen_vectors.read_vectors() == VECTORS


def test_the_vectors_reach_every_kind_of_event_and_outcome():
    from palimpsests_script import journal

    kinds = {event["kind"] for script in VECTORS["scripts"] for event in script["expect"]["events"]}
    named = {value for name, value in vars(journal).items() if name.isupper() and isinstance(value, str)}
    assert kinds == named
    outcomes = {outcome["r"] for script in VECTORS["scripts"] for outcome in script["expect"]["outcomes"]}
    assert outcomes == {"ok", "denied", "not_running", "journal_unavailable", "latched", "policy_error", "error"}


def test_an_unknown_call_is_an_error_and_time_is_the_calls_own():
    script = {
        "policy": {"version": 1},
        "actors": [{"actor": {"id": "a", "class": "tool"}}],
        "ops": [{"op": "start", "t": 5}, {"op": "dance", "t": 6}, {"op": "recv", "actor": "a", "t": 7}],
    }
    result = run_script(script)
    assert [outcome["r"] for outcome in result["outcomes"]] == ["ok", "error", "ok"]
    assert {event["ts_ns"] for event in result["events"]} == {5}
    assert result["states"] == {"a": "running"}


def test_a_file_of_scripts_is_read_strictly():
    assert load_scripts('[{"ops": [{"op": "start", "t": 0}], "x": [1.5, -1, "ю", null, true]}]')[0]["x"][0] == 1.5
    deep = "[" * (MAX_FILE_DEPTH + 1) + "]" * (MAX_FILE_DEPTH + 1)
    for text in [
        '{"a": 1}',
        "[-0]",
        "[1e400]",
        "[NaN]",
        "[-Infinity]",
        '["\\ud800"]',
        '[{"\\ud800": 1}]',
        deep,
        "[" * 100000,
    ]:
        with pytest.raises(ValueError):
            load_scripts(text)
    assert load_scripts("[" * MAX_FILE_DEPTH + "]" * MAX_FILE_DEPTH)


def test_the_vector_files_pass_the_strict_reader():
    for path in (ROOT / "vectors").glob("kernel-*.json"):
        assert load_scripts("[" + path.read_text(encoding="utf-8") + "]")


def test_the_reader_refuses_and_reads_what_the_vectors_say():
    for text in VECTORS["unreadable"]:
        with pytest.raises(ValueError):
            load_scripts(text)
    for text in VECTORS["readable"]:
        load_scripts(text)
