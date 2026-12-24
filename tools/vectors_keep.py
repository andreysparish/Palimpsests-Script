"""Scripts for `tools/gen_vectors.py`: what a record names being kept, and a run's last record.

Kept apart only to keep each file of the tools small. The scripts are built
from the pieces the generator already has, which it hands in.
"""

from __future__ import annotations

from collections.abc import Callable

FAIL_KEEP = {"op": "journal", "fail_keep": True}
MEND = [{"op": "journal", "broken": False}, {"op": "recover_journal", "operator": "op-1"}]
PATCH = {"op": "board_patch", "actor": "reader", "area": "notes", "patch": {"a": 1}}
CALL = {"op": "tool_call", "actor": "worker", "tool": "search", "args": {"q": "x"}}
RESULT = {"op": "tool_result", "actor": "worker", "call": 0, "result": ["found", 1]}


def ended(how: str = "done") -> dict:
    return {"op": "end_run", "how": how}


def keep_scripts(start: dict, task: dict, report: dict, policy: dict, changed: Callable[..., dict]) -> list[dict]:
    START, TASK, REPORT, POLICY = start, task, report, policy
    held = changed(
        allow={
            **POLICY["allow"],
            "message": [{**rule, "hold": rule["schema"] == "task/1"} for rule in POLICY["allow"]["message"]],
        }
    )
    return [
        {
            "name": "what a record names by its digest is kept: a body, a patch, arguments, a result",
            "ops": [
                START,
                TASK,
                {**TASK, "body": {"text": "another"}},
                TASK,
                REPORT,
                PATCH,
                CALL,
                RESULT,
                # What is refused is not recorded by its digest, and is not kept.
                {**TASK, "body": {"text": 7}},
                {**TASK, "to": "reader"},
                {**PATCH, "area": "nowhere", "patch": {"b": 2}},
            ],
        },
        {
            "name": "a held message is kept when it is held, and what replaces it when it does",
            "policy": held,
            "ops": [
                START,
                TASK,
                {"op": "replace", "hold": 0, "operator": "op-1", "body": {"text": "instead"}},
                TASK,
                {"op": "replace", "hold": 1, "operator": "op-1", "body": {"text": 7}},
                {"op": "reject", "hold": 1, "operator": "op-1"},
            ],
        },
        {
            "name": "what cannot be kept is not recorded, and that is the journal failing",
            "ops": [
                START,
                TASK,
                FAIL_KEEP,
                {**TASK, "body": {"text": "not kept"}},
                {"op": "recv", "actor": "worker"},
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                {**TASK, "body": {"text": "kept again"}},
                {"op": "recv", "actor": "worker"},
            ],
        },
        {
            "name": "each of the five is stopped by a failure to keep, before anything is done",
            "policy": held,
            "ops": [
                START,
                TASK,
                FAIL_KEEP,
                {"op": "replace", "hold": 0, "operator": "op-1", "body": {"text": "instead"}},
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                FAIL_KEEP,
                PATCH,
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                {"op": "board_read", "actor": "planner", "area": "notes", "key": "a"},
                FAIL_KEEP,
                CALL,
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                CALL,
                FAIL_KEEP,
                RESULT,
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                RESULT,
                RESULT,
                FAIL_KEEP,
                TASK,
                *MEND,
                {"op": "replace", "hold": 0, "operator": "op-1", "body": {"text": "instead"}},
            ],
        },
        {
            "name": "a run's last record says how it ended, and nothing is served after it",
            "ops": [
                ended(),
                START,
                # How it ended is said in text, or not said.
                {"op": "end_run", "how": "x" * 2000},
                TASK,
                ended("asked"),
                TASK,
                {"op": "recv", "actor": "worker"},
                ended(),
                {"op": "actor_exit", "actor": "worker", "reason": "closed"},
                START,
                TASK,
                ended(),
            ],
        },
        {
            "name": "after a full stop the end is recorded and the stop stays; once only",
            "ops": [
                {"op": "full_stop", "operator": "op-1"},
                ended("full-stop"),
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                TASK,
                {"op": "full_stop", "operator": "op-1"},
                ended("full-stop"),
                ended("full-stop"),
                START,
                {"op": "reset_full_stop", "operator": "op-1"},
                ended(),
                START,
                {"op": "full_stop", "operator": "op-1"},
                {"op": "reset_full_stop", "operator": "op-1"},
                ended(),
                START,
                ended(),
            ],
        },
        {
            "name": "a stop the watchdog made alone is taken up by the end, which is then no orderly one",
            "ops": [
                START,
                TASK,
                {"op": "watchdog_stop", "operator": "anna", "via": "stop-file"},
                ended(),
                ended(),
                {"op": "actor_exit", "actor": "worker", "reason": "closed"},
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
            ],
        },
        {
            "name": "nothing of a run is recorded after its last record, and a reset ends what a stop ended",
            "ops": [
                START,
                ended(),
                {"op": "actor_exit", "actor": "worker", "reason": "closed"},
                {"op": "actor_exit", "actor": "reflex-safe", "reason": "closed"},
                START,
                {"op": "full_stop", "operator": "op-1"},
                {"op": "reset_full_stop", "operator": "op-1"},
                {"op": "actor_exit", "actor": "planner", "reason": "closed"},
                {"op": "full_stop", "operator": "op-1"},
                ended("full-stop"),
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
                {"op": "operator_stop", "operator": "op-1", "target": "planner", "level": "pause"},
                {"op": "actor_exit", "actor": "reader", "reason": "closed"},
                ended("asked"),
            ],
        },
        {
            "name": "an end that cannot be recorded is not one: with the journal out, and failing on it",
            "ops": [
                START,
                {"op": "journal", "broken": True},
                TASK,
                ended(),
                *MEND,
                {"op": "operator_resume", "operator": "op-1", "target": "@all"},
                {"op": "journal", "fail_kind": "run_ended"},
                ended(),
                TASK,
                *MEND,
                ended(),
            ],
        },
        {
            "name": "a full stop that could not be recorded is recorded before the end of its run",
            "ops": [
                START,
                {"op": "journal", "broken": True},
                {"op": "full_stop", "operator": "op-1", "via": "button"},
                ended("full-stop"),
                {"op": "journal", "broken": False},
                ended("full-stop"),
                {"op": "reset_full_stop", "operator": "op-1"},
                START,
                {"op": "journal", "fail_kind": "run_ended"},
                {"op": "full_stop", "operator": "op-1"},
                ended("full-stop"),
                {"op": "journal", "broken": False},
                ended("full-stop"),
                ended(""),
                {"op": "end_run", "how": "x\u0000y"},
            ],
        },
    ]
