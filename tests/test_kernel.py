from __future__ import annotations

import contextlib
import copy

import pytest

from conftest import ACTORS, POLICY, BrokenJournal, build
from palimpsests_script import (
    ActorNotRunning,
    ActorState,
    JournalUnavailable,
    Message,
    PolicyDenied,
    PolicyError,
    ScriptError,
    StopLatched,
    StopLevel,
    SystemState,
)
from palimpsests_script import journal as j

TASK = Message("planner", "worker", "task/1", {"text": "go"})
REPORT = Message("worker", "planner", "report/1", {"text": "done"})


def test_start_records_policy_and_actors(started):
    kernel, journal = started
    assert journal.kinds()[0] == j.POLICY_LOADED
    assert journal.events[0].fields["digest"] == kernel.policy.digest()
    assert journal.kinds().count(j.ACTOR_STARTED) == len(ACTORS)
    assert kernel.system is SystemState.RUNNING


def test_start_refuses_a_policy_that_fails_the_check():
    policy = copy.deepcopy(POLICY)
    policy["stop"] = [policy["stop"][1]]  # drop the budget that bounds the planner/worker loop
    kernel, _ = build(policy)
    with pytest.raises(PolicyError, match="loop"):
        kernel.start()


def test_calls_before_start_are_refused():
    kernel, _ = build()
    with pytest.raises(ScriptError):
        kernel.send(TASK)


def test_allowed_message_is_recorded_then_delivered(started):
    kernel, journal = started
    assert kernel.send(TASK) is None
    event = journal.events[-1]
    assert event.kind == j.MESSAGE and event.fields["digest"] == TASK.digest()
    assert kernel.recv("worker").body == {"text": "go"}
    assert kernel.recv("worker") is None


def test_anything_not_allowed_is_denied_and_recorded(started):
    kernel, journal = started
    with pytest.raises(PolicyDenied):
        kernel.send(Message("worker", "reader", "task/1", {"text": "x"}))
    assert journal.events[-1].kind == j.DENIED
    with pytest.raises(PolicyDenied):
        kernel.send(Message("planner", "nobody", "task/1", {"text": "x"}))
    with pytest.raises(PolicyDenied):
        kernel.tool_call("planner", "search", {})
    with pytest.raises(PolicyDenied):
        kernel.board_patch("worker", "notes", {"k": 1})
    with pytest.raises(PolicyDenied):
        kernel.board_read("reader", "notes", "k")
    with pytest.raises(PolicyDenied):
        kernel.recv("ghost")
    assert journal.events[-1].fields["reason"] == "unknown actor"


def test_a_body_that_does_not_match_its_schema_is_denied(started):
    kernel, journal = started
    with pytest.raises(PolicyDenied, match="body rejected"):
        kernel.send(Message("planner", "worker", "task/1", {"text": 5}))
    assert kernel.recv("worker") is None
    assert journal.events[-1].kind == j.DENIED


def test_untrusted_labels_follow_the_data_and_block_tools(started):
    kernel, journal = started
    assert kernel.tool_call("worker", "add", {"a": 1}) >= 0
    kernel.board_patch("reader", "notes", {"page": "from outside"})
    assert kernel.board_read("worker", "notes", "page")[0] == "from outside"
    with pytest.raises(PolicyDenied, match="untrusted"):
        kernel.tool_call("worker", "add", {"a": 2})
    # The label travels on with whatever the worker sends next.
    kernel.send(REPORT)
    assert journal.events[-1].fields["labels"] == ["untrusted:reader"]
    kernel.recv("planner")
    kernel.send(TASK)
    assert journal.events[-1].fields["labels"] == ["untrusted:reader"]


def test_latest_area_reports_the_age_of_its_value(started):
    kernel, _ = started
    assert kernel.board_read("reflex", "setpoint") is None
    kernel.board_patch("planner", "setpoint", {"value": 500})
    value, age = kernel.board_read("reflex", "setpoint")
    assert value == 500 and age > 0
    with pytest.raises(PolicyDenied):
        kernel.board_patch("planner", "setpoint", {"other": 1})


def test_board_key_is_removed_with_none(started):
    kernel, journal = started
    kernel.board_patch("reader", "notes", {"a": 1})
    kernel.board_patch("reader", "notes", {"a": None})
    assert kernel.board_read("planner", "notes", "a") is None
    # Presence and absence carry information too, so the reader is labelled either way.
    read = journal.events[-1]
    assert read.fields["present"] is False and read.fields["labels"] == ["untrusted:reader"]
    kernel.send(TASK)
    assert journal.events[-1].fields["labels"] == ["untrusted:reader"]


def test_only_the_kernel_stops_and_a_refusal_is_recorded(started):
    kernel, journal = started
    assert kernel.request_stop("worker", "planner", StopLevel.PAUSE, "no") is False
    assert journal.kinds()[-2:] == [j.STOP_REQUEST, j.STOP_REFUSED]
    assert kernel.states["planner"] is ActorState.RUNNING

    assert kernel.request_stop("planner", "worker", StopLevel.PAUSE, "why") is True
    assert journal.kinds()[-2:] == [j.STOP_REQUEST, j.STOP_EFFECT]
    assert kernel.states["worker"] is ActorState.PAUSED
    with pytest.raises(ActorNotRunning):
        kernel.send(REPORT)

    kernel.operator_resume("op-1", "worker")
    assert kernel.states["worker"] is ActorState.RUNNING


def test_a_level_the_policy_does_not_grant_is_refused(started):
    kernel, _ = started
    assert kernel.request_stop("planner", "worker", StopLevel.EMERGENCY, "x") is False


def test_message_budget_pauses_the_actor(started):
    kernel, journal = started
    for _ in range(3):
        kernel.send(REPORT)
    with pytest.raises(ActorNotRunning, match="budget"):
        kernel.send(REPORT)  # the fourth attempt is refused, not delivered
    assert kernel.states["worker"] is ActorState.PAUSED
    assert journal.events[-1].fields["cause"] == "budget:messages"
    assert journal.kinds().count(j.MESSAGE) == 3


def test_signal_switches_a_reactive_actor_to_its_fallback(started):
    kernel, journal = started
    kernel.signal("reflex", "divergence", "drift")
    assert kernel.states["reflex"] is ActorState.SWITCHED
    assert journal.events[-1].fields["to"] == "reflex-safe"
    assert kernel.states["reflex-safe"] is ActorState.RUNNING


def test_operator_can_stop_everything_but_the_fallback(started):
    kernel, _ = started
    kernel.operator_stop("op-1", "@all", StopLevel.STOP)
    assert kernel.states["reflex-safe"] is ActorState.RUNNING
    assert all(s is ActorState.STOPPED for a, s in kernel.states.items() if a != "reflex-safe")
    kernel.operator_resume("op-1", "@all")  # stopped actors do not resume
    assert kernel.states["planner"] is ActorState.STOPPED


def test_emergency_kills_and_a_killed_actor_stays_killed(started):
    kernel, journal = started
    kernel.operator_stop("op-1", "worker", StopLevel.EMERGENCY)
    kernel.operator_stop("op-1", "worker", StopLevel.PAUSE)
    assert kernel.states["worker"] is ActorState.KILLED
    assert journal.events[-1].fields["reason"] == "target is already killed"
    kernel.operator_stop("op-1", "reflex-safe", StopLevel.EMERGENCY)
    assert kernel.states["reflex-safe"] is ActorState.RUNNING
    assert journal.events[-1].kind == j.STOP_REFUSED
    with pytest.raises(ScriptError):
        kernel.operator_stop("op-1", "nobody", StopLevel.PAUSE)


def test_held_message_waits_for_the_operator():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["message"][0]["hold"] = True
    kernel, journal = build(policy)
    kernel.start()

    hold = kernel.send(TASK)
    assert hold is not None and kernel.recv("worker") is None
    kernel.approve(hold, "op-1")
    assert kernel.recv("worker").body == {"text": "go"}

    hold = kernel.send(TASK)
    kernel.reject(hold, "op-1")
    assert kernel.recv("worker") is None

    hold = kernel.send(TASK)
    kernel.replace(hold, "op-1", {"text": "do this instead"})
    assert kernel.recv("worker").body == {"text": "do this instead"}
    replaced = journal.events[-2]
    assert replaced.kind == j.MESSAGE_REPLACED and replaced.fields["was"] != replaced.fields["now"]
    with pytest.raises(ScriptError):
        kernel.approve(hold, "op-1")


def test_record_comes_before_effect_and_a_failed_record_stops_service():
    journal = BrokenJournal()
    kernel, _ = build(journal=journal)
    kernel.start()
    journal.broken = True

    with pytest.raises(JournalUnavailable):
        kernel.send(TASK)
    assert kernel.system is SystemState.JOURNAL_DOWN
    assert kernel.states["planner"] is ActorState.PAUSED
    assert kernel.states["reflex"] is ActorState.SWITCHED  # its safe state, not a freeze
    assert kernel.states["reflex-safe"] is ActorState.RUNNING
    with pytest.raises(JournalUnavailable):
        kernel.recv("worker")

    with pytest.raises(JournalUnavailable):
        kernel.recover_journal("op-1")
    journal.broken = False
    kernel.recover_journal("op-1")
    assert kernel.system is SystemState.RUNNING
    assert journal.kinds()[-1] == j.JOURNAL_RECOVERED
    # What the outage did to each actor is on the record once the journal is back.
    moved = {e.fields["actor"]: e.fields["state"] for e in journal.events if e.fields.get("cause") == "journal_down"}
    assert moved == {"planner": "paused", "worker": "paused", "reader": "paused", "reflex": "switched"}
    kernel.recover_journal("op-1")  # nothing to recover; no second record
    assert journal.kinds().count(j.JOURNAL_RECOVERED) == 1
    kernel.operator_resume("op-1", "@all")
    assert kernel.states["reflex"] is ActorState.RUNNING


def test_full_stop_latches_and_reset_does_not_start(started):
    kernel, journal = started
    kernel.full_stop("op-1", "hotkey")
    assert kernel.system is SystemState.FULL_STOP
    assert journal.events[-1].kind == j.FULL_STOP
    assert set(journal.events[-1].fields["safe"]) == set(kernel.actors) - {"reflex-safe"}
    assert journal.events[-1].fields["left_running"] == ["reflex-safe"]
    assert kernel.states["reflex"] is ActorState.SWITCHED
    with pytest.raises(StopLatched):
        kernel.send(TASK)
    with pytest.raises(StopLatched):
        kernel.start()

    kernel.reset_full_stop("op-1")
    assert kernel.system is SystemState.READY
    with pytest.raises(ScriptError):
        kernel.send(TASK)  # reset permits a start; it is not one
    with pytest.raises(ScriptError):
        kernel.reset_full_stop("op-1")  # nothing to reset
    kernel.start()
    assert journal.events[-len(ACTORS) - 1].fields["run"] == 2


def test_full_stop_works_with_the_journal_down_and_is_recorded_later():
    journal = BrokenJournal()
    kernel, _ = build(journal=journal)
    kernel.start()
    journal.broken = True

    kernel.full_stop("op-1")
    assert kernel.watchdog.latched and len(kernel.watchdog.pending) == 1
    with pytest.raises(JournalUnavailable):
        kernel.reset_full_stop("op-1")
    assert kernel.watchdog.latched  # the reset is recorded first, or it does not happen

    journal.broken = False
    kernel.reset_full_stop("op-1")
    kernel.start()
    assert j.FULL_STOP in journal.kinds()
    assert not kernel.watchdog.pending


def test_same_calls_and_clock_write_the_same_journal():
    def run():
        kernel, journal = build()
        kernel.start()
        kernel.send(TASK)
        kernel.recv("worker")
        kernel.tool_call("worker", "search", {"q": 1})
        kernel.board_patch("reader", "notes", {"p": "x"})
        kernel.request_stop("planner", "worker", StopLevel.STOP, "end")
        return [e.as_dict() for e in journal.events]

    assert run() == run()


# ---- cases from independent review 0001 ----------------------------------


def test_a_signal_needs_a_rule_and_a_clean_sender(started):
    kernel, journal = started
    with pytest.raises(PolicyDenied):
        kernel.signal("reader", "divergence")
    assert kernel.states["reflex"] is ActorState.RUNNING
    kernel.signal("worker", "note", "fyi")  # allowed, and stops nobody
    assert journal.events[-1].kind == j.SIGNAL


def test_a_tainted_actor_cannot_have_others_stopped(started):
    kernel, journal = started
    kernel.board_patch("reader", "notes", {"p": "x"})
    kernel.board_read("planner", "notes", "p")
    assert kernel.request_stop("planner", "worker", StopLevel.PAUSE, "x") is False
    assert journal.events[-1].fields["reason"] == "requester holds untrusted data"


def test_a_weaker_stop_never_loosens_a_stronger_one(started):
    kernel, _ = started
    kernel.operator_stop("op-1", "worker", StopLevel.STOP)
    assert kernel.request_stop("planner", "worker", StopLevel.PAUSE, "x") is False
    kernel.operator_resume("op-1", "worker")
    assert kernel.states["worker"] is ActorState.STOPPED

    kernel.signal("reflex", "divergence")
    kernel.operator_stop("op-1", "reflex", StopLevel.PAUSE)
    assert kernel.states["reflex"] is ActorState.SWITCHED


def test_a_stop_through_the_watchdog_alone_ends_the_run(started):
    kernel, journal = started
    kernel.send(TASK)
    kernel.watchdog.full_stop("op-1", "button")
    kernel.watchdog.reset()
    with pytest.raises(StopLatched):
        kernel.operator_resume("op-1", "@all")
    with pytest.raises(StopLatched):
        kernel.send(TASK)
    kernel.start()  # a new run: the stop is recorded, nothing is carried over
    assert j.FULL_STOP in journal.kinds()
    assert kernel.recv("worker") is None


def test_data_crosses_the_kernel_by_value():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["message"][0]["hold"] = True
    policy["schema"]["task/1"] = {"text": "str", "steps": "list"}
    kernel, _ = build(policy)
    kernel.start()

    body = {"text": "go", "steps": [1]}
    hold = kernel.send(Message("planner", "worker", "task/1", body))
    body["text"] = "something else"
    body["steps"].append(2)
    kernel.approve(hold, "op-1")
    assert kernel.recv("worker").body == {"text": "go", "steps": [1]}

    value = [1, 2]
    kernel.board_patch("planner", "setpoint", {"value": value})
    value.append(3)
    got, _ = kernel.board_read("reflex", "setpoint")
    got.append(4)
    assert kernel.board_read("reflex", "setpoint")[0] == [1, 2]


def test_what_is_not_plain_data_is_denied_and_recorded(started):
    kernel, journal = started
    for attempt in (
        lambda: kernel.send(Message("planner", "worker", "task/1", {"text": object()})),
        lambda: kernel.send(Message("planner", "worker", "task/1", ["text"])),
        lambda: kernel.board_patch("reader", "notes", {"k": {1, 2}}),
        lambda: kernel.tool_call("worker", "search", {"q": float("nan")}),
        lambda: kernel.tool_call("worker", "search", {"q": 0.5}),
        lambda: kernel.tool_call("worker", "search", {"q": 2**63}),
        lambda: kernel.send(Message("planner", "worker", "task/1", {"text": "\ud800"})),
        lambda: kernel.board_patch("reader", "notes", {"k": "\ud800"}),
        lambda: kernel.board_patch("reader", "notes", ["k"]),
    ):
        with pytest.raises(PolicyDenied, match="rejected"):
            attempt()
        assert journal.events[-1].kind == j.DENIED


def test_a_run_starts_once_and_starts_clean(started):
    kernel, _ = started
    with pytest.raises(ScriptError, match="cannot start"):
        kernel.start()
    kernel.operator_stop("op-1", "planner", StopLevel.EMERGENCY)
    with pytest.raises(ScriptError):
        kernel.start()
    assert kernel.states["planner"] is ActorState.KILLED


def test_a_start_that_cannot_be_recorded_starts_nothing():
    class FailsOnThird(BrokenJournal):
        def append(self, ts_ns, kind, fields):
            self.broken = self.broken or len(self.events) == 2
            return super().append(ts_ns, kind, fields)

    journal = FailsOnThird()
    kernel, _ = build(journal=journal)
    with pytest.raises(JournalUnavailable):
        kernel.start()
    assert kernel.system is SystemState.READY and kernel.states == {}
    with pytest.raises(ScriptError):
        kernel.recv("reader")
    journal.broken = False
    journal.events.append(journal.events[-1])  # move past the failing position
    kernel.start()
    assert set(kernel.states) == set(kernel.actors)


def test_a_full_stop_does_not_revive_or_loosen_anything(started):
    kernel, _journal = started
    kernel.operator_stop("op-1", "worker", StopLevel.EMERGENCY)
    kernel.operator_stop("op-1", "planner", StopLevel.STOP)
    kernel.full_stop("op-1")
    assert kernel.states["worker"] is ActorState.KILLED
    assert kernel.states["planner"] is ActorState.STOPPED
    assert kernel.states["reader"] is ActorState.PAUSED


def test_a_stop_that_could_not_be_recorded_is_applied_on_recovery():
    policy = copy.deepcopy(POLICY)
    policy["stop"][0]["level"] = "emergency"

    class FailsOnStop(BrokenJournal):
        fail_stops = True

        def append(self, ts_ns, kind, fields):
            self.broken = self.broken or (self.fail_stops and kind == j.STOP_EFFECT)
            return super().append(ts_ns, kind, fields)

    journal = FailsOnStop()
    kernel, _ = build(policy, journal=journal)
    kernel.start()
    for _ in range(3):
        kernel.send(REPORT)
    with pytest.raises(JournalUnavailable):
        kernel.send(REPORT)
    assert kernel.states["worker"] is ActorState.PAUSED  # safe state while the journal is down
    assert journal.kinds().count(j.MESSAGE) == 3  # the refused attempt left nothing behind

    journal.broken = journal.fail_stops = False
    kernel.recover_journal("op-1")
    assert kernel.states["worker"] is ActorState.KILLED
    assert journal.events[-1].fields["cause"] == "budget:messages"


def test_delivery_is_on_the_record(started):
    kernel, journal = started
    kernel.send(TASK)
    kernel.recv("worker")
    event = journal.events[-1]
    assert event.kind == j.DELIVERED and event.fields["digest"] == TASK.digest()


def test_a_tool_result_is_outside_data_unless_the_rule_says_otherwise(started):
    kernel, journal = started
    call = kernel.tool_call("worker", "add", {"a": 1, "b": 2})
    with pytest.raises(PolicyDenied):
        kernel.tool_result("planner", call, 3)  # not its call
    kernel.tool_result("worker", call, 3)
    with pytest.raises(PolicyDenied):
        kernel.tool_result("worker", call, 3)  # already closed
    with pytest.raises(PolicyDenied):
        kernel.tool_result("worker", 99, object())

    call = kernel.tool_call("worker", "search", {"q": "x"})  # still clean after a trusted tool
    assert journal.events[-1].fields["labels"] == ["untrusted:tool:search"]
    # Labelled from the moment the call is authorised, whether or not a result is ever reported.
    with pytest.raises(PolicyDenied, match="untrusted"):
        kernel.tool_call("worker", "add", {"a": 1, "b": 2})
    with pytest.raises(PolicyDenied, match="rejected"):
        kernel.tool_result("worker", call, object())
    kernel.tool_result("worker", call, ["a page"])
    assert journal.events[-1].fields["labels"] == ["untrusted:tool:search"]


def test_denials_and_held_messages_count_against_budgets():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["message"][1]["hold"] = True
    policy["stop"].append(
        {"when": {"budget": "denials", "over": 2, "window_ms": 60000}, "target": "@all", "level": "stop"}
    )
    kernel, _ = build(policy)
    kernel.start()

    for _ in range(3):
        with pytest.raises(PolicyDenied):
            kernel.tool_call("reader", "search", {})
    assert kernel.states["reader"] is ActorState.STOPPED
    assert kernel.states["planner"] is ActorState.RUNNING  # a budget on @all bounds each actor by itself

    for _ in range(3):
        kernel.send(REPORT)  # held, yet counted
    with pytest.raises(ActorNotRunning):
        kernel.send(REPORT)


def test_messages_do_not_reach_an_actor_that_is_stopped(started):
    kernel, _journal = started
    kernel.operator_stop("op-1", "worker", StopLevel.STOP)
    with pytest.raises(PolicyDenied, match="receiver is stopped"):
        kernel.send(TASK)


def test_a_held_message_for_a_stopped_receiver_is_dropped_on_the_record():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["message"][0]["hold"] = True
    kernel, journal = build(policy)
    kernel.start()
    hold = kernel.send(TASK)
    kernel.operator_stop("op-1", "worker", StopLevel.STOP)
    with pytest.raises(ScriptError, match="dropped"):
        kernel.approve(hold, "op-1")
    assert journal.events[-1].kind == j.MESSAGE_REJECTED
    with pytest.raises(ScriptError):
        kernel.reject(hold, "op-1")


def test_replacing_with_a_bad_body_is_denied_on_the_record():
    policy = copy.deepcopy(POLICY)
    policy["allow"]["message"][0]["hold"] = True
    kernel, journal = build(policy)
    kernel.start()
    hold = kernel.send(TASK)
    with pytest.raises(PolicyDenied):
        kernel.replace(hold, "op-1", {"text": 5})
    assert journal.events[-1].fields["actor"] == "operator:op-1"
    kernel.approve(hold, "op-1")  # the held message is still there


def test_two_actors_cannot_share_a_name():
    with pytest.raises(ScriptError, match="two actors"):
        build(actors=[*ACTORS, ACTORS[0]])


# ---- cases from independent review 0002 ----------------------------------


def test_names_that_cannot_go_into_a_record_are_denied_not_fatal(started):
    kernel, journal = started
    nested: list = []
    for _ in range(100_000):
        nested = [nested]
    for attempt in (
        lambda: kernel.recv(b"nobody"),
        lambda: kernel.board_read("reader", b"x"),
        lambda: kernel.board_read("planner", "notes", "\ud800"),
        lambda: kernel.board_patch("reader", ["notes"], {"k": 1}),
        lambda: kernel.tool_call("worker", "x" * 5000, {}),
        lambda: kernel.signal("worker", "note", 5),
        lambda: kernel.request_stop("planner", "worker", StopLevel.PAUSE, None),
        lambda: kernel.request_stop("planner", "worker", "pause", "x"),
        lambda: kernel.send(Message("planner", ["worker"], "task/1", {"text": "x"})),
        lambda: kernel.send(Message("planner", "worker", "task/1", {"text": "x"}, frozenset({1}))),
        lambda: kernel.send(Message("planner", "worker", "task/1", {"text": "x"}, 7)),
        lambda: kernel.board_patch("reader", "notes", {"k": nested}),
        lambda: kernel.tool_result("worker", "0", 1),
    ):
        with pytest.raises(PolicyDenied):
            attempt()
        assert journal.events[-1].kind == j.DENIED
    assert kernel.system is SystemState.RUNNING
    with pytest.raises(ScriptError):
        kernel.operator_stop(b"op", "worker", StopLevel.PAUSE)
    with pytest.raises(ScriptError):
        kernel.approve("0", "op-1")


def test_every_decided_stop_survives_a_journal_failure():
    class FailsOnStop(BrokenJournal):
        fail_stops = True

        def append(self, ts_ns, kind, fields):
            self.broken = self.broken or (self.fail_stops and kind == j.STOP_EFFECT)
            return super().append(ts_ns, kind, fields)

    journal = FailsOnStop()
    kernel, _ = build(journal=journal)
    kernel.start()
    with pytest.raises(JournalUnavailable):
        kernel.operator_stop("op-1", "@all", StopLevel.EMERGENCY)
    journal.broken = journal.fail_stops = False
    kernel.recover_journal("op-1")
    kernel.operator_resume("op-1", "@all")
    assert all(kernel.states[a] is ActorState.KILLED for a in ("planner", "worker", "reader", "reflex"))


def test_the_policy_digest_covers_the_rules_enforced():
    import dataclasses

    from palimpsests_script import parse_policy
    from palimpsests_script.policy import ToolRule

    policy = parse_policy(POLICY)
    wider = dataclasses.replace(policy, tools=(*policy.tools, ToolRule(frozenset({"planner"}), "shell", False)))
    assert wider.digest() != policy.digest()


def test_refused_requests_and_idle_calls_are_bounded():
    policy = copy.deepcopy(POLICY)
    policy["stop"] += [
        {"when": {"budget": "denials", "over": 2, "window_ms": 60000}, "target": "@all", "level": "pause"},
        {"when": {"budget": "signals", "over": 2, "window_ms": 60000}, "target": "worker", "level": "pause"},
        {"when": {"budget": "board_reads", "over": 2, "window_ms": 60000}, "target": "planner", "level": "pause"},
    ]
    kernel, _ = build(policy)
    kernel.start()
    for _ in range(3):
        kernel.request_stop("reflex", "planner", StopLevel.PAUSE, "x")
    assert kernel.states["reflex"] is ActorState.PAUSED  # refusals count as denials
    kernel.signal("worker", "note")
    kernel.signal("worker", "note")
    with pytest.raises(ActorNotRunning):
        kernel.signal("worker", "note")
    kernel.board_read("planner", "notes", "a")
    kernel.board_read("planner", "notes", "a")
    with pytest.raises(ActorNotRunning):
        kernel.board_read("planner", "notes", "a")


def test_a_resumed_actor_starts_its_budgets_afresh(started):
    kernel, _ = started
    for _ in range(3):
        kernel.send(REPORT)
    with pytest.raises(ActorNotRunning):
        kernel.send(REPORT)
    kernel.operator_resume("op-1", "worker")
    kernel.send(REPORT)
    assert kernel.states["worker"] is ActorState.RUNNING


def test_a_failed_journal_can_be_replaced(tmp_path, monkeypatch):
    from palimpsests_script import FileJournal

    path = tmp_path / "run.jsonl"
    kernel, _ = build(journal=FileJournal(path))
    kernel.start()

    def fails(fd):
        raise OSError("io error")

    monkeypatch.setattr("os.fsync", fails)
    with pytest.raises(JournalUnavailable):
        kernel.send(TASK)
    monkeypatch.undo()
    with pytest.raises(JournalUnavailable):
        kernel.recover_journal("op-1")  # the old journal object stays broken
    kernel.recover_journal("op-1", FileJournal(path))
    assert kernel.system is SystemState.RUNNING

    kernel.full_stop("op-1")
    kernel.reset_full_stop("op-1", FileJournal(path))
    assert kernel.system is SystemState.READY


def test_an_operator_actor_is_not_stopped_by_rules_or_all():
    from conftest import actor

    actors = [*ACTORS, actor("human", "operator")]
    kernel, journal = build(actors=actors)
    kernel.start()
    kernel.operator_stop("op-1", "@all", StopLevel.STOP)
    assert kernel.states["human"] is ActorState.RUNNING
    kernel.operator_stop("op-1", "human", StopLevel.STOP)
    assert kernel.states["human"] is ActorState.RUNNING and journal.events[-1].kind == j.STOP_REFUSED


def test_what_cannot_name_a_call_or_a_hold_is_not_taken_for_one(started):
    kernel, journal = started
    kernel.tool_call("worker", "add", {"a": 1})
    kernel.tool_call("worker", "add", {"a": 1})
    for bad in (True, 1.0, -1, 2**63, "1", None):
        with pytest.raises(PolicyDenied):
            kernel.tool_result("worker", bad, 1)
        assert journal.events[-1].fields["call"] is None
    with pytest.raises(PolicyDenied):
        kernel.tool_result("worker", 7, 1)
    assert journal.events[-1].fields["call"] == 7
    for bad in (True, False, 0.0, "0", None):
        with pytest.raises(ScriptError):
            kernel.approve(bad, "op")
        with pytest.raises(ScriptError):
            kernel.reject(bad, "op")


def test_a_full_stop_is_not_refused_over_a_name_that_cannot_be_recorded(started):
    kernel, journal = started
    kernel.full_stop("\ud800", 7)
    assert kernel.watchdog.latched
    assert journal.events[-1].fields["operator"] == "(not text)"
    assert journal.events[-1].fields["via"] == "(not text)"
    with pytest.raises(ScriptError):
        kernel.recover_journal(5)


def test_labels_and_tables_must_be_what_they_are_called(started):
    kernel, journal = started
    with pytest.raises(PolicyDenied):
        kernel.send(Message("planner", "worker", "task/1", {"text": "x"}, "ab"))
    assert journal.events[-1].fields["reason"] == "labels are not a set of text"
    with pytest.raises(PolicyDenied):
        kernel.board_patch("reader", "notes", [("k", 1)])
    assert journal.events[-1].fields["reason"] == "patch rejected: not plain data"
    with pytest.raises(PolicyDenied):
        kernel.tool_call("worker", "add", [("a", 1)])
    assert journal.events[-1].fields["reason"] == "arguments rejected: not plain data"


def test_a_clock_out_of_range_is_brought_into_it():
    reading = [-5]
    kernel, _ = build()
    kernel._clock = lambda: reading[0]
    assert kernel._now() == 0
    reading[0] = 2**70
    assert kernel._now() == 2**63 - 1


def test_a_table_with_a_key_that_is_not_text_is_not_plain_data(started):
    kernel, journal = started
    with pytest.raises(PolicyDenied):
        kernel.board_patch("reader", "notes", {1: "x", "1": "y"})
    assert journal.events[-1].fields["reason"] == "patch rejected: not plain data"
    with pytest.raises(PolicyDenied):
        kernel.tool_call("worker", "add", {"a": [{None: 1}]})
    with pytest.raises(PolicyDenied):
        kernel.send(Message("planner", "worker", "task/1", {"text": "x", True: 1}))
    deep: object = {}
    for _ in range(200):
        deep = [deep]
    with pytest.raises(PolicyDenied):
        kernel.tool_result("worker", kernel.tool_call("worker", "add", {}), deep)


def test_only_what_a_rule_can_act_on_is_counted_and_only_as_long_as_it_looks_back():
    year = 366 * 24 * 3600 * 1000
    stops = [
        {"when": {"budget": "steps", "over": 5, "window_ms": 10}, "target": "planner", "level": "pause"},
        {"when": {"budget": "steps", "over": 10**6, "window_ms": year}, "target": "worker", "level": "pause"},
        {"when": {"budget": "tool_calls", "over": 3, "window_ms": year}, "target": "@all", "level": "pause"},
    ]
    kernel, _ = build({**POLICY, "stop": [*stops, *POLICY["stop"]]})
    kernel.start()
    fallback = next(a for a, m in kernel.actors.items() if m.cls.value == "fallback")
    for _ in range(300):
        kernel._clock.now += 5_000_000  # one round every five milliseconds: two in the planner's window
        for actor_id in ("planner", "worker", "reader", fallback):
            kernel.step(actor_id)
    held = {key: len(events) for key, events in kernel._counters.items()}
    # Another's longer window does not make the planner's steps be kept.
    assert held[("planner", "steps")] <= 6 and held[("worker", "steps")] == 300
    # No rule on steps is for the reader; and none can stop a protected actor.
    assert ("reader", "steps") not in held and (fallback, "steps") not in held
    for _ in range(6):
        with contextlib.suppress(ScriptError):
            kernel.tool_call(fallback, "none", {})
    assert (fallback, "tool_calls") not in kernel._counters
    assert kernel.states[fallback] is ActorState.RUNNING


def test_what_a_record_names_is_given_to_the_journal_to_keep_before_it_is_recorded() -> None:
    kernel, journal = build()
    kernel.start()
    kernel.send(TASK)
    digest = journal.events[-1].fields["digest"]
    assert journal.kept == {digest: {"text": "go"}}
    # What is kept is a copy: changing it changes nothing that was sent.
    journal.kept[digest]["text"] = "changed"
    assert kernel.recv("worker").body == {"text": "go"}

    # A journal that keeps nothing has no `keep`, and is recorded in all the same.
    class Plain:
        def __init__(self) -> None:
            self.events: list = []

        def append(self, ts_ns: int, kind: str, fields) -> None:
            self.events.append(kind)

    kernel, plain = build(journal=Plain())
    kernel.start()
    kernel.send(TASK)
    assert plain.events[-1] == "message"

    # One that cannot keep has failed: nothing is recorded, and nothing is delivered.
    class Full(j.MemoryJournal):
        def keep(self, digest: str, body: object) -> None:
            raise OSError("no room")

    kernel, full = build(journal=Full())
    kernel.start()
    before = len(full.events)
    with pytest.raises(JournalUnavailable, match="could not keep"):
        kernel.send(TASK)
    assert len(full.events) == before and kernel.system is SystemState.JOURNAL_DOWN


def test_a_runs_last_record_says_how_it_ended() -> None:
    kernel, journal = build()
    with pytest.raises(ScriptError, match="no run is going on"):
        kernel.end_run("done")
    kernel.start()
    kernel.end_run("done")
    everyone = [actor["actor"]["id"] for actor in ACTORS]
    last = journal.events[-1]
    # Nobody's process had ended: everyone was there, and was ended with the run.
    assert last.kind == j.RUN_ENDED and last.fields == {"how": "done", "run": 1, "ended_with_it": everyone}
    assert kernel.system is SystemState.READY
    with pytest.raises(ScriptError):
        kernel.send(TASK)
    with pytest.raises(ScriptError, match="no run is going on"):
        kernel.end_run("done")
    # After a full stop the end is recorded, and the stop stays in effect.
    kernel.start()
    kernel.full_stop("op")
    kernel.end_run("full-stop")
    assert [event.kind for event in journal.events[-2:]] == [j.FULL_STOP, j.RUN_ENDED]
    # After a full stop, those it spared: the fallback and the operator.
    spared = [a["actor"]["id"] for a in ACTORS if a["actor"].get("class") in ("fallback", "operator")]
    assert spared and journal.events[-1].fields == {"how": "full-stop", "run": 2, "ended_with_it": spared}
    assert kernel.system is SystemState.FULL_STOP and kernel.watchdog.latched
