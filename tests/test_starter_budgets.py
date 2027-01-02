"""A run made to take several files has budgets that fit as many: it is not paused for no fault."""

from __future__ import annotations

import tomllib
from pathlib import Path

import pytest

from palimpsests_script import starter
from palimpsests_script.errors import ScriptError
from palimpsests_script.policy import MAX_OVER, parse_policy

TAKE_FILES = sorted(name for name, about in starter.profiles().items() if "things" in about.get("run", {}))


def budgets(policy: str) -> list[tuple[str, str, int, int]]:
    """A policy's budgets: whom each stops, what it counts, how many, in how long."""
    return [
        (rule.target, rule.budget, rule.over, rule.window_ms)
        for rule in parse_policy(tomllib.loads(policy)).stops
        if rule.budget
    ]


def test_there_are_profiles_that_take_files_and_each_has_budgets() -> None:
    assert TAKE_FILES == ["documents", "investigation", "pictures", "sound"]
    for name in TAKE_FILES:
        counted = {what for _, what, _, _ in budgets(starter.profiles()[name]["policy"])}
        assert counted == {"messages", "steps"}, name


@pytest.mark.parametrize("profile", TAKE_FILES)
def test_a_run_of_one_file_has_the_profiles_policy_as_it_is_written(profile: str) -> None:
    about = starter.profiles()[profile]
    turns = {kept["id"]: kept["told"].get("turns", 1) for kept in about["actor"]}
    assert starter.budgets_for(about["policy"], 1, turns) == about["policy"]


@pytest.mark.parametrize("profile", TAKE_FILES)
@pytest.mark.parametrize("files", [2, 30, 1000])
def test_a_run_of_several_files_may_do_for_each_what_it_may_do_for_one(profile: str, files: int) -> None:
    about = starter.profiles()[profile]
    turns = {kept["id"]: kept["told"].get("turns", 1) for kept in about["actor"]}
    was, fitted = budgets(about["policy"]), budgets(starter.budgets_for(about["policy"], files, turns))
    assert len(fitted) == len(was) == 3
    for (target, what, over, window), now in zip(was, fitted, strict=True):
        if what == "messages":
            each = max(count for actor, count in turns.items() if target in ("@all", actor))
            # All a run of so many files can rightly send is within it, and little more.
            assert now == (target, what, over + (files - 1) * each, window)
            assert files * each <= now[2] <= files * each + over
        else:
            # As many times as there are files, or the most a budget can be.
            assert now == (target, what, min(over * files, MAX_OVER), window)
    # Nothing of the policy but its budgets is another.
    plain = lambda policy: {**tomllib.loads(policy), "stop": None}  # noqa: E731
    assert plain(starter.budgets_for(about["policy"], files, turns)) == plain(about["policy"])


POLICY = """
version = 1

[[stop]]
when = { budget = "messages", over = 10, window_ms = 60000 }
target = "@all"
level = "pause"

[[stop]]
when = { budget = "messages", over = 10, window_ms = 1000 }
target = "quiet"
level = "pause"

[[stop]]
when = { budget = "searches", over = 5, window_ms = 60000 }
target = "quiet"
level = "pause"

[[stop]]
when = { signal = "alarm" }
target = "@all"
level = "stop"
"""


def test_an_actor_may_send_for_each_file_as_many_as_it_sends_for_one() -> None:
    fitted = starter.budgets_for(POLICY, 5, {"busy": 3, "quiet": 1})
    assert budgets(fitted) == [
        # Whoever sends most sets what all may send.
        ("@all", "messages", 10 + 4 * 3, 60000),
        ("quiet", "messages", 10 + 4 * 1, 1000),
        # What else is counted is left as it is: how much of it a file takes is not known here.
        ("quiet", "searches", 5, 60000),
    ]
    # Why a number is not the profile's is written beside it.
    assert "# The profile has 10, for a run of one file. This run is made to take 5" in fitted
    assert fitted.count("# The profile has") == 2
    # Two that are written alike are both fitted.
    twice = (
        POLICY
        + '\n[[stop]]\nwhen = { budget = "messages", over = 10, window_ms = 60000 }\ntarget = "@all"\nlevel = "stop"\n'
    )
    assert [over for _, what, over, _ in budgets(starter.budgets_for(twice, 5, {"busy": 3}))] == [22, 14, 5, 22]
    # A stop that is not a budget stays as it is.
    assert 'when = { signal = "alarm" }' in fitted
    # A run of very many files has the most a budget can be, and says so.
    most = starter.budgets_for(POLICY.replace('"searches"', '"steps"'), 1000, {"busy": 3, "quiet": 1})
    assert budgets(most)[2] == ("quiet", "steps", 5000, 60000)
    most = starter.budgets_for(
        POLICY.replace("over = 5,", "over = 5000,").replace('"searches"', '"steps"'), 1000, {"q": 1}
    )
    assert budgets(most)[2] == ("quiet", "steps", MAX_OVER, 60000)
    assert f"it is the most one can be, {MAX_OVER}" in most


@pytest.mark.parametrize(
    "written",
    [
        'when = {budget = "messages", over = 10, window_ms = 60000}\ntarget = "@all"',
        'target = "@all"\nwhen = { budget = "messages", over = 10, window_ms = 60000 }',
        'when = { budget = "steps", window_ms = 60000, over = 10 }\ntarget = "@all"',
        'when = { budget = "steps", over = 10, window_ms = 60000 } # ten\ntarget = "@all"',
        'when = { budget = "steps", over = 10, window_ms = 60000 }\n# all of them\ntarget = "@all"',
        'when = { budget = "steps", over = 1_0, window_ms = 60000 }\ntarget = "@all"',
        '  when = { budget = "steps", over = 10, window_ms = 60000 }\n  target = "@all"',
    ],
)
def test_a_budget_that_is_written_otherwise_is_not_left_as_it_is_without_a_word(written: str) -> None:
    policy = f'version = 1\n\n[[stop]]\n{written}\nlevel = "pause"\n'
    assert starter.budgets_for(policy, 1, {"a": 1}) == policy
    # It is a policy, with a budget in it: only not written as the profiles write one.
    assert len(budgets(policy)) == 1
    with pytest.raises(ScriptError, match="could be made to fit 3 files"):
        starter.budgets_for(policy, 3, {"a": 1, "b": 1})


@pytest.mark.parametrize("profile", TAKE_FILES)
def test_the_run_that_is_made_has_the_fitted_policy_and_is_packed_with_it(
    profile: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    about = starter.profiles()[profile]
    if profile == "investigation":
        # It needs a program of the kernel's to be found: one that says it is found is enough here.
        monkeypatch.setattr(starter.shutil, "which", lambda name, path=None: f"/bin/{name}")
    packed = starter.make(tmp_path / "many", profile, files=12)
    written = (packed.parent / "policy.toml").read_text(encoding="utf-8")
    assert [over for _, what, over, _ in budgets(written) if what == "steps"] == [
        12 * over for _, what, over, _ in budgets(about["policy"]) if what == "steps"
    ]
    assert [over for _, what, over, _ in budgets(written) if what == "messages"] == [20 + 11]
    one = starter.make(tmp_path / "one", profile)
    assert (one.parent / "policy.toml").read_text(encoding="utf-8") == about["policy"]
