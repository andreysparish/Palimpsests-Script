"""The journal seam.

The kernel writes every decision through a `Journal` before it acts on it. A
journal's `append` must not return until the event is durable; if it raises,
the kernel stops serving.

The journals here are development sinks. `FileJournal` is plain JSON lines and
is NOT a tamper-evident log: it has no hash chain and proves nothing about
integrity. The production binding writes PALA-1 records through the Palimpsests
library and is added once the event vocabulary below has a profile to map to.
"""

from __future__ import annotations

import json
import os
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol

from .model import canonical_digest

# Event kinds. Names, not numbers: numbering belongs to the wire profile.
POLICY_LOADED = "policy_loaded"
ACTOR_STARTED = "actor_started"
MESSAGE = "message"
DELIVERED = "delivered"
MESSAGE_HELD = "message_held"
MESSAGE_RELEASED = "message_released"
MESSAGE_REJECTED = "message_rejected"
MESSAGE_REPLACED = "message_replaced"
DENIED = "denied"
BOARD_PATCH = "board_patch"
BOARD_READ = "board_read"
TOOL_CALL = "tool_call"
TOOL_RESULT = "tool_result"
SEARCH_ASKED = "search_asked"
SEARCH_ANSWERED = "search_answered"
SEARCH_FAILED = "search_failed"
QUERY_ASKED = "query_asked"
QUERY_ANSWERED = "query_answered"
QUERY_FAILED = "query_failed"
SIGNAL = "signal"
STOP_REQUEST = "stop_request"
STOP_REFUSED = "stop_refused"
STOP_EFFECT = "stop_effect"
RESUMED = "resumed"
MODEL_NAMED = "model_named"
FULL_STOP = "full_stop"
FULL_STOP_RESET = "full_stop_reset"
JOURNAL_RECOVERED = "journal_recovered"
ACTOR_EXIT = "actor_exit"
RUN_ENDED = "run_ended"
THING_KEPT = "thing_kept"
THING_GIVEN = "thing_given"
THING_DROPPED = "thing_dropped"
THING_ENTERED = "thing_entered"
THING_LEFT = "thing_left"
FILE_OUT_HELD = "file_out_held"
FILE_OUT_RELEASED = "file_out_released"
FILE_OUT_REJECTED = "file_out_rejected"
MESSAGE_VOUCHED = "message_vouched"
FILE_OUT_VOUCHED = "file_out_vouched"


@dataclass(frozen=True)
class Event:
    seq: int
    ts_ns: int
    kind: str
    fields: Mapping[str, object]

    def as_dict(self) -> dict[str, object]:
        return {"seq": self.seq, "ts_ns": self.ts_ns, "kind": self.kind, **self.fields}


class Journal(Protocol):
    def append(self, ts_ns: int, kind: str, fields: Mapping[str, object]) -> Event:
        """Record one event durably, or raise."""
        ...


class MemoryJournal:
    """Keeps events in a list. For tests and for the demo."""

    def __init__(self) -> None:
        self.events: list[Event] = []
        self.kept: dict[str, object] = {}

    def append(self, ts_ns: int, kind: str, fields: Mapping[str, object]) -> Event:
        event = Event(len(self.events), ts_ns, kind, dict(fields))
        self.events.append(event)
        return event

    def keep(self, digest: str, body: object) -> None:
        """Keep what the next record names by its digest."""
        if canonical_digest(body) != digest:
            raise ValueError("not the digest of what was given to keep")
        self.kept[digest] = body

    def kinds(self) -> list[str]:
        return [event.kind for event in self.events]


class FileJournal:
    """JSON lines, flushed and synced before `append` returns. Not tamper-evident.

    After any failed write the journal refuses further appends: the file may
    hold a line the caller was told had failed, and only reopening it settles
    what the next sequence number is.
    """

    def __init__(self, path: str | Path) -> None:
        self._path = Path(path)
        self._seq = 0
        self._broken = False
        torn = False
        if self._path.exists():
            data = self._path.read_bytes()
            self._seq = data.count(b"\n")
            torn = bool(data) and not data.endswith(b"\n")
        self._handle = open(self._path, "a", encoding="utf-8")  # noqa: SIM115 - held open for the run
        if torn:
            # Close off a line cut short by a crash. It stays in the file as it is,
            # unparseable, and takes a sequence number so later ones are unique.
            self._handle.write("\n")
            self._handle.flush()
            self._seq += 1

    def append(self, ts_ns: int, kind: str, fields: Mapping[str, object]) -> Event:
        if self._broken:
            raise OSError("journal failed earlier; reopen it")
        event = Event(self._seq, ts_ns, kind, dict(fields))
        # Rendered in full before anything is written: an event that cannot be
        # rendered is refused and leaves the file, and the journal, as they were.
        line = json.dumps(event.as_dict(), sort_keys=True, ensure_ascii=False) + "\n"
        line.encode("utf-8")
        try:
            self._handle.write(line)
            self._handle.flush()
            os.fsync(self._handle.fileno())
        except Exception:
            self._broken = True
            raise
        self._seq += 1
        return event

    def close(self) -> None:
        self._handle.close()
