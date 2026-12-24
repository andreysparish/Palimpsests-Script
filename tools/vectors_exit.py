"""Scripts for `tools/gen_vectors.py`: an actor's process ending by itself.

Kept apart only to keep each file of the tools small. The scripts are built
from the pieces the generator already has, which it hands in.
"""

from __future__ import annotations

from collections.abc import Callable


def gone(actor_id: str, reason: str = "closed") -> dict:
    return {"op": "actor_exit", "actor": actor_id, "reason": reason}


def exit_scripts(start: dict, task: dict, report: dict, policy: dict, changed: Callable[..., dict]) -> list[dict]:
    START, TASK, REPORT, POLICY = start, task, report, policy
    OUTAGE = [{"op": "journal", "broken": True}, TASK]
    BACK = [{"op": "journal", "broken": False}, {"op": "recover_journal", "operator": "op-1"}]
    return [
        {
            "name": "an actor whose process ended is stopped, and the exit is on the record once",
            "ops": [
                gone("worker"),
                START,
                TASK,
                gone("worker"),
                {"op": "recv", "actor": "worker"},
                TASK,
                gone("worker", "unreadable"),
                gone("reflex-safe"),
                gone("human", ""),
                gone("nobody"),
                {"op": "signal", "actor": "reflex", "signal": "divergence", "detail": "drift"},
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                {"op": "recv", "actor": "worker"},
                {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "emergency"},
                gone("planner"),
                {"op": "operator_stop", "operator": "op-1", "target": "reader", "level": "pause"},
                gone("reader"),
                {"op": "operator_resume", "operator": "op-1", "target": "reader"},
                {"op": "full_stop", "operator": "op-1"},
                gone("holder"),
            ],
        },
        {
            "name": "an exit during an outage is recorded when the journal is back",
            "ops": [
                START,
                *OUTAGE,
                gone("worker"),
                gone("reflex-safe"),
                gone("worker"),
                {"op": "recover_journal", "operator": "op-1"},
                *BACK,
                {"op": "recv", "actor": "worker"},
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                TASK,
            ],
        },
        {
            "name": "an exit that could not be recorded is not lost",
            "ops": [
                START,
                {"op": "journal", "fail_kind": "actor_exit"},
                gone("worker"),
                gone("holder"),
                *BACK,
                gone("worker"),
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                {"op": "recv", "actor": "worker"},
            ],
        },
        {
            "name": "an actor that is gone is not stopped again, switched to, or counted in a full stop",
            "ops": [
                START,
                gone("worker"),
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "emergency"},
                {"op": "request_stop", "by": "planner", "target": "worker", "level": "emergency", "why": "x"},
                gone("reflex-safe"),
                {"op": "signal", "actor": "reflex", "signal": "divergence", "detail": "drift"},
                {"op": "operator_stop", "operator": "op-1", "target": "@all", "level": "switch"},
                {"op": "full_stop", "operator": "op-1"},
                {"op": "reset_full_stop", "operator": "op-1"},
                gone("holder"),
                {"op": "recv", "actor": "planner"},
            ],
        },
        {
            "name": "the outage's safe state is not a fallback that is gone",
            "ops": [START, gone("reflex-safe"), *OUTAGE, *BACK],
        },
        {
            "name": "an exit after a full stop, and one after the reset, are recorded when the next run starts",
            "ops": [
                gone("worker"),
                {"op": "full_stop", "operator": "op-1"},
                gone("worker"),
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                {"op": "full_stop", "operator": "op-1"},
                gone("reflex-safe"),
                gone("reflex-safe"),
                gone("planner"),
                {"op": "reset_full_stop", "operator": "op-1"},
                gone("human"),
                gone("nobody"),
                START,
                TASK,
            ],
        },
        {
            "name": "an exit whose record fails again is still owed",
            "ops": [
                START,
                *OUTAGE,
                gone("worker"),
                {"op": "journal", "fail_kind": "actor_exit"},
                {"op": "recover_journal", "operator": "op-1"},
                *BACK,
                {"op": "full_stop", "operator": "op-1"},
                gone("reflex-safe"),
                {"op": "reset_full_stop", "operator": "op-1"},
                {"op": "journal", "fail_kind": "actor_exit"},
                START,
                {"op": "journal", "broken": False},
                START,
            ],
        },
        {
            "name": "an exit after a start that failed is recorded at the next start",
            "ops": [
                START,
                {"op": "full_stop", "operator": "op-1"},
                {"op": "reset_full_stop", "operator": "op-1"},
                {"op": "journal", "fail_kind": "policy_loaded"},
                START,
                gone("worker"),
                {"op": "journal", "broken": False},
                {"op": "full_stop", "operator": "op-1", "via": "button"},
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                TASK,
            ],
        },
        {
            "name": "an exit told before any start, or after one that failed, is recorded by the start that works",
            "ops": [
                gone("planner"),
                gone("planner"),
                {"op": "journal", "fail_kind": "policy_loaded"},
                START,
                gone("worker"),
                {"op": "journal", "broken": False},
                START,
                TASK,
            ],
        },
        {
            "name": "late exits are recorded before late stops",
            "policy": changed(
                stop=[
                    *POLICY["stop"],
                    {
                        "when": {"budget": "messages", "over": 1, "window_ms": 60000},
                        "target": "worker",
                        "level": "stop",
                    },
                ]
            ),
            "ops": [
                START,
                REPORT,
                {"op": "journal", "fail_kind": "stop_effect"},
                REPORT,
                gone("planner"),
                {"op": "full_stop", "operator": "op-1"},
                {"op": "journal", "broken": False},
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
            ],
        },
        {
            "name": "a fallback that ends while an actor is still there stops everything",
            "ops": [
                START,
                TASK,
                gone("reflex-safe"),
                TASK,
                {"op": "recv", "actor": "worker"},
                gone("worker"),
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                TASK,
            ],
        },
        {
            "name": "a fallback that ends when every actor a stop reaches has ended stops nothing",
            "ops": [
                START,
                {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "emergency"},
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
                gone("reader"),
                gone("reflex"),
                gone("holder"),
                gone("reflex-safe"),
                gone("human"),
                {"op": "full_stop", "operator": "op-1"},
            ],
        },
        {
            "name": "a fallback that ends during an outage stops everything, and both are recorded later",
            "ops": [
                START,
                *OUTAGE,
                gone("reflex-safe"),
                gone("worker"),
                {"op": "journal", "broken": False},
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
            ],
        },
        {
            "name": "a fallback whose exit cannot be recorded stops everything all the same",
            "ops": [
                START,
                {"op": "journal", "fail_kind": "actor_exit"},
                gone("reflex-safe"),
                TASK,
                {"op": "journal", "broken": False},
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
            ],
        },
        {
            "name": "an exit of a run that a full stop ended is recorded when the next run starts",
            "ops": [
                START,
                *OUTAGE,
                gone("worker"),
                {"op": "full_stop", "operator": "op-1"},
                gone("planner"),
                {"op": "journal", "broken": False},
                {"op": "reset_full_stop", "operator": "op-1"},
                gone("planner"),
                START,
                TASK,
                {"op": "recv", "actor": "worker"},
            ],
        },
    ]
