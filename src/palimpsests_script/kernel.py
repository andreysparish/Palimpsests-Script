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
from ._files import INTAKE as INTAKE  # the name others know it by here
from ._files import Files
from ._query import Query
from ._search import Search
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
from .model import (
    MAX_THING_BYTES,
    UNTRUSTED_PREFIX,
    ActorClass,
    ActorManifest,
    Message,
    OnStop,
    canonical_digest,
    is_digest,
    is_media_type,
    type_matches,
)
from .policy import ALL, Policy, StopLevel, check, kept_back, label_matches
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
_NOT_TEXT = "(not text)"
# Who makes the full stop that follows a fallback actor's process ending, and how it is named.
FALLBACK_ENDED = ("(kernel)", "fallback-ended")
# How a model's file can have been held to its SHA-256 as a run began.
MODEL_CHECKS = ("size-and-date", "sha256")
# How long the name of a model's file, and the address it came from, may be.
MODEL_NAME_AT_MOST = 255
MODEL_FROM_AT_MOST = 1000


_MAX_DEPTH = 64
_INT_MIN, _INT_MAX = -(2**63), 2**63 - 1


def _check_plain(value: object, depth: int = 0) -> None:
    """Numbers are 64-bit integers and nesting is bounded.

    A fraction has no single agreed text form across languages, so a digest
    over one would not be the same everywhere. Quantities travel as integers
    in a stated unit.
    """
    if depth > _MAX_DEPTH:
        raise ValueError("nested too deeply")
    if isinstance(value, bool) or value is None or isinstance(value, str):
        return
    if isinstance(value, int):
        if not _INT_MIN <= value <= _INT_MAX:
            raise ValueError("integer out of range")
        return
    if isinstance(value, float):
        raise ValueError("numbers must be integers")
    if isinstance(value, list):
        for item in value:
            _check_plain(item, depth + 1)
        return
    for item in value.values():  # a dict; json.loads returns nothing else
        _check_plain(item, depth + 1)


def _keys_are_text(value: object, depth: int = 0) -> None:
    """A table's keys are text. Anything else would be turned into text on the way, and two keys could become one."""
    if depth > _MAX_DEPTH + 1:
        return  # deeper than plain data goes; refused for that just after
    if isinstance(value, Mapping):
        for key, item in value.items():
            if not isinstance(key, str):
                raise TypeError("a key is not text")
            _keys_are_text(item, depth + 1)
    elif isinstance(value, (list, tuple)):
        for item in value:
            _keys_are_text(item, depth + 1)


def _plain(value: object) -> object:
    """A deep copy made of plain data only. Raises TypeError or ValueError otherwise."""
    _keys_are_text(value)
    try:
        text = json.dumps(value, allow_nan=False, ensure_ascii=False)
        text.encode("utf-8")  # a lone surrogate would fail later, inside a digest or the journal
        copy = json.loads(text)
    except RecursionError as exc:
        raise ValueError("nested too deeply") from exc
    _check_plain(copy)
    return copy


def _why(exc: Exception) -> str:
    """A fixed word for why data was refused, so the record reads the same in every kernel."""
    if isinstance(exc, KeyError):
        return "unknown schema"
    if isinstance(exc, SchemaError):
        return "schema mismatch"
    return "not plain data"


def _is_id(value: object) -> bool:
    """Whether a value can name a held message or an open call: a whole number, not a flag."""
    return type(value) is int and 0 <= value <= _INT_MAX


def _is_text(value: object) -> bool:
    """Whether a caller-supplied name can go into a record as it is."""
    if not isinstance(value, str) or len(value) > _MAX_TEXT:
        return False
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


class Kernel(Files, Search, Query):
    # For the calls that are kept in files of their own.
    _is_text = staticmethod(_is_text)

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
        self.watchdog = watchdog or Watchdog(self._now)
        self.system = SystemState.READY
        self.states: dict[str, ActorState] = {}
        self._run = 0
        self._open = False  # a run has been started and its end not yet recorded
        self._generation = self.watchdog.generation
        self._tracked = frozenset(rule.budget for rule in policy.stops if rule.budget)
        # What a full stop cut short: moves and stops of the run before that
        # were never recorded. They are written when the next run starts.
        self._late_moves: list[tuple[str, ActorState, ActorState]] = []
        self._late_stops: list[tuple[str, StopLevel, str, int | None]] = []
        self._late_exits: list[tuple[str, str]] = []
        self._reset_run()

    def _reset_run(self) -> None:
        """A run starts with nothing carried over from the one before."""
        self._queues: dict[str, deque[Message]] = {a: deque() for a in self.actors}
        self._taint: dict[str, set[str]] = {
            a: ({UNTRUSTED_PREFIX + a} if m.reads_untrusted else set()) for a, m in self.actors.items()
        }
        self._held: dict[int, _Held] = {}
        # The things that wait for an operator before they are written out, each by its hold's number.
        self._leaving: dict[int, dict[str, object]] = {}
        self._calls: dict[int, _OpenCall] = {}
        # Questions to the run's knowledge that were let through and not answered yet: who asked, by which rule.
        self._asks: dict[int, tuple[str, int]] = {}
        # Questions to a source outside the run that were let through and not answered yet.
        self._queries: dict[int, tuple[str, int]] = {}
        self._next_id = 0
        self._board: dict[str, dict[str, tuple[object, int]]] = {}
        self._area_labels: dict[str, set[str]] = {}
        self._counters: dict[tuple[str, str], deque[int]] = {}
        self._down_moves: list[tuple[str, ActorState, ActorState]] = []
        self._owed: list[tuple[str, StopLevel, str, int | None]] = []
        # Actors whose process ended while the journal could not say so.
        self._exits: list[tuple[str, str]] = []
        # Actors whose process ended in this run: they are not there to be
        # stopped again, nor to be switched to.
        self._gone: set[str] = set()
        self._refused: set[str] = set()
        # The things each actor holds or held: as what kind, how large, and whether it still does.
        self._holds: dict[str, dict[str, tuple[str, int, bool]]] = {}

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
        # The old run's actors are no longer the watchdog's to stop or to report on.
        self.watchdog.clear()
        self._late_moves += self._down_moves
        self._late_stops += self._owed
        self._late_exits += self._exits
        self._reset_run()
        try:
            # Safe-state moves of an outage that ended in a full stop, and stops
            # decided then but never applied, are recorded before anything else.
            while self._late_moves:
                actor_id, was, now = self._late_moves[0]
                fields = {"actor": actor_id, "state": now.value, "was": was.value, "cause": "journal_down"}
                self._record(j.STOP_EFFECT, {**fields, "rule": None})
                self._late_moves.pop(0)
            while self._late_exits:
                actor_id, reason = self._late_exits[0]
                self._record(j.ACTOR_EXIT, {"actor": actor_id, "reason": reason})
                self._late_exits.pop(0)
            while self._late_stops:
                actor_id, level, cause, _ = self._late_stops[0]
                fields = {"by": cause, "target": actor_id, "level": level.value}
                self._record(j.STOP_REFUSED, {**fields, "reason": "a full stop ended the run first"})
                self._late_stops.pop(0)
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
        self._open = True
        self.watchdog.clear()
        for actor_id in self.actors:
            self.states[actor_id] = ActorState.RUNNING
            stays = self.actors[actor_id].cls in _PROTECTED
            self.watchdog.register(actor_id, self._safe_state_of(actor_id), self._kill_of(actor_id), stays)
        self._generation = self.watchdog.generation
        self.system = SystemState.RUNNING

    def _safe_state(self, actor_id: str) -> ActorState:
        manifest = self.actors[actor_id]
        if manifest.on_stop is OnStop.SWITCH and self._fallback_there(manifest):
            return ActorState.SWITCHED
        if manifest.on_stop is OnStop.HOLD:
            return ActorState.HOLDING
        return ActorState.PAUSED

    def _fallback_there(self, manifest: ActorManifest) -> bool:
        return manifest.fallback is not None and manifest.fallback not in self._gone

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

    def _now(self) -> int:
        """The clock, kept within what every kernel can count with: zero to 2**63 - 1."""
        return max(0, min(int(self._clock()), _INT_MAX))

    def _record(self, kind: str, fields: Mapping[str, object]) -> j.Event:
        try:
            return self._journal.append(self._now(), kind, fields)
        except Exception as exc:
            self._journal_down()
            raise JournalUnavailable(f"could not record {kind}: {exc}") from exc

    def _keep(self, digest: str, body: object) -> None:
        """Have the journal keep what the next record names by its digest.

        If it cannot, that is the journal failing: nothing is recorded of
        what could not be kept, and nothing done. A journal that keeps
        nothing has no `keep`.
        """
        keep = getattr(self._journal, "keep", None)
        if keep is None:
            return
        try:
            # A copy: what the journal keeps is not what is delivered.
            keep(digest, _plain(body))
        except Exception as exc:
            self._journal_down()
            raise JournalUnavailable(f"could not keep what a record names: {exc}") from exc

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
        self._operator(operator)
        if self.system is not SystemState.JOURNAL_DOWN:
            return
        if self.watchdog.latched or self.watchdog.generation != self._generation:
            # A full stop came during the outage. The run is over; what the
            # outage left unrecorded is written when the next run starts.
            self.system = SystemState.FULL_STOP
            raise StopLatched("a full stop ended this run; reset and start again")
        if journal is not None:
            self._journal = journal
        try:
            while self._down_moves:
                actor_id, was, now = self._down_moves[0]
                self._journal.append(
                    self._now(),
                    j.STOP_EFFECT,
                    {"actor": actor_id, "state": now.value, "was": was.value, "cause": "journal_down", "rule": None},
                )
                self._down_moves.pop(0)
            while self._exits:
                actor_id, reason = self._exits[0]
                self._journal.append(self._now(), j.ACTOR_EXIT, {"actor": actor_id, "reason": reason})
                self._exits.pop(0)
            self._journal.append(self._now(), j.JOURNAL_RECOVERED, {"operator": operator})
        except Exception as exc:
            raise JournalUnavailable(f"journal is still unavailable: {exc}") from exc
        self.system = SystemState.RUNNING
        owed, self._owed = self._owed, []
        for position, stop in enumerate(owed):
            actor_id, level, cause, _ = stop
            try:
                applied = self._apply_stop(*stop)
            except JournalUnavailable:
                self._owed.extend(owed[position + 1 :])
                raise
            if applied:
                continue
            # The outage already stopped the actor at least as firmly. The
            # stop that was decided is still put on the record.
            reason = f"target is already {self.states[actor_id].value}"
            try:
                self._record(j.STOP_REFUSED, {"by": cause, "target": actor_id, "level": level.value, "reason": reason})
            except JournalUnavailable:
                self._owed.extend(owed[position:])
                raise

    # ---- guards ----------------------------------------------------------

    def _serving(self) -> None:
        if self.watchdog.latched or self.watchdog.generation != self._generation:
            # A full stop happened, perhaps through the watchdog alone. Even if
            # its latch has been released since, this run is over. A kernel
            # that has been reset stays ready for its next start.
            if self.system is not SystemState.READY:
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
            state = self.states[actor_id].value
            if actor_id not in self._refused:
                # The first call of an actor that is not running is recorded.
                # Its repeats are not: a stopped actor must not be able to
                # fill the journal.
                self._record(j.DENIED, {"actor": actor_id, "what": "call", "reason": f"actor is {state}"})
                self._refused.add(actor_id)
            raise ActorNotRunning(f"{actor_id!r} is {state}")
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

    def refuse_call(self, actor_id: str) -> None:
        """Put on record a request from an actor that was not written the way requests are written.

        The channel an actor reaches the kernel over calls this when what
        arrived could not be read as a call. It counts as a denial, so an
        actor that keeps sending such requests is bounded like any other.
        """
        self._running(actor_id)
        raise self._deny(actor_id, "call", "request is not well written")

    # ---- budgets ---------------------------------------------------------

    def _tick(self, actor_id: str, counter: str) -> None:
        """Count one attempt. Stops the actor when a budget on that counter is exceeded."""
        if counter not in self._tracked:
            return
        now = self._now()
        # The rules that count against this actor. A rule never stops a protected
        # actor, so none counts against one.
        rules = [
            (index, rule)
            for index, rule in enumerate(self.policy.stops)
            if rule.budget == counter and rule.target in (actor_id, ALL) and self.actors[actor_id].cls not in _PROTECTED
        ]
        # What no rule counts against this actor is not kept: an actor that no budget
        # is on must not be able to make the kernel hold on to every step it ever took.
        # And what is kept is kept only as long as the longest of its own rules.
        if not rules:
            return
        events = self._counters.setdefault((actor_id, counter), deque())
        events.append(now)
        longest = now - max(rule.window_ms for _, rule in rules) * 1_000_000
        while events and events[0] < longest:
            events.popleft()
        due = []
        for index, rule in rules:
            horizon = now - rule.window_ms * 1_000_000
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
        labelled = isinstance(message.labels, (set, frozenset, list, tuple))
        try:
            extra = frozenset(message.labels) if labelled else frozenset()
            labelled = labelled and all(_is_text(label) for label in extra)
        except TypeError:
            labelled = False
        if not labelled:
            raise self._deny(message.sender, "message", "labels are not a set of text", to=message.to)
        if message.to not in self.actors:
            raise self._deny(message.sender, "message", "unknown receiver", to=message.to)
        if not self._deliverable(message.to):
            reason = f"receiver is {self.states[message.to].value}"
            raise self._deny(message.sender, "message", reason, to=message.to)
        carried = self._taint[message.sender] | extra
        rule = self.policy.message_rule_with(message.sender, message.to, message.schema, carried)
        if rule is None:
            about = {"to": message.to, "schema": message.schema}
            # Said apart: no rule at all, or rules that what it carries keeps it from.
            if self.policy.message_rule(message.sender, message.to, message.schema) is None:
                raise self._deny(message.sender, "message", "no rule allows it", **about)
            kept = {
                label
                for r in self.policy.messages
                if message.sender in r.senders and message.to in r.receivers and message.schema == r.schema
                for label in kept_back(r.not_with, carried)
            }
            reason = "what the sender carries is let through by no rule"
            raise self._deny(message.sender, "message", reason, **about, labels=sorted(kept))
        try:
            body = _plain(message.body)
            if not isinstance(body, dict):
                raise TypeError("a body is a table of fields")
            self.policy.schemas[message.schema].validate(body)
        except (KeyError, TypeError, ValueError, SchemaError) as exc:
            raise self._deny(message.sender, "message", f"body rejected: {_why(exc)}", to=message.to) from exc
        fault = self._things_fault(message.sender, message.schema, body)
        if fault is not None:
            raise self._deny(message.sender, "message", f"body rejected: {fault}", to=message.to)

        labels = frozenset(self._taint[message.sender] | extra)
        stamped = Message(message.sender, message.to, message.schema, body, labels)
        digest = stamped.digest()
        self._keep(digest, body)
        fields = {
            "from": stamped.sender,
            "to": stamped.to,
            "schema": stamped.schema,
            "digest": digest,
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
        things = self._things_of(message)
        # The things first, the message last: it is delivered once, with all it names.
        if things:
            # What comes with the bytes comes first: an actor that has the bytes has
            # what they are marked with, whatever becomes of the delivery.
            self._taint[actor_id] |= message.labels
        for digest, _, given in things:
            self._give(actor_id, digest)
            self._record(j.THING_GIVEN, given)
        self._record(
            j.DELIVERED,
            {"to": actor_id, "from": message.sender, "digest": message.digest(), "labels": sorted(message.labels)},
        )
        for digest, (kind, size), _ in things:
            # One that knows the thing already holds it as what it knew it as.
            known = self._holds.setdefault(actor_id, {}).get(digest, (kind, size, True))
            self._holds[actor_id][digest] = (known[0], known[1], True)
        queue.popleft()
        self._taint[actor_id] |= message.labels
        return message

    # ---- things ----------------------------------------------------------
    #
    # A thing is bytes the kernel knows by their digest: an image, a page, a
    # second of sound. The kernel never reads one. An actor comes to hold a
    # thing by having it kept, which a rule must allow, or by being handed a
    # message that names it; a message can name only things its sender holds.
    # What a thing is, is what the one who holds it says: what one actor has
    # kept is nothing another can find out by having the same bytes kept.

    def ask_put(self, actor_id: str, kind: str) -> int:
        """Count an actor's asking to have a thing of this kind kept; give the most bytes its rule allows.

        Whoever reads the actor's file asks this before reading, so that what is
        not allowed is not read.
        """
        self._running(actor_id)
        self._spend(actor_id, "things")
        self._texts(actor_id, "thing", type=kind)
        if not is_media_type(kind):
            raise self._deny(actor_id, "thing", "type is not a media type")
        rule = self.policy.thing_rule(actor_id, kind)
        if rule is None:
            raise self._deny(actor_id, "thing", "no rule allows it", type=kind)
        return self.policy.things[rule].max_bytes

    def kept(self, actor_id: str, digest: str, kind: str, size: int) -> None:
        """Have the kernel know a thing that was read for an actor that asked, and the actor hold it."""
        self._running(actor_id)
        self._texts(actor_id, "thing", digest=digest, type=kind)
        about = {"digest": digest, "type": kind}
        rule = self.policy.thing_rule(actor_id, kind) if is_media_type(kind) else None
        if rule is None:
            raise self._deny(actor_id, "thing", "no rule allows it", **about)
        if not is_digest(digest):
            raise self._deny(actor_id, "thing", "not named by a digest", **about)
        if type(size) is not int or not 0 <= size <= MAX_THING_BYTES:
            raise self._deny(actor_id, "thing", "size is not one a thing can have", **about)
        if size > self.policy.things[rule].max_bytes:
            raise self._deny(actor_id, "thing", "larger than its rule allows", **about)
        # To an actor a thing is of one kind and one size for the whole run, held or given up:
        # a message it sent names what it named. What another holds it as is not asked.
        known = self._holds.get(actor_id, {}).get(digest)
        if known is not None and known[0] != kind:
            raise self._deny(actor_id, "thing", "held as another type", **about)
        if known is not None and known[1] != size:
            raise self._deny(actor_id, "thing", "held with another size", **about)
        self._record(j.THING_KEPT, {"actor": actor_id, "digest": digest, "type": kind, "size": size, "rule": rule})
        self._holds.setdefault(actor_id, {})[digest] = (kind, size, True)

    def put(self, actor_id: str, digest: str, kind: str, size: int) -> None:
        """Both: an actor asks to have a thing kept, and it is."""
        self.ask_put(actor_id, kind)
        self.kept(actor_id, digest, kind, size)

    def drop_thing(self, actor_id: str, digest: str) -> None:
        """Have an actor hold a thing no longer. Those who hold it besides go on holding it."""
        self._running(actor_id)
        self._texts(actor_id, "thing", digest=digest)
        if not self.holds(actor_id, digest):
            raise self._deny(actor_id, "thing", "not held by the actor", digest=digest)
        self._record(j.THING_DROPPED, {"actor": actor_id, "digest": digest})
        # What it held it as is still known: a message it sent before may yet be delivered.
        kind, size, _ = self._holds[actor_id][digest]
        self._holds[actor_id][digest] = (kind, size, False)

    def refuse_thing(self, actor_id: str, reason: str) -> None:
        """Put on record that what an actor asked to have kept could not be read into the store, and why.

        The one who reads an actor's file calls this when the file is not there, is
        not a file, or is larger than it may be. Always raises: the refusal, or why
        it could not be recorded.
        """
        self._running(actor_id)
        if not _is_text(reason):
            raise ScriptError("a reason is text")
        raise self._deny(actor_id, "thing", reason)

    def holds(self, actor_id: str, digest: str) -> bool:
        """Whether an actor holds a thing."""
        known = self._holds.get(actor_id, {}).get(digest) if actor_id in self.actors else None
        return known is not None and known[2]

    def held(self, digest: str) -> bool:
        """Whether a thing is held: by an actor, or by the run for the actor a file that came in is for.

        Or it waits for an operator before it is written out: what waits is kept, though its actor let go of it.
        """
        by_an_actor = any(held[digest][2] for held in self._holds.values() if digest in held)
        return by_an_actor or any(thing["digest"] == digest for thing in self._leaving.values())

    def _things_fault(self, sender: str, schema: str, body: Mapping[str, object]) -> str | None:
        """Why the things a body names cannot be sent by this actor, in fixed words; None if they can."""
        described = self.policy.schemas.get(schema)
        if described is None:
            return "unknown schema"
        held = self._holds.get(sender, {})
        for pattern, digest in described.things(body):
            known = held.get(digest)
            if known is None or not known[2]:
                return "names a thing its sender does not hold"
            if not type_matches(pattern, known[0]):
                return "names a thing of another type"
        return None

    def _give(self, actor_id: str, digest: str) -> None:
        """Have the journal put a thing where the actor can read it.

        If it cannot, that is the journal failing: the thing is not handed
        over, and nothing is recorded of it. A journal that keeps no things
        has no `give`.
        """
        give = getattr(self._journal, "give", None)
        if give is None:
            return
        try:
            give(actor_id, digest)
        except Exception as exc:
            self._journal_down()
            raise JournalUnavailable(f"could not hand a thing over: {exc}") from exc

    def _things_of(self, message: Message) -> list[tuple[str, tuple[str, int], dict[str, object]]]:
        """The things a message names: each once, as its sender holds or held it, with the record of handing it over."""
        given: list[tuple[str, tuple[str, int], dict[str, object]]] = []
        schema = self.policy.schemas.get(message.schema)
        if schema is None or not isinstance(message.body, Mapping):
            return given
        held = self._holds.get(message.sender, {})
        about = message.digest()
        for _, digest in schema.things(message.body):
            known = held.get(digest)
            if known is None or any(digest == seen for seen, _, _ in given):
                continue
            kind, size, _ = known
            fields = {"to": message.to, "from": message.sender, "digest": digest, "type": kind, "size": size}
            given.append((digest, (kind, size), {**fields, "message": about}))
        return given

    # ---- operator actions over a held message ----------------------------

    def _take_held(self, hold_id: int, operator: str) -> _Held:
        self._serving()
        self._operator(operator)
        if not _is_id(hold_id) or hold_id not in self._held:
            raise ScriptError(f"no held message {hold_id}")
        held = self._held[hold_id]
        if not self._deliverable(held.message.to):
            reason = f"receiver is {self.states[held.message.to].value}"
            self._record(j.MESSAGE_REJECTED, {"hold": hold_id, "operator": operator, "reason": reason})
            del self._held[hold_id]
            raise ScriptError(f"held message {hold_id} dropped: {reason}")
        return held

    def approve(self, hold_id: int, operator: str) -> None:
        if _is_id(hold_id) and hold_id in self._leaving:
            return self._let_leave(hold_id, operator)
        held = self._take_held(hold_id, operator)
        self._record(j.MESSAGE_RELEASED, {"hold": hold_id, "operator": operator})
        del self._held[hold_id]
        self._queues[held.message.to].append(held.message)

    def vouch(self, hold_id: int, operator: str, off: Iterable[str]) -> None:
        """An operator lets what is held go and vouches for it: these marks are taken off it.

        A held message is delivered without them, and the one that takes it is not marked with them by
        it; a held thing is written out and recorded as leaving without them. The sender, or the actor
        that asked, carries what it carried. Each mark is one the held message or thing carries and one
        its rule lets be taken off (`vouch`), named once, and at least one is named: otherwise nothing
        is taken off or let go, and what is held stays held. A message that names things is not vouched for.
        """
        self._serving()
        self._operator(operator)
        off = list(off) if isinstance(off, (list, tuple)) else [off]
        self._operator(*off)
        named = sorted(set(off))
        if not named or len(named) != len(off):
            raise ScriptError("vouching names the marks taken off: one or more, each once")
        if _is_id(hold_id) and hold_id in self._leaving:
            thing = self._leaving[hold_id]
            carried, may = list(thing["labels"]), self.policy.files_out[thing["rule"]].vouch  # type: ignore[call-overload,index]
        elif _is_id(hold_id) and hold_id in self._held:
            held = self._held[hold_id]
            carried, may = list(held.message.labels), self.policy.messages[held.rule].vouch
        else:
            raise ScriptError(f"no held message {hold_id}")
        wrong = [
            label
            for label in named
            if label not in carried or not any(label_matches(pattern, label) for pattern in may)
        ]
        if wrong:
            reason = "marks it does not carry, or its rule does not let be taken off"
            raise self._deny(f"operator:{operator}", "vouch", reason, hold=hold_id, labels=wrong)
        if hold_id in self._leaving:
            return self._let_leave_vouched(hold_id, operator, named)
        # A message's things go with it under its marks, and what is shown of a held message is its
        # body, not what the things it names hold: what was not read is not vouched for.
        if self._things_of(self._held[hold_id].message):
            reason = "it names things, and what they hold is not shown to be vouched for"
            raise self._deny(f"operator:{operator}", "vouch", reason, hold=hold_id)
        held = self._take_held(hold_id, operator)
        self._record(j.MESSAGE_VOUCHED, {"hold": hold_id, "operator": operator, "labels": named})
        del self._held[hold_id]
        message = held.message
        left = frozenset(label for label in message.labels if label not in named)
        self._queues[message.to].append(Message(message.sender, message.to, message.schema, message.body, left))

    def reject(self, hold_id: int, operator: str) -> None:
        self._serving()
        self._operator(operator)
        if _is_id(hold_id) and hold_id in self._leaving:
            return self._keep_back(hold_id, operator)
        if not _is_id(hold_id) or hold_id not in self._held:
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
            raise self._deny(f"operator:{operator}", "replace", f"body rejected: {_why(exc)}", hold=hold_id) from exc
        # An operator's version names no thing the sender could not have named.
        fault = self._things_fault(original.sender, original.schema, copy)
        if fault is not None:
            raise self._deny(f"operator:{operator}", "replace", f"body rejected: {fault}", hold=hold_id)
        replaced = Message(original.sender, original.to, original.schema, copy, original.labels)
        now = replaced.digest()
        self._keep(now, copy)
        self._record(
            j.MESSAGE_REPLACED,
            {"hold": hold_id, "operator": operator, "was": original.digest(), "now": now},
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
            if not isinstance(patch, Mapping):
                raise TypeError("a patch is a table of keys")
            copy = _plain(dict(patch))
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "board_patch", f"patch rejected: {_why(exc)}", area=area) from exc
        if rule.mode == "latest" and set(copy) != {"value"}:
            raise self._deny(actor_id, "board_patch", 'a "latest" area holds one key named "value"', area=area)
        labels = sorted(self._taint[actor_id])
        digest = canonical_digest(copy)
        self._keep(digest, copy)
        self._record(
            j.BOARD_PATCH,
            {"actor": actor_id, "area": area, "digest": digest, "labels": labels},
        )
        # Labels belong to the area, not the key: removing a key says something
        # too, so everything a writer brought stays with the area for the run.
        self._area_labels.setdefault(area, set()).update(labels)
        now = self._now()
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
        age = None if entry is None else self._now() - entry[1]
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
            if not isinstance(args, Mapping):
                raise TypeError("arguments are a table")
            plain_args = _plain(dict(args))
            digest = canonical_digest(plain_args)
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "tool_call", f"arguments rejected: {_why(exc)}", tool=tool) from exc
        # The label is given when the call is authorised, not when a result is
        # reported: the actor may read the result without ever telling the kernel.
        labels = [f"{UNTRUSTED_PREFIX}tool:{tool}"] if self.policy.tools[rule].returns_untrusted else []
        call_id = self._next_id
        self._keep(digest, plain_args)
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
        call = self._calls.get(call_id) if _is_id(call_id) else None
        if call is None or call.actor != actor_id:
            # A value that cannot name a call is not put on the record as if it could.
            named = call_id if _is_id(call_id) else None
            raise self._deny(actor_id, "tool_result", "no such open call of this actor", call=named)
        try:
            plain_result = _plain(result)
            digest = canonical_digest(plain_result)
        except (TypeError, ValueError) as exc:
            raise self._deny(actor_id, "tool_result", f"result rejected: {_why(exc)}", call=call_id) from exc
        untrusted = self.policy.tools[call.rule].returns_untrusted
        labels = [f"{UNTRUSTED_PREFIX}tool:{call.tool}"] if untrusted else []
        self._keep(digest, plain_result)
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
                self._refused.discard(actor_id)
                # A resumed actor starts its budgets afresh; otherwise the same
                # old attempts would pause it again on its next call.
                for key in [key for key in self._counters if key[0] == actor_id]:
                    del self._counters[key]

    def name_model(
        self, actor_id: str, name: str, digest: str, size: int, checked: str, origin: str | None = None
    ) -> None:
        """A model's file that an actor works from is named on the record.

        By its SHA-256, its name, its length, and how it was held to that
        SHA-256 as the run began (`checked`: "sha256" if the file was read
        whole, "size-and-date" if it was found to be as long and as old as
        when its SHA-256 was last reckoned). `origin` is the address it was
        fetched from, if what fetched it wrote one down.

        This is told to the kernel by whoever starts the actors; no actor
        can say it. It changes nothing but the record.
        """
        self._serving()
        self._operator(actor_id, name, digest, checked, "" if origin is None else origin)
        if actor_id not in self.actors:
            raise ScriptError(f"no actor named {actor_id!r}")
        named = 1 <= len(name) <= MODEL_NAME_AT_MOST
        origin_ok = origin is None or 1 <= len(origin) <= MODEL_FROM_AT_MOST
        sized = type(size) is int and 0 <= size <= _INT_MAX
        if not (named and origin_ok and is_digest(digest) and sized and checked in MODEL_CHECKS):
            raise ScriptError("a model is named by a name, a SHA-256, a length and how it was checked")
        self._record(
            j.MODEL_NAMED,
            {"actor": actor_id, "checked": checked, "digest": digest, "from": origin, "name": name, "size": size},
        )

    def actor_exit(self, actor_id: str, reason: str) -> None:
        """The process of an actor ended, and the kernel had not ended it.

        This is told to the kernel by whoever holds the processes; no actor can
        say it. The actor is stopped from here on, whatever it was and whatever
        its class: it is not there, to be stopped again or to be switched to.
        If the journal cannot be written, or a full stop has ended the run,
        the actor is stopped all the same, and the exit is recorded when the
        journal is back, or when the next run starts.
        """
        self._operator(actor_id, reason)
        later: Exception | None = None
        try:
            self._serving()
        except (JournalUnavailable, StopLatched) as exc:
            later = exc
        except ScriptError as exc:
            if self.system is not SystemState.READY:
                raise
            later = exc  # ready for a start that has not been made, or that failed
        if actor_id not in self.actors:
            raise ScriptError(f"no actor named {actor_id!r}")
        if later is not None and actor_id not in self.states:
            # No run is going on: a start failed, or none was made. The process
            # ended all the same, and the next run that starts says so.
            if not isinstance(later, JournalUnavailable) and actor_id not in self._gone:
                self._gone.add(actor_id)
                self._exits.append((actor_id, reason))
            raise later
        if self.states[actor_id] in (ActorState.STOPPED, ActorState.KILLED):
            return  # the kernel ended it, and said so then
        self.states[actor_id] = ActorState.STOPPED
        self._queues[actor_id].clear()
        self._gone.add(actor_id)
        self.watchdog.forget(actor_id)
        if later is not None:
            # Owed only while the run's end has not been recorded: nothing
            # of a run is written after its last record.
            if self._open:
                self._exits.append((actor_id, reason))
            # With the journal out the rule holds all the same; a full stop
            # is in effect already if that is what `later` says.
            if isinstance(later, JournalUnavailable):
                self._fallback_ended(actor_id)
            raise later
        try:
            self._record(j.ACTOR_EXIT, {"actor": actor_id, "reason": reason})
        except JournalUnavailable:
            self._exits.append((actor_id, reason))
            raise
        finally:
            self._fallback_ended(actor_id)

    def _fallback_ended(self, actor_id: str) -> None:
        """A fallback actor's process ended while an actor a stop can reach was still there.

        What the rules count on to take over is gone, so everything is
        stopped. With no such actor left the run is closing, and a fallback
        that ends then is part of that.
        """
        if self.actors[actor_id].cls is not ActorClass.FALLBACK:
            return
        if any(
            manifest.cls not in _PROTECTED and self.states[name] not in (ActorState.STOPPED, ActorState.KILLED)
            for name, manifest in self.actors.items()
        ):
            self.full_stop(*FALLBACK_ENDED)

    def step(self, actor_id: str) -> None:
        """An actor asks whether it may take the next step of its own work.

        For a language model that is the next token. A step that may be taken leaves
        nothing on the record. It is counted, so a budget on "steps" stops the actor
        between two of them.
        """
        self._running(actor_id)
        self._spend(actor_id, "steps")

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
        if manifest.cls in _PROTECTED or actor_id in self._gone:
            return False
        before = self.states[actor_id]
        after = {
            StopLevel.PAUSE: ActorState.PAUSED,
            StopLevel.STOP: ActorState.STOPPED,
            StopLevel.SWITCH: ActorState.SWITCHED,
            StopLevel.EMERGENCY: ActorState.KILLED,
        }[level]
        if after is ActorState.SWITCHED and not self._fallback_there(manifest):
            # Nothing to switch to; freezing is the safe reading. The level
            # asked for is kept as it was asked, in case the stop is owed.
            after = ActorState.PAUSED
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

    # ---- the end of a run -------------------------------------------------

    def end_run(self, how: str) -> None:
        """The run is over, and how it ended: the last record of a run.

        Whoever carries the run out says so, when every actor's process has
        ended; no actor can. A journal with a run in it that has no such
        record shows a run that was cut off.

        From a run that was going on, the system becomes ready: nothing more
        is served until a start. After a full stop the record is added and
        the stop stays in effect; a record of the stop still owed comes
        first. With the journal out there is nothing to add it to.
        """
        self._operator(how)
        # A full stop that came through the watchdog alone is taken up
        # first, as every call takes it up: the run did not end in order.
        stopped = self.watchdog.latched or self.watchdog.generation != self._generation
        if stopped and self.system is not SystemState.READY:
            self.system = SystemState.FULL_STOP
        # Who was still there when the run was ended, and was ended with it.
        # After a full stop that is who the stop spared: everyone else it ended.
        after_stop = self.system is SystemState.FULL_STOP
        there = [
            actor_id
            for actor_id, manifest in self.actors.items()
            if self.states.get(actor_id) not in (None, ActorState.STOPPED, ActorState.KILLED)
            and (not after_stop or manifest.cls in _PROTECTED)
        ]
        ended = {"how": how, "run": self._run, "ended_with_it": there}
        if self.system is SystemState.RUNNING:
            self._record(j.RUN_ENDED, ended)
            self.system = SystemState.READY
            self._open = False
            return
        if self.system is SystemState.FULL_STOP and self._open:
            now = self._now()
            try:
                while self.watchdog.pending:
                    self._journal.append(now, j.FULL_STOP, self.watchdog.pending[0].as_fields())
                    self.watchdog.pending.pop(0)
                self._journal.append(now, j.RUN_ENDED, ended)
            except Exception as exc:
                raise JournalUnavailable(f"could not record the end of the run: {exc}") from exc
            self._open = False
            return
        if self.system is SystemState.JOURNAL_DOWN:
            raise JournalUnavailable("the journal is unavailable: the end of the run is not recorded")
        raise ScriptError("no run is going on")

    # ---- the full manual stop --------------------------------------------

    def full_stop(self, operator: str, via: str = "interface") -> None:
        """Stop everything now. Does not wait for the journal and cannot be refused."""
        # The stop is never refused over how it was asked for: a name that
        # cannot be recorded is replaced, and the stop goes ahead.
        operator = operator if _is_text(operator) else _NOT_TEXT
        via = via if _is_text(via) else _NOT_TEXT
        self.watchdog.full_stop(operator, via)
        self.system = SystemState.FULL_STOP
        try:
            self._journal.append(self._now(), j.FULL_STOP, self.watchdog.pending[-1].as_fields())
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
            self._journal.append(self._now(), j.FULL_STOP_RESET, {"operator": operator})
        except Exception as exc:
            raise JournalUnavailable(f"could not record the reset; the stop stays in effect: {exc}") from exc
        self.watchdog.reset()
        self.system = SystemState.READY
        # The run the stop ended is over, whether or not its end was said.
        self._open = False
