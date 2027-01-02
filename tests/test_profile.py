"""The profile of events: that it is whole, and that it says what the kernel writes."""

from __future__ import annotations

import copy
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import check_profile  # noqa: E402
import gen_vectors  # noqa: E402
from palimpsests_script import journal  # noqa: E402
from palimpsests_script.kernel import MODEL_CHECKS, ActorState  # noqa: E402
from palimpsests_script.model import ActorClass, OnStop  # noqa: E402
from palimpsests_script.policy import StopLevel  # noqa: E402

PROFILE = check_profile.read_profile()
EVENTS = [event for script in gen_vectors.build()["scripts"] for event in script["expect"]["events"]]


def test_the_profile_names_itself_and_is_whole() -> None:
    assert check_profile.name(PROFILE) == "pscript-events/2-dev"
    assert check_profile.whole(PROFILE) == []
    assert set(PROFILE) == {"profile", "version", "fixed", "status", "body", "types", "sets", "events"}
    assert check_profile.name(PROFILE) in PROFILE["body"]


def test_the_profile_has_the_events_and_the_sets_the_kernel_has() -> None:
    named = {value for name, value in vars(journal).items() if name.isupper() and isinstance(value, str)}
    assert set(PROFILE["events"]) == named
    sets = {"class": ActorClass, "on_stop": OnStop, "level": StopLevel, "state": ActorState}
    assert {name: sorted(values) for name, values in PROFILE["sets"].items()} == {
        "checked": sorted(MODEL_CHECKS),
        **{name: sorted(one.value for one in values) for name, values in sets.items()},
    }


def test_every_event_of_the_vectors_follows_it_and_it_has_nothing_they_do_not_show() -> None:
    assert len(EVENTS) > 1000
    assert check_profile.against(PROFILE, EVENTS) == []


def test_what_does_not_follow_it_is_told() -> None:
    kind, fields = check_profile.of_vector(next(event for event in EVENTS if event["kind"] == "actor_started"))
    assert check_profile.follows(PROFILE, kind, fields) is None

    def changed(field: str, value: object = ...) -> str | None:
        other = dict(fields)
        if value is ...:
            del other[field]
        else:
            other[field] = value
        return check_profile.follows(PROFILE, kind, other)

    for field, value, why in [
        ("actor", 7, "'actor' is not text"),
        ("actor", None, "'actor' is not text"),
        ("class", "model", "'class' is not set:class"),
        ("class", ["tool"], "'class' is not set:class"),
        ("fallback", False, "'fallback' is not text?"),
        ("manifest", "0" * 63, "'manifest' is not digest"),
        ("manifest", "A" * 64, "'manifest' is not digest"),
        ("manifest", "0" * 64 + "\n", "'manifest' is not digest"),
        ("on_stop", "pause", "'on_stop' is not set:on_stop"),
        ("reads_untrusted", 0, "'reads_untrusted' is not bool"),
        ("more", 1, "no field 'more'"),
    ]:
        assert why in (changed(field, value) or ""), (field, value)
    assert "'actor' is not there" in (changed("actor") or "")
    assert "no event" in (check_profile.follows(PROFILE, "actor_begun", fields) or "")
    assert "no event" in (check_profile.follows(PROFILE, ["actor_started"], fields) or "")
    read = {"actor": "a", "age_ns": None, "area": "n", "key": "k", "labels": [], "present": False}
    assert check_profile.follows(PROFILE, "board_read", read) is None
    for field, value in [("age_ns", 1.5), ("age_ns", True), ("age_ns", "1"), ("labels", ["a", 1]), ("labels", "a")]:
        assert check_profile.follows(PROFILE, "board_read", {**read, field: value}) is not None, field
    # A type the profile does not have is nothing a value can be.
    assert not check_profile.is_a("x", "word", PROFILE["sets"])
    assert not check_profile.is_a("x", "set:words", PROFILE["sets"])


def test_a_profile_that_is_not_whole_or_says_more_than_is_shown_is_told() -> None:
    def wrong(change) -> list[str]:
        profile = copy.deepcopy(PROFILE)
        change(profile["events"])
        return check_profile.against(profile, EVENTS)

    assert any("no vector shows 'more'" in line for line in wrong(lambda e: e["signal"]["fields"].update(more="text")))
    assert any("no vector shows 'more'" in line for line in wrong(lambda e: e["signal"].update(may={"more": "text"})))
    assert any("of no type" in line for line in wrong(lambda e: e["signal"]["fields"].update(actor="word")))
    assert any("of no type" in line for line in wrong(lambda e: e["signal"]["fields"].update(actor="set:words")))
    assert any("has 'says' and 'fields'" in line for line in wrong(lambda e: e["signal"].pop("says")))
    assert any("has 'says' and 'fields'" in line for line in wrong(lambda e: e["signal"].update(note="x")))
    assert any("both needed and left" in line for line in wrong(lambda e: e["signal"].update(may={"actor": "text"})))
    assert any("no event 'signal'" in line for line in wrong(lambda e: e.pop("signal")))


def test_the_command_reads_the_vectors_and_says_what_it_found(
    capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(gen_vectors, "read_vectors", gen_vectors.build)
    assert check_profile.main() == 0
    assert (
        f"pscript-events/2-dev: {len(EVENTS)} event(s) of the vectors read, 0 thing(s) wrong" in capsys.readouterr().out
    )
    monkeypatch.setattr(check_profile, "read_profile", lambda: {**PROFILE, "events": {}})
    assert check_profile.main() == 1
    assert "the profile has no event 'policy_loaded'" in capsys.readouterr().out


def test_version_1_is_kept_as_it_was_fixed_and_version_2_only_adds_to_it() -> None:
    import hashlib

    fixed_file = ROOT / "profile" / "pscript-events-1.json"
    assert hashlib.sha256(fixed_file.read_bytes()).hexdigest() == (
        "3ff085adfe57f6abffce6e40a62f1bffd519c608a2bc13b5cb40b06515ed9ce1"
    )
    fixed = check_profile.read_profile(fixed_file)
    assert check_profile.name(fixed) == "pscript-events/1"
    assert "fixed" not in fixed and PROFILE["fixed"] is False
    assert check_profile.whole(fixed) == []
    # What version 1 says of an event, version 2 says too: it has more events, and more that an event may say.
    assert set(fixed["types"]) == set(PROFILE["types"])
    for name, values in fixed["sets"].items():
        assert set(values) <= set(PROFILE["sets"][name]), name
    for kind, event in fixed["events"].items():
        now = PROFILE["events"][kind]
        assert event["fields"] == now["fields"], kind
        assert event.get("may", {}).items() <= now.get("may", {}).items(), kind
    assert set(PROFILE["events"]) - set(fixed["events"]) == {
        "thing_kept",
        "thing_given",
        "thing_dropped",
        "thing_entered",
        "thing_left",
        "search_asked",
        "search_answered",
        "search_failed",
        "query_asked",
        "query_answered",
        "query_failed",
        "file_out_held",
        "file_out_released",
        "file_out_rejected",
        "message_vouched",
        "file_out_vouched",
        "model_named",
    }
