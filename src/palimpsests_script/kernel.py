"""The kernel: the single point every actor interaction passes through.

Rules the kernel keeps:

- Actors have no direct channels. A message, a board change, a tool call, a
  signal and a stop request are all calls into the kernel.
- The record comes before the effect. Every decision is written to the journal
  before anyone can act on it; if the journal cannot be written, the kernel
  puts every actor in its safe state and refuses further calls.
- The model proposes, the kernel decides. Only the kernel stops actors; actors
  can only ask.
- Whatever the policy does not allow is denied, and the denial is recorded.
- Stops only escalate. A weaker stop never loosens a stronger one.
- Data crosses the kernel by value. What a receiver gets is a copy the sender
  can no longer change.
- There are no models in here, and nothing here parses untrusted formats.

The kernel is deterministic: given the same calls and the same clock it writes
the same journal. That is what makes replay of its decisions possible.

Limit of this reference kernel: callers name themselves. Actor and operator
ids are plain arguments, so the separation between actors holds only when each
actor reaches the kernel over its own channel, which is the job of the process
boundary and is not built here.

When a call raises `JournalUnavailable`, the kernel went down during that call.
Whatever the journal holds up to that point took effect; nothing after it did.
"""

from __future__ import annotations

import enum
import json
import time
from collections import deque
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass

from . import journal as j
from .errors import (
    ActorNotRunning,
    JournalUnavailable,
    ManifestError,
    PolicyDenied,
    PolicyError,
    SchemaError,
    ScriptError,
    StopLatched,
)
from .model import UNTRUSTED_PREFIX, ActorClass, ActorManifest, Message, OnStop, canonical_digest
from .policy import ALL, Policy, StopLevel, check
from .watchdog import Watchdog


class ActorState(enum.Enum):
    RUNNING = "running"
    PAUSED = "paused"
    HOLDING = "holding"  # emitting the last safe value
    SWITCHED = "switched"  # control handed to the fallback actor
    STOPPED = "stopped"
    KILLED = "killed"


# How firmly an actor is stopped. A stop is applied only if it raises this.
_RANK = {
    ActorState.RUNNING: 0,
    ActorState.PAUSED: 1,
    ActorState.HOLDING: 2,
    ActorState.SWITCHED: 2,
    ActorState.STOPPED: 3,
    ActorState.KILLED: 4,
}
_RESUMABLE = (ActorState.PAUSED, ActorState.HOLDING, ActorState.SWITCHED)


class SystemState(enum.Enum):
    READY = "ready"
    RUNNING = "running"
    JOURNAL_DOWN = "journal_down"
    FULL_STOP = "full_stop"


@dataclass
class _Held:
    message: Message
    rule: int


@dataclass
class _OpenCall:
    actor: str
    tool: str
    rule: int


_PROTECTED = (ActorClass.FALLBACK, ActorClass.OPERATOR)  # never stopped by a rule, a request or an outage
_MAX_TEXT = 1024


def _plain(value: object) -> object:
    """A deep copy made of plain data only. Raises TypeError or ValueError otherwise."""
    try:
        text = json.dumps(value, allow_nan=False, ensure_ascii=False)
        text.encode("utf-8")  # a lone surrogate would fail later, inside a digest or the journal
        return json.loads(text)
    except RecursionError as exc:
        raise ValueError("nested too deeply") from exc


def _is_text(value: object) -> bool:
    """Whether a caller-supplied name can go into a record as it is."""
    if not isinstance(value, str) or len(value) > _MAX_TEXT:
        return False
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


class Kernel:
    def __init__(
        self,
        policy: Policy,
        manifests: Iterable[ActorManifest],
        journal: j.Journal,
        clock: Callable[[], int] = time.monotonic_ns,
        watchdog: Watchdog | None = None,
    ) -> None:
        self.policy = policy
        self.actors: dict[str, ActorManifest] = {}
        for manifest in manifests:
            if manifest.id in self.actors:
                raise ManifestError(f"two actors are named {manifest.id!r}")
            self.actors[manifest.id] = manifest
        self._journal = journal
        self._clock = clock
        self.watchdog = watchdog or Watchdog(clock)
        self.system = SystemState.READY
        self.states: dict[str, ActorState] = {}
        self._run = 0
        self._generation = self.watchdog.generation
        self._tracked = frozenset(rule.budget for rule in policy.stops if rule.budget)
        self._reset_run()

    def _reset_run(self) -> None:
        """A run starts with nothing carried over from the one before."""
        self._queues: dict[str, deque[Message]] = {a: deque() for a in self.actors}
        self._taint: dict[str, set[str]] = {
            a: ({UNTRUSTED_PREFIX + a} if m.reads_untrusted else set()) for a, m in self.actors.items()
        }
        self._held: dict[int, _Held] = {}
        self._calls: dict[int, _OpenCall] = {}
        self._next_id = 0
        self._board: dict[str, dict[str, tuple[object, int]]] = {}
        self._area_labels: dict[str, set[str]] = {}
        self._counters: dict[tuple[str, str], deque[int]] = {}
        self._down_moves: list[tuple[str, ActorState, ActorState]] = []
        self._owed: list[tuple[str, StopLevel, str, int | None]] = []

    # ---- lifecycle -------------------------------------------------------

    def start(self) -> None:
        """Check the policy and begin a run. Refuses to start on any finding."""
        if self.watchdog.latched:
            raise StopLatched("a full stop is in effect; reset it before starting")
        if self.system not in (SystemState.READY, SystemState.FULL_STOP):
            raise ScriptError(f"cannot start while {self.system.value}")
        findings = check(self.policy, self.actors.values())
        if findings:
            raise PolicyError("policy check failed: " + "; ".join(f.text for f in findings))
        self.states = {}
        self._reset_run()
        try:
            # A full stop that could not be recorded when it happened is recorded now.
            while self.watchdog.pending:
                self._record(j.FULL_STOP, self.watchdog.pending[0].as_fields())
                self.watchdog.pending.pop(0)
            self._record(
                j.POLICY_LOADED,
                {"digest": self.policy.digest(), "version": self.policy.version, "run": self._run + 1},
            )
            for actor_id, manifest in self.actors.items():
                self._record(
                    j.ACTOR_STARTED,
                    {
                        "actor": actor_id,
                        "class": manifest.cls.value,
                        "reads_untrusted": manifest.reads_untrusted,
                        "on_stop": manifest.on_stop.value,
                        "fallback": manifest.fallback,
                        "manifest": manifest.digest(),
                    },
                )
        except JournalUnavailable:
            self.system = SystemState.READY  # nothing started; the start can be tried again
            raise
        self._run += 1
        self.watchdog.clear()
        for actor_id in self.actors:
            self.states[actor_id] = ActorState.RUNNING
            stays = self.actors[actor_id].cls in _PROTECTED
            self.watchdog.register(actor_id, self._safe_state_of(actor_id), self._kill_of(actor_id), stays)
        self._generation = self.watchdog.generation
        self.system = SystemState.RUNNING

    def _safe_state(self, actor_id: str) -> ActorState:
        manifest = self.actors[actor_id]
        if manifest.on_stop is OnStop.SWITCH and manifest.fallback is not None:
            return ActorState.SWITCHED
        if manifest.on_stop is OnStop.HOLD:
            return ActorState.HOLDING
        return ActorState.PAUSED

    def _safe_state_of(self, actor_id: str) -> Callable[[], bool]:
        def to_safe_state() -> bool:
            # Only a running actor moves. One that is already stopped more
            # firmly, or killed, stays exactly as it is.
            if self.actors[actor_id].cls not in _PROTECTED and self.states[actor_id] is ActorState.RUNNING:
                self.states[actor_id] = self._safe_state(actor_id)
            return True

        return to_safe_state

    def _kill_of(self, actor_id: str) -> Callable[[], None]:
        def kill() -> None:
            self.states[actor_id] = ActorState.KILLED

        return kill

    # ---- journal ---------------------------------------------------------

    def _record(self, kind: str, fields: Mapping[str, object]) -> j.Event:
        try:
            return self._journal.append(self._clock(), kind, fields)
        except Exception as exc:
            self._journal_down()
            raise JournalUnavailable(f"could not record {kind}: {exc}") from exc

    def _journal_down(self) -> None:
        self.system = SystemState.JOURNAL_DOWN
        for actor_id, state in self.states.items():
            if state is ActorState.RUNNING and self.actors[actor_id].cls not in _PROTECTED:
                safe = self._safe_state(actor_id)
                self.states[actor_id] = safe
                self._down_moves.append((actor_id, state, safe))

    def recover_journal(self, operator: str, journal: j.Journal | None = None) -> None:
        """Resume serving once the journal is writable again, or with a reopened one.

        The safe-state moves made while it was down are recorded first, then
        any stop that had been decided but could not be recorded is applied.
        Actors stay where they are until an operator resumes them.
        """
        if self.system is not SystemState.JOURNAL_DOWN:
            return
        if journal is not None:
            self._journal = journal
        try:
            while self._down_moves:
                actor_id, was, now = self._down_moves[0]
                self._journal.append(
                    self._clock(),
                    j.STOP_EFFECT,
                    {"actor": actor_id, "state": now.value, "was": was.value, "cause": "journal_down", "rule": None},
                )
                self._down_moves.pop(0)
            self._journal.append(self._clock(), j.JOURNAL_RECOVERED, {"operator": operator})
        except Exception as exc:
            raise JournalUnavailable(f"journal is still unavailable: {exc}") from exc
        self.system = SystemState.RUNNING
        owed, self._owed = self._owed, []
        self._stop_many(owed)

    # ---- guards ----------------------------------------------------------

    def _serving(self) -> None:
        if self.watchdog.latched or self.watchdog.generation != self._generation:
            # A full stop happened, perhaps through the watchdog alone. Even if
            # its latch has been released since, this run is over.
            self.system = SystemState.FULL_STOP
            raise StopLatched("a full stop ended this run; reset and start again")
        if self.system is SystemState.JOURNAL_DOWN:
            raise JournalUnavailable("the journal is down; the kernel is not serving")
        if self.system is not SystemState.RUNNING:
            raise ScriptError("the kernel has not been started")

    def _running(self, actor_id: str) -> ActorManifest:
        self._serving()
        if not _is_text(actor_id):
            self._record(j.DENIED, {"actor": None, "what": "call", "reason": "caller id is not text"})
            raise PolicyDenied("call", "caller id is not text")
        if actor_id not in self.actors:
            self._record(j.DENIED, {"actor": actor_id, "what": "call", "reason": "unknown actor"})
            raise PolicyDenied("call", f"no actor named {actor_id!r}")
        if self.states[actor_id] is not ActorState.RUNNING:
            raise ActorNotRunning(f"{actor_id!r} is {self.states[actor_id].value}")
        return self.actors[actor_id]

    def _deny(self, actor_id: str, what: str, reason: str, **fields: object) -> PolicyDenied:
        self._record(j.DENIED, {"actor": actor_id, "what": what, "reason": reason, **fields})
        if actor_id in self.actors and self.states[actor_id] is ActorState.RUNNING:
            self._tick(actor_id, "denials")
        return PolicyDenied(what, reason)

    def _texts(self, actor_id: str, what: str, **values: object) -> None:
        """Refuse, on the record, a call whose names could not go into a record."""
        for name, value in values.items():
            if not _is_text(value):
                raise self._deny(actor_id, what, f"{name} is not text")

    @staticmethod
    def _operator(*values: object) -> None:
        if not all(_is_text(value) for value in values):
            raise ScriptError("operator calls take text arguments")

    def _untrusted(self, actor_id: str) -> list[str]:
        return sorted(label for label in self._taint[actor_id] if label.startswith(UNTRUSTED_PREFIX))

    # ---- budgets ---------------------------------------------------------

    def _tick(self, actor_id: str, counter: str) -> None:
        """Count one attempt. Stops the actor when a budget on that counter is exceeded."""
        if counter not in self._tracked:
            return
        now = self._clock()
        events = self._counters.setdefault((actor_id, counter), deque())
        events.append(now)
        rules = [(index, rule) for index, rule in enumerate(self.policy.stops) if rule.budget == counter]
        longest = now - int(max(rule.window_s for _, rule in rules) * 1_000_000_000)
        while events and events[0] < longest:
            events.popleft()
        due = []
        for index, rule in rules:
            if rule.target not in (actor_id, ALL):
                continue
            horizon = now - int(rule.window_s * 1_000_000_000)
            if sum(1 for ts in events if ts >= horizon) > rule.over:
                due.append((actor_id, rule.level, f"budget:{counter}", index))
        self._stop_many(due)

    def _spend(self, actor_id: str, counter: str) -> None:
        """Count an attempt before it is carried out; refuse it if that trips a budget."""
        self._tick(actor_id, counter)
        if self.states[actor_id] is not ActorState.RUNNING:
            raise ActorNotRunning(f"{actor_id!r} went over its {counter} budget and is {self.states[actor_id].value}")

    # ---- messages --------------------------------------------------------

    def _deliverable(self, actor_id: str) -> bool:
        return self.states[actor_id] in (ActorState.RUNNING, ActorState.PAUSED)

    def send(self, message: Message) -> int | None:
        """Send a message. Returns a hold id when the policy holds it for an operator."""
        self._running(message.sender)
        self._spend(message.sender, "messages")
        self._texts(message.sender, "message", to=message.to, schema=message.schema)
        try:
            extra = frozenset(message.labels)
            labelled = all(_is_text(label) for label in extra)
        except TypeError:
            labelled = False
        if not labelled:
            raise self._deny(message.sender, "message", "labels are not a set of text", to=message.to)
        if message.to not in self.actors:
            raise self._deny(message.sender, "message", "unknown receiver", to=message.to)
        if not self._deliverable(message.to):
            reason = f"receiver is {self.states[message.to].value}"
            raise self._deny(message.sender, "message", reason, to=message.to)
        rule = self.policy.message_rule(message.sender, message.to, message.schema)
        if rule is None:
            raise self._deny(message.sender, "message", "no rule allows it", to=message.to, schema=message.schema)
        try:
            body = _plain(message.body)
            if not isinstance(body, dict):
                raise TypeError("a body is a table of fields")
            self.policy.schemas[message.schema].validate(body)
        except (KeyError, TypeError, ValueError, SchemaError) as exc:
            raise self._deny(message.sender, "message", f"body rejected: {exc}", to=message.to) from exc

        labels = frozenset(self._taint[message.sender] | extra)
        stamped = Message(message.sender, message.to, message.schema, body, labels)
        fields = {
            "from": stamped.sender,
            "to": stamped.to,
            "schema": stamped.schema,
            "digest": stamped.digest(),
            "labels": sorted(labels),
            "rule": rule,
        }
        if self.policy.messages[rule].hold:
            hold_id = self._next_id
            self._record(j.MESSAGE_HELD, {**fields, "hold": hold_id})
            self._next_id += 1
            self._held[hold_id] = _Held(stamped, rule)
            return hold_id
        self._record(j.MESSAGE, fields)
        self._queues[stamped.to].append(stamped)
        return None

    def recv(self, actor_id: str) -> Message | None:
        """Take the next message for an actor. Its labels become part of the actor's taint."""
        self._running(actor_id)
        queue = self._queues[actor_id]
        if not queue:
            return None
        message = queue[0]
        self._record(
            j.DELIVERED,
            {"to": actor_id, "from": message.sender, "digest": message.digest(), "labels": sorted(message.labels)},
        )
        queue.popleft()
        self._taint[actor_id] |= message.labels
        return message

    # ---- operator actions over a held message ----------------------------

    def _take_held(self, hold_id: int, operator: str) -> _Held:
        self._serving()
        self._operator(operator)
        if not isinstance(hold_id, int) or hold_id not in self._held:
            raise ScriptError(f"no held message {hold_id}")
        held = self._held[hold_id]
        if not self._deliverable(held.message.to):
            reason = f"receiver is {self.states[held.message.to].value}"
            self._record(j.MESSAGE_REJECTED, {"hold": hold_id, "operator": operator, "reason": reason})
            del self._held[hold_id]
            raise ScriptError(f"held message {hold_id} dropped: {reason}")
        return held

    def approve(self, hold_id: int, operator: str) -> None:
        held = self._take_held(hold_id, operator)
        self._record(j.MESSAGE_RELEASED, {"hold": hold_id, "operator": operator})
        del self._held[hold_id]
        self._queues[held.message.to].append(held.message)

    def reject(self, hold_id: int, operator: str) -> None:
        self._serving()
        self._operator(operator)
        if not isinstance(hold_id, int) or hold_id not in self._held:
            raise ScriptError(f"no held message {hold_id}")
        self._record(j.MESSAGE_REJECTED, {"hold": hold_id, "operator": operator, "reason": "operator"})
        del self._held[hold_id]

    def replace(self, hold_id: int, operator: str, body: Mapping[str, object]) -> None:
        """Deliver the operator's version instead. Both digests are recorded; labels are kept."""
        held = self._take_held(hold_id, operator)
        original = held.message
        try:
            copy = _plain(body)
            if not isinstance(copy, dict):
                raise TypeError("a body is a table of fields")
            self.policy.schemas[original.schema].validate(copy)
        except (TypeError, ValueError, SchemaError) as exc:
            raise self._deny(f"operator:{operator}", "replace", f"body rejected: {exc}", hold=hold_id) from exc
        replaced = Message(original.sender, original.to, original.schema, copy, original.labels)
        self._record(
            j.MESSAGE_REPLACED,
            {"hold": hold_id, "operator": operator, "was": original.digest(), "now": replaced.digest()},
        )
        del self._held[hold_id]
        self._queues[replaced.to].append(replaced)

    # ---- the board -------------------------------------------------------

    def board_patch(self, actor_id: str, area: str, patch: Mapping[str, object]) -> None:
        """Change keys in a board area. A value of None removes the key."""
        self._running(actor_id)
        self._spend(actor_id, "board_patches")
        self._texts(actor_id, "board_patch", area=area)
        rule = self.policy.board_rule(area)
        if rule is None or actor_id not in rule.writers:
            raise self._deny(actor_id, "board_patch", "no rule allows it", area=area)
        try:
            copy = _plain(dict(patch))
            if not isinstance(copy, dict):
                raise TypeError("a patch is a table of keys")
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "board_patch", f"patch rejected: {exc}", area=area) from exc
        if rule.mode == "latest" and set(copy) != {"value"}:
            raise self._deny(actor_id, "board_patch", 'a "latest" area holds one key named "value"', area=area)
        labels = sorted(self._taint[actor_id])
        self._record(
            j.BOARD_PATCH,
            {"actor": actor_id, "area": area, "digest": canonical_digest(copy), "labels": labels},
        )
        # Labels belong to the area, not the key: removing a key says something
        # too, so everything a writer brought stays with the area for the run.
        self._area_labels.setdefault(area, set()).update(labels)
        now = self._clock()
        store = self._board.setdefault(area, {})
        for key, value in copy.items():
            if value is None:
                store.pop(key, None)
            else:
                store[key] = (value, now)

    def board_read(self, actor_id: str, area: str, key: str = "value") -> tuple[object, int] | None:
        """Read a key. Returns a copy of the value and its age in nanoseconds, or None if absent."""
        self._running(actor_id)
        self._spend(actor_id, "board_reads")
        self._texts(actor_id, "board_read", area=area, key=key)
        rule = self.policy.board_rule(area)
        if rule is None or actor_id not in rule.readers:
            raise self._deny(actor_id, "board_read", "no rule allows it", area=area)
        entry = self._board.get(area, {}).get(key)
        labels = self._area_labels.get(area, set())
        age = None if entry is None else self._clock() - entry[1]
        self._record(
            j.BOARD_READ,
            {
                "actor": actor_id,
                "area": area,
                "key": key,
                "present": entry is not None,
                "age_ns": age,
                "labels": sorted(labels),
            },
        )
        self._taint[actor_id] |= labels
        if entry is None or age is None:
            return None
        return _plain(entry[0]), age

    # ---- tools -----------------------------------------------------------

    def tool_call(self, actor_id: str, tool: str, args: Mapping[str, object]) -> int:
        """Authorise a tool call. Returns a call id; running the tool is not the kernel's job."""
        self._running(actor_id)
        self._spend(actor_id, "tool_calls")
        self._texts(actor_id, "tool_call", tool=tool)
        rule = self.policy.tool_rule(actor_id, tool)
        if rule is None:
            raise self._deny(actor_id, "tool_call", "no rule allows it", tool=tool)
        tainted = self._untrusted(actor_id)
        if tainted:
            raise self._deny(
                actor_id, "tool_call", "arguments may derive from untrusted data", tool=tool, labels=tainted
            )
        try:
            digest = canonical_digest(_plain(dict(args)))
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "tool_call", f"arguments rejected: {exc}", tool=tool) from exc
        # The label is given when the call is authorised, not when a result is
        # reported: the actor may read the result without ever telling the kernel.
        labels = [f"{UNTRUSTED_PREFIX}tool:{tool}"] if self.policy.tools[rule].returns_untrusted else []
        call_id = self._next_id
        self._record(
            j.TOOL_CALL,
            {"actor": actor_id, "tool": tool, "call": call_id, "digest": digest, "rule": rule, "labels": labels},
        )
        self._next_id += 1
        self._calls[call_id] = _OpenCall(actor_id, tool, rule)
        self._taint[actor_id].update(labels)
        return call_id

    def tool_result(self, actor_id: str, call_id: int, result: object) -> None:
        """Record a tool's result against the open call of the actor that made it.

        Unless the tool's rule says otherwise, the result is outside data. The
        actor has carried that label since the call was authorised.
        """
        self._running(actor_id)
        call = self._calls.get(call_id) if isinstance(call_id, int) else None
        if call is None or call.actor != actor_id:
            raise self._deny(actor_id, "tool_result", "no such open call of this actor", call=call_id)
        try:
            digest = canonical_digest(_plain(result))
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "tool_result", f"result rejected: {exc}", call=call_id) from exc
        untrusted = self.policy.tools[call.rule].returns_untrusted
        labels = [f"{UNTRUSTED_PREFIX}tool:{call.tool}"] if untrusted else []
        self._record(j.TOOL_RESULT, {"actor": actor_id, "call": call_id, "digest": digest, "labels": labels})
        del self._calls[call_id]

    # ---- stops -----------------------------------------------------------

    def request_stop(self, requester: str, target: str, level: StopLevel, why: str) -> bool:
        """An actor asks the kernel to stop another. Returns whether the kernel did."""
        self._running(requester)
        self._spend(requester, "stop_requests")
        self._texts(requester, "stop_request", target=target, why=why)
        if not isinstance(level, StopLevel):
            raise self._deny(requester, "stop_request", "level is not a stop level")
        self._record(j.STOP_REQUEST, {"by": requester, "target": target, "level": level.value, "why": why})
        rule = self.policy.stop_request_rule(requester, target, level)
        if target not in self.actors:
            reason = "unknown target"
        elif self._untrusted(requester):
            reason = "requester holds untrusted data"
        elif rule is None:
            reason = "no rule allows it"
        elif not self._apply_stop(target, level, f"request:{requester}", rule):
            reason = f"target is already {self.states[target].value}"
        else:
            return True
        self._record(j.STOP_REFUSED, {"by": requester, "target": target, "level": level.value, "reason": reason})
        if self.states[requester] is ActorState.RUNNING:
            self._tick(requester, "denials")
        return False

    def operator_stop(self, operator: str, target: str, level: StopLevel, why: str = "") -> None:
        """An operator may stop any actor but a fallback, or all of them, at any level."""
        self._serving()
        self._operator(operator, target, why)
        targets = self._targets(target)
        by = f"operator:{operator}"
        self._record(j.STOP_REQUEST, {"by": by, "target": target, "level": level.value, "why": why})
        open_to_stop = [a for a in targets if self.actors[a].cls not in _PROTECTED]
        done = self._stop_many([(a, level, by, None) for a in open_to_stop])
        refused = {
            a: f"target is already {self.states[a].value}" for a, ok in zip(open_to_stop, done, strict=True) if not ok
        }
        refused.update(
            {a: "a fallback or operator actor ends only with a full stop" for a in targets if a not in open_to_stop}
        )
        for actor_id in targets:
            if actor_id in refused:
                fields = {"by": by, "target": actor_id, "level": level.value, "reason": refused[actor_id]}
                self._record(j.STOP_REFUSED, fields)

    def operator_resume(self, operator: str, target: str) -> None:
        """Return a paused, holding or switched actor to running. Stopped and killed actors stay."""
        self._serving()
        self._operator(operator, target)
        for actor_id in self._targets(target):
            was = self.states[actor_id]
            if was in _RESUMABLE:
                self._record(j.RESUMED, {"actor": actor_id, "operator": operator, "was": was.value})
                self.states[actor_id] = ActorState.RUNNING
                # A resumed actor starts its budgets afresh; otherwise the same
                # old attempts would pause it again on its next call.
                for key in [key for key in self._counters if key[0] == actor_id]:
                    del self._counters[key]

    def signal(self, actor_id: str, kind: str, detail: str = "") -> None:
        """An actor raises a signal the policy lets it raise. Stop rules keyed on it fire."""
        self._running(actor_id)
        self._spend(actor_id, "signals")
        self._texts(actor_id, "signal", signal=kind, detail=detail)
        if self.policy.signal_rule(actor_id, kind) is None:
            raise self._deny(actor_id, "signal", "no rule allows it", signal=kind)
        fires = [(index, rule) for index, rule in enumerate(self.policy.stops) if rule.signal == kind]
        if fires and self._untrusted(actor_id):
            raise self._deny(actor_id, "signal", "it stops an actor and the sender holds untrusted data", signal=kind)
        self._record(j.SIGNAL, {"actor": actor_id, "signal": kind, "detail": detail})
        self._stop_many(
            [
                (target, rule.level, f"signal:{kind}", index)
                for index, rule in fires
                for target in self._targets(rule.target)
            ]
        )

    def _targets(self, target: str) -> list[str]:
        if target == ALL:
            return [a for a, m in self.actors.items() if m.cls not in _PROTECTED]
        if target not in self.actors:
            raise ScriptError(f"no actor named {target!r}")
        return [target]

    def _stop_many(self, stops: list[tuple[str, StopLevel, str, int | None]]) -> list[bool]:
        """Apply several stops. If the journal fails partway, the rest are owed, not lost."""
        done: list[bool] = []
        for position, (actor_id, level, cause, rule) in enumerate(stops):
            try:
                done.append(self._apply_stop(actor_id, level, cause, rule))
            except JournalUnavailable:
                self._owed.extend(stops[position + 1 :])
                raise
        return done

    def _apply_stop(self, actor_id: str, level: StopLevel, cause: str, rule: int | None) -> bool:
        """Stop an actor if that stops it more firmly than it already is. Returns whether it did."""
        manifest = self.actors[actor_id]
        if manifest.cls in _PROTECTED:
            return False
        before = self.states[actor_id]
        if level is StopLevel.SWITCH and manifest.fallback is None:
            level = StopLevel.PAUSE  # nothing to switch to; freezing is the safe reading
        after = {
            StopLevel.PAUSE: ActorState.PAUSED,
            StopLevel.STOP: ActorState.STOPPED,
            StopLevel.SWITCH: ActorState.SWITCHED,
            StopLevel.EMERGENCY: ActorState.KILLED,
        }[level]
        if _RANK[after] <= _RANK[before]:
            return False
        try:
            self._record(
                j.STOP_EFFECT,
                {
                    "actor": actor_id,
                    "state": after.value,
                    "was": before.value,
                    "cause": cause,
                    "rule": rule,
                    "to": manifest.fallback if after is ActorState.SWITCHED else None,
                },
            )
        except JournalUnavailable:
            self._owed.append((actor_id, level, cause, rule))  # applied when the journal is back
            raise
        self.states[actor_id] = after
        if after in (ActorState.STOPPED, ActorState.KILLED):
            self._queues[actor_id].clear()
        return True

    # ---- the full manual stop --------------------------------------------

    def full_stop(self, operator: str, via: str = "interface") -> None:
        """Stop everything now. Does not wait for the journal and cannot be refused."""
        self.watchdog.full_stop(operator, via)
        self.system = SystemState.FULL_STOP
        try:
            self._journal.append(self._clock(), j.FULL_STOP, self.watchdog.pending[-1].as_fields())
        except Exception:
            return  # the stop has happened; its record waits in watchdog.pending
        self.watchdog.pending.pop()

    def reset_full_stop(self, operator: str, journal: j.Journal | None = None) -> None:
        """Release the latch after a full stop. The system becomes ready; it does not start.

        A reopened journal can be handed in when the one in use has failed.
        """
        self._operator(operator)
        if not self.watchdog.latched:
            raise ScriptError("no full stop is in effect")
        if journal is not None:
            self._journal = journal
        try:
            self._journal.append(self._clock(), j.FULL_STOP_RESET, {"operator": operator})
        except Exception as exc:
            raise JournalUnavailable(f"could not record the reset; the stop stays in effect: {exc}") from exc
        self.watchdog.reset()
        self.system = SystemState.READY
