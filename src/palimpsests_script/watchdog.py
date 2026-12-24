"""The full manual stop.

This is not a policy rule. It is the one control a human always has: bring the
whole system to a safe state and keep it there.

Properties this module keeps:

- The policy has no words for it, so no policy can disable or weaken it.
- Only an operator calls it; no actor can call it or cancel it.
- It does not go through the kernel's decision path and does not wait for the
  journal. If the journal is down the stop still happens, and the record is
  kept here until it can be written.
- It runs in two phases: ask every actor to reach its safe state, then kill
  whatever did not confirm.
- It latches. Resetting it only permits a new start; it does not start anything.

In this package the watchdog is an object next to the kernel. In a deployment
it is a separate small process holding the handles of the actor processes, so
that a hung kernel cannot stand in its way.
"""

from __future__ import annotations

import contextlib
from collections.abc import Callable
from dataclasses import dataclass, field


@dataclass(frozen=True)
class FullStopReport:
    operator: str
    via: str
    ts_ns: int
    safe: tuple[str, ...]  # reached the safe state on request
    killed: tuple[str, ...]  # had to be terminated
    # Fallback and operator actors: the stop did not touch them. What becomes
    # of them is for whoever holds their processes; `pscript-run` ends them.
    left_running: tuple[str, ...] = ()

    def as_fields(self) -> dict[str, object]:
        return {
            "operator": self.operator,
            "via": self.via,
            "stopped_at_ns": self.ts_ns,
            "safe": list(self.safe),
            "killed": list(self.killed),
            "left_running": list(self.left_running),
        }


@dataclass
class _Handle:
    to_safe_state: Callable[[], bool]
    kill: Callable[[], None]
    stays: bool = False


@dataclass
class Watchdog:
    clock: Callable[[], int]
    _handles: dict[str, _Handle] = field(default_factory=dict)
    _latched: bool = False
    generation: int = 0  # counts full stops; a kernel that saw an older number must be restarted
    pending: list[FullStopReport] = field(default_factory=list)

    @property
    def latched(self) -> bool:
        return self._latched

    def clear(self) -> None:
        self._handles.clear()

    def register(
        self, actor_id: str, to_safe_state: Callable[[], bool], kill: Callable[[], None], stays: bool = False
    ) -> None:
        """Register an actor. `stays` marks a fallback actor, which a full stop leaves running."""
        self._handles[actor_id] = _Handle(to_safe_state, kill, stays)

    def forget(self, actor_id: str) -> None:
        """An actor that is not there any more is not stopped, nor reported as left running."""
        self._handles.pop(actor_id, None)

    def full_stop(self, operator: str, via: str = "interface") -> FullStopReport:
        """Stop everything. Always succeeds; never raises because an actor misbehaved."""
        self._latched = True  # first, so nothing new starts while the phases run
        self.generation += 1
        safe: list[str] = []
        killed: list[str] = []
        stays: list[str] = []
        for actor_id, handle in self._handles.items():
            if handle.stays:
                stays.append(actor_id)
                continue
            try:
                reached = bool(handle.to_safe_state())
            except Exception:  # an actor that fails to stop cleanly is killed, not trusted
                reached = False
            if reached:
                safe.append(actor_id)
            else:
                with contextlib.suppress(Exception):  # one failed kill must not spare the rest
                    handle.kill()
                killed.append(actor_id)
        try:
            now = self.clock()
        except Exception:
            now = -1  # a broken clock does not stop the stop
        report = FullStopReport(operator, via, now, tuple(safe), tuple(killed), tuple(stays))
        self.pending.append(report)
        return report

    def reset(self) -> None:
        """Release the latch. Permits a start; starts nothing."""
        self._latched = False

    def self_test(self) -> bool:
        """Check the stop path is wired: every registered actor has both handles."""
        return all(callable(h.to_safe_state) and callable(h.kill) for h in self._handles.values())
