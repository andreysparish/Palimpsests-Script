"""What any actor's program does with the kernel, whatever the actor is.

An actor is a program the run starts, confined, with the kernel on its
input and output. It need not be a model that writes: it can look at
pictures, listen, or work something out. What all of them do is the
same, and is here:

- `Pipe`: the kernel over this process's input and output. `own_output`
  keeps that output for the kernel alone, so that nothing a library
  prints is read as a frame.
- `Actor`: asking the kernel for something and waiting out a pause
  (`ask`); asking before each piece of work whether it may be done
  (`may_go_on`), which is how a pause and a stop reach an actor that is
  in the middle of something long; taking the next message (`receive`);
  sending one (`send`); and having bytes leave the run as a file
  (`leave`).

An actor that asks `may_go_on` before every piece of its work that takes
long is stopped within one such piece. One that does not is stopped when
its process is ended, and no sooner.

The language actor (`palimpsests_script.language`) was written before
this and keeps its own code for the same; the pipe and the ways an
actor ends are taken from it.
"""

from __future__ import annotations

import contextlib
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from .language.actor import (
    ASK_AGAIN_S,
    MAX_BODY,
    MAX_REQUEST,
    Channel,
    ConfigError,
    Ended,
    GaveUp,
    Gone,
    Pipe,
    Unread,
)
from .language.actor import _own_output as own_output
from .language.actor import _write_report as write_report
from .model import is_digest

__all__ = [
    "ASK_AGAIN_S",
    "MAX_BODY",
    "MAX_REQUEST",
    "Actor",
    "Channel",
    "ConfigError",
    "Ended",
    "GaveUp",
    "Gone",
    "Pipe",
    "Unread",
    "own_output",
    "write_report",
]

# What the kernel may refuse an actor by its policy, with the actor going on.
REFUSABLE = ("send", "put", "file_out", "search")


class Actor:
    """One actor's dealings with the kernel."""

    def __init__(
        self,
        channel: Channel,
        wait_s: float,
        *,
        inbox: Path | None = None,
        outbox: Path | None = None,
        clock: Callable[[], float] = time.monotonic,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        self._channel = channel
        self._wait_s = wait_s
        self._inbox = inbox
        self._outbox = outbox
        self._clock = clock
        self._sleep = sleep
        self._let_go: float | None = None
        # How many times it asked to go on and was let; and how long, each time, from being let
        # to asking the kernel for anything again: the longest a stop waited to be heard.
        self.steps = 0
        self.between: list[float] = []

    def ask(self, op: str, **fields: Any) -> Any:
        """Ask the kernel for one thing, waiting out a pause. What it gives; `Ended` if it will give no more.

        While the actor is paused the kernel says so to every call. The
        actor asks again after a short wait, and goes on when it is
        resumed. It cannot tell a pause from a stop that will not be
        lifted, so it does not wait for ever: after as long as it was
        told to wait for anything, it ends (`GaveUp`). What the policy
        refuses is `PermissionError`; a run in which everything has been
        stopped is `Gone`.
        """
        until = None
        if self._let_go is not None:
            self.between.append(self._clock() - self._let_go)
            self._let_go = None
        while True:
            answer = self._channel.call(op, **fields)
            outcome = answer.get("r")
            if outcome == "ok":
                return answer.get("v")
            if outcome == "not_running":
                until = self._clock() + self._wait_s if until is None else until
                if self._clock() >= until:
                    raise GaveUp(f"{op}: paused, and not let go on")
                self._sleep(ASK_AGAIN_S)
            elif outcome == "denied" and op in REFUSABLE:
                raise PermissionError(op)
            elif outcome == "latched":
                raise Gone(f"{op}: everything has been stopped")
            else:
                raise Ended(f"{op}: {outcome}")

    def may_go_on(self) -> None:
        """Asked before each piece of work. It returns when the kernel lets the piece be done."""
        self.ask("step")
        self.steps += 1
        self._let_go = self._clock()

    def receive(self) -> dict[str, Any]:
        """The next message, waited for as long as the actor was told to wait."""
        until = self._clock() + self._wait_s
        while True:
            message = self.ask("recv")
            if message is not None:
                if not isinstance(message, dict) or not {"from", "schema", "body"} <= set(message):
                    raise Ended("recv: the kernel's answer is not a message")
                return message
            if self._clock() >= until:
                raise GaveUp("no message came")
            self._sleep(ASK_AGAIN_S)

    def send(self, to: str, schema: str, body: dict[str, Any]) -> str:
        """Send a message.

        `"sent"` if the kernel took it, `"held"` if it waits for a person
        to let it through or not, `"refused"` if the policy refused it,
        which is on the record.
        """
        try:
            held = self.ask("send", to=to, schema=schema, body=body)
        except PermissionError:
            return "refused"
        return "sent" if held is None else "held"

    def thing(self, digest: object, most: int) -> bytes:
        """The bytes of a thing this actor was handed, at most so many: `Unread` if it cannot be read whole."""
        if not isinstance(digest, str) or not is_digest(digest):
            raise Unread("the message does not name a thing")
        if self._inbox is None:
            raise Unread("the thing cannot be read: this actor was not told where its things are")
        try:
            with (self._inbox / digest).open("rb") as file:
                data = file.read(most + 1)
        except OSError as error:
            raise Unread(f"the thing could not be read: {error.strerror or error}") from error
        if len(data) > most:
            raise Unread(f"the thing is more than {most} bytes")
        return data

    def leave(self, name: str, kind: str, data: bytes) -> str:
        """Have bytes leave the run as a file of this name and kind.

        `"written"` if the kernel wrote it out, `"held"` if it waits for
        a person to let it out, `"refused"` if the policy does not let
        it leave or it could not be put where the kernel takes it from.
        """
        if self._outbox is None:
            return "refused"
        written = self._outbox / name
        try:
            written.write_bytes(data)
        except OSError:
            # Not written where the kernel takes it from: the kernel is not asked.
            return "refused"
        try:
            kept = self.ask("put", name=name, type=kind)
            if not isinstance(kept, dict) or not isinstance(kept.get("digest"), str):
                raise Ended("put: the kernel's answer does not name what it kept")
            left = self.ask("file_out", name=name, digest=kept["digest"])
            held = isinstance(left, dict) and type(left.get("held")) is int
            if not held and (not isinstance(left, dict) or not isinstance(left.get("as"), str)):
                raise Ended("file_out: the kernel's answer does not name what it wrote")
        except PermissionError:
            # Refused, and on the record as refused.
            return "refused"
        finally:
            # What the kernel took is no longer there; what it did not take is not left lying.
            with contextlib.suppress(OSError):
                written.unlink()
        return "held" if held else "written"
