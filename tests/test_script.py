"""The script runner, and the vectors a kernel in another language is held to."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

from palimpsests_script.script import MAX_FILE_DEPTH, load_scripts, run_script

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import gen_vectors  # noqa: E402

FILES = gen_vectors.files()
VECTORS: dict = {key: [] for key in gen_vectors.SPREAD}
for _text in FILES.values():
    _part = json.loads(_text)
    for _key in gen_vectors.SPREAD:
        VECTORS[_key] += _part.pop(_key, [])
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


def test_the_vectors_are_what_the_manifest_pins():
    pinned = (ROOT / "vectors" / "MANIFEST.sha256").read_text(encoding="utf-8")
    assert gen_vectors.manifest(FILES) == pinned, "run tools/gen_vectors.py and commit the manifest"
    assert all(len(text.encode("utf-8")) < 64_000 for text in FILES.values())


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
        '[{"a": 1, "a": 2}]',
        '[{"a": "\\ud800", "a": 1}]',
        "[1e301]",
        "[-1" + "0" * 301 + "]",
    ]:
        with pytest.raises(ValueError):
            load_scripts(text)
    # A whole number too large for 64 bits is read as every reader can hold it.
    assert load_scripts("[18446744073709551615, 18446744073709551616, -9223372036854775809, 1e300]") == [
        2**64 - 1,
        float(2**64),
        -float(2**63),
        1e300,
    ]
    assert [type(n) for n in load_scripts("[18446744073709551615, 18446744073709551616]")] == [int, float]
    assert load_scripts("[" * MAX_FILE_DEPTH + "]" * MAX_FILE_DEPTH)


def test_the_vector_files_pass_the_strict_reader():
    for text in FILES.values():
        assert load_scripts("[" + text + "]")


def test_the_reader_refuses_and_reads_what_the_vectors_say():
    for text in VECTORS["unreadable"]:
        with pytest.raises(ValueError):
            load_scripts(text)
    for text in VECTORS["readable"]:
        load_scripts(text)
