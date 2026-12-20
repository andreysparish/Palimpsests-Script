from __future__ import annotations

import pytest

from palimpsests_script import Kernel, MemoryJournal, parse_manifest, parse_policy


def actor(actor_id: str, cls: str = "deliberative", **extra) -> dict:
    data: dict = {"actor": {"id": actor_id, "class": cls}}
    for key in ("on_stop", "fallback"):
        if key in extra:
            data["actor"][key] = extra[key]
    data["ports"] = {"in": extra.get("ins", {}), "out": extra.get("outs", {})}
    if extra.get("untrusted"):
        data["io"] = {"reads_untrusted": True}
    return data


ACTORS = [
    actor("planner", ins={"r": "report/1"}, outs={"t": "task/1"}),
    actor("worker", ins={"t": "task/1"}, outs={"r": "report/1"}),
    actor("reader", untrusted=True),
    actor("reflex", "reactive", on_stop="switch", fallback="reflex-safe"),
    actor("reflex-safe", "fallback"),
]

POLICY = {
    "version": 1,
    "schema": {"task/1": {"text": "str"}, "report/1": {"text": "str"}},
    "allow": {
        "message": [
            {"from": "planner", "to": "worker", "schema": "task/1"},
            {"from": "worker", "to": "planner", "schema": "report/1"},
        ],
        "board": [
            {"area": "notes", "write": "reader", "read": ["planner", "worker"]},
            {"area": "setpoint", "write": "planner", "read": "reflex", "mode": "latest"},
        ],
        "tool": [{"actor": "worker", "tool": "search"}, {"actor": "worker", "tool": "add", "returns_untrusted": False}],
        "signal": [{"from": "reflex", "signal": "divergence"}, {"from": "worker", "signal": "note"}],
        "stop_request": [{"from": "planner", "target": "worker", "level": ["pause", "stop"]}],
    },
    "stop": [
        {"when": {"budget": "messages", "over": 3, "window_ms": 60000}, "target": "worker", "level": "pause"},
        {"when": {"signal": "divergence"}, "target": "reflex", "level": "switch"},
    ],
}


class Clock:
    def __init__(self) -> None:
        self.now = 0

    def __call__(self) -> int:
        self.now += 1_000
        return self.now


class BrokenJournal(MemoryJournal):
    """Works until `broken` is set, then refuses every write."""

    broken = False

    def append(self, ts_ns, kind, fields):
        if self.broken:
            raise OSError("disk full")
        return super().append(ts_ns, kind, fields)


def build(policy: dict | None = None, actors: list[dict] | None = None, journal=None):
    journal = journal if journal is not None else MemoryJournal()
    kernel = Kernel(
        parse_policy(policy or POLICY),
        [parse_manifest(a) for a in (actors or ACTORS)],
        journal,
        clock=Clock(),
    )
    return kernel, journal


@pytest.fixture
def started():
    kernel, journal = build()
    kernel.start()
    return kernel, journal
