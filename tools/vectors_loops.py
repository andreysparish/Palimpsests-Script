"""Checks for `tools/gen_vectors.py`: loops between actors that no budget limits.

Kept apart only to keep each file of the tools small. The policies are
built from the base policy and the way of changing it that the generator
already has, which it hands in.
"""

from __future__ import annotations

from collections.abc import Callable

ON_WRITING = {"when": {"budget": "board_patches", "over": 5, "window_ms": 60000}, "level": "pause"}


def on(budget: str) -> dict:
    return {**ON_WRITING, "when": {**ON_WRITING["when"], "budget": budget}}


def loop_checks(policy: dict, changed: Callable[..., dict]) -> list[dict]:
    POLICY = policy
    ROUND = [
        *POLICY["allow"]["board"],
        {"area": "plan", "write": "planner", "read": "worker"},
        {"area": "result", "write": "worker", "read": ["planner", "worker"]},
    ]
    return [
        {
            # The worker's messages are under a budget, but not what it writes: a task by message, a result by the board.
            "name": "a loop that goes one way by message and back by the board",
            "policy": changed(allow__board=[*POLICY["allow"]["board"], ROUND[-1]]),
        },
        {
            "name": "a loop through the board both ways",
            "policy": changed(allow__board=ROUND),
        },
        {
            "name": "a loop through the board with a budget on what one of them reads",
            "policy": changed(allow__board=ROUND, stop=[*POLICY["stop"], {**on("board_reads"), "target": "planner"}]),
        },
        {
            "name": "a loop through the board with budgets that are not on passing anything on",
            "policy": changed(
                allow__board=ROUND,
                stop=[
                    *POLICY["stop"],
                    {**on("steps"), "target": "@all"},
                    {**on("tool_calls"), "target": "worker"},
                    {**ON_WRITING, "target": "reader"},
                ],
            ),
        },
        {
            # Only the second writer and the second reader of the first area close it.
            "name": "a loop through the second writer and the second reader of an area",
            "policy": changed(
                allow__board=[
                    *POLICY["allow"]["board"],
                    {"area": "wide", "write": ["reader", "holder"], "read": ["planner", "reflex"]},
                    {"area": "narrow", "write": "reflex", "read": "holder"},
                ]
            ),
        },
        {
            "name": "a budget on all writing ends a loop through the board, but not one of actors no rule can stop",
            "policy": changed(
                allow__board=[
                    *POLICY["allow"]["board"],
                    {"area": "back", "write": "worker", "read": "reader"},
                    {"area": "up", "write": "human", "read": "reflex-safe"},
                    {"area": "down", "write": "reflex-safe", "read": "human"},
                ],
                stop=[*POLICY["stop"], {**ON_WRITING, "target": "@all"}],
            ),
        },
        {
            # The budget is on the worker; the planner and the holder go round without it. The planner
            # also writes an area the holder reads, so the two are a loop through the board as well.
            "name": "a loop of messages beside an actor of its group that is under a budget",
            "policy": changed(
                schema={**POLICY["schema"], "note/1": {"text": "str"}},
                allow__message=[
                    *POLICY["allow"]["message"],
                    {"from": ["planner", "holder"], "to": ["planner", "holder"], "schema": "note/1"},
                ],
            ),
        },
        {
            "name": "a loop through the board with a budget on what one of them writes",
            "policy": changed(allow__board=ROUND, stop=[*POLICY["stop"], {**ON_WRITING, "target": "worker"}]),
        },
        {
            # The planner writes and sends with no budget on either; the worker's are both bounded only by its own.
            "name": "a loop through the board with the budget on the one that does not close it",
            "policy": changed(
                allow__board=ROUND,
                stop=[
                    {**ON_WRITING, "target": "planner"},
                    {"when": {"signal": "divergence"}, "target": "reflex", "level": "switch"},
                ],
            ),
        },
        {
            "name": "a loop by the board alone, of an actor that takes no messages",
            "policy": changed(
                allow__board=[*POLICY["allow"]["board"], {"area": "back", "write": "worker", "read": "reader"}]
            ),
        },
        {
            "name": "an actor that reads what it wrote itself is no loop",
            "policy": changed(
                allow__board=[*POLICY["allow"]["board"], {"area": "own", "write": "worker", "read": "worker"}]
            ),
        },
        {
            # No rule stops a fallback, so a budget on what it writes ends nothing.
            "name": "a loop through the board with the budget on an actor no rule can stop",
            "policy": changed(
                allow__board=[
                    *POLICY["allow"]["board"],
                    {"area": "up", "write": "reflex", "read": "reflex-safe"},
                    {"area": "down", "write": "reflex-safe", "read": "reflex"},
                ],
                stop=[*POLICY["stop"], {**ON_WRITING, "target": "reflex-safe"}],
            ),
        },
        {
            "name": "two loops through the board that share no actor",
            "policy": changed(
                allow__board=[
                    *POLICY["allow"]["board"],
                    {"area": "back", "write": "worker", "read": "reader"},
                    {"area": "up", "write": "reflex", "read": "holder"},
                    {"area": "down", "write": "holder", "read": "reflex"},
                ]
            ),
        },
    ]
