"""Files: what comes into a run from outside as a file, and what leaves it as one.

A file that comes into a run is a thing nobody in the run has kept. A rule
says which actor it is for, and it is handed to that actor as a message
from `@in`, marked as data from outside. A rule may name a converter: the
file then comes in as what that made of it, and the kernel is told of
both by whoever ran it. An actor that holds a thing may ask for it to be
written out under a name, which a rule must allow. What is written out is
recorded with what its actor was marked with at the time.

These are the kernel's own calls, kept in a file of their own only to keep
`kernel.py` small: `Kernel` is made of this class.
"""

from __future__ import annotations

import unicodedata
from typing import TYPE_CHECKING

from . import journal as j
from .errors import JournalUnavailable, ScriptError
from .model import (
    MAX_THING_BYTES,
    UNTRUSTED_PREFIX,
    Message,
    is_digest,
    is_file_name,
    is_media_type,
    is_out_name,
    is_unseen,
    type_matches,
)
from .policy import kept_back

if TYPE_CHECKING:
    from .kernel import Kernel

# Who a file that came in is from: no actor has this name.
INTAKE = "@in"
# The most bytes of a reason the kernel is told and does not judge.
MAX_TOLD = 200


class Files:
    """The calls of the kernel that are about files."""

    def arrive(self: Kernel, name: str, digest: str, kind: str, size: int) -> str:
        """A file has come in: know it, and hand it to the actor the policy says it is for. Gives that actor."""
        return self._arrived(name, digest, kind, size, None)

    def arrive_made(self: Kernel, name: str, digest: str, kind: str, size: int, came: tuple[str, str, int]) -> str:
        """A file has come in and was made into something else by the converter its rule names.

        The digest, the kind and the size are those of what was made; `came` is the file as it came: its
        digest, what it was taken for, its size. Gives the actor the file is for.
        """
        return self._arrived(name, digest, kind, size, came)

    def refuse_file(self: Kernel, name: str, kind: str, reason: str) -> None:
        """Put on record that a file that came in was not taken, for a reason the kernel does not judge.

        Always raises: the refusal, or why it could not be recorded.
        """
        self._serving()
        if not all(self._is_text(text) for text in (name, kind, reason)):
            raise ScriptError("a file's name and type and a reason are text")
        # Recorded as told, not as the kernel's own refusal of a file: the two are not to be taken for each other.
        plain = 1 <= len(reason.encode("utf-8")) <= MAX_TOLD and not any(
            unicodedata.category(c) == "Cc" or is_unseen(c) for c in reason
        )
        if not is_file_name(name) or not is_media_type(kind) or not plain:
            raise ScriptError(
                "a file not taken is named and typed as a file is, for a reason that is a line of plain text"
            )
        raise self._deny(INTAKE, "file_told", reason, name=name, type=kind)

    def _arrived(self: Kernel, name: str, digest: str, kind: str, size: int, came: tuple[str, str, int] | None) -> str:
        self._serving()
        if came is not None and not (isinstance(came, tuple) and len(came) == 3):
            raise ScriptError("what a file was made from is its digest, its type and its size")
        texts = (name, digest, kind, *(came[:2] if came is not None else ()))
        if not all(self._is_text(text) for text in texts):
            raise ScriptError("a file's name, digest and type are text")
        # What is asked of the file itself comes before what is asked of its bytes:
        # whoever reads files in can ask about one it has not read.
        # The file is the one that came, and a refusal names it as it came:
        # with the type it was taken for, whatever was made of it.
        came_as, came_size = (came[1], came[2]) if came is not None else (kind, size)
        about = {"name": name, "type": came_as}
        if not is_file_name(name):
            raise self._deny(INTAKE, "file", "not named as one file is", **about)
        if not is_media_type(came_as):
            raise self._deny(INTAKE, "file", "type is not a media type", **about)
        if type(came_size) is not int or not 0 <= came_size <= MAX_THING_BYTES:
            raise self._deny(INTAKE, "file", "size is not one a thing can have", **about)
        # And of what was made of it, if anything was.
        if came is not None and not is_media_type(kind):
            raise self._deny(INTAKE, "file", "made into what is not a media type", **about)
        if came is not None and (type(size) is not int or not 0 <= size <= MAX_THING_BYTES):
            raise self._deny(INTAKE, "file", "made with a size no thing can have", **about)
        # The rule is the one that takes the file as it came.
        rule = self.policy.file_in_rule(came_as, came_size)
        if rule is None:
            raise self._deny(INTAKE, "file", "no rule allows it", **about)
        # A file whose rule names a converter comes in as what that makes of it, and no other does.
        made = self.policy.files_in[rule].made
        fault = None
        if made is not None and came is None:
            fault = "is to be made into something else first, and was not"
        elif made is None and came is not None:
            fault = "is not to be made into anything else"
        elif made is not None and came is not None:
            if made[1] != kind:
                fault = "made into another type than its rule says"
            elif size > made[2]:
                fault = "made larger than its rule allows"
            elif not is_digest(came[0]):
                fault = "made from what is not named by a digest"
        if fault is not None:
            raise self._deny(INTAKE, "file", fault, **about)
        if not is_digest(digest):
            raise self._deny(INTAKE, "file", "not named by a digest", **about)
        to, schema = self.policy.files_in[rule].to, self.policy.files_in[rule].schema
        if to not in self.actors:  # pragma: no cover - a run with such a rule does not start
            raise self._deny(INTAKE, "file", "unknown receiver", **about)
        if not self._deliverable(to):
            raise self._deny(INTAKE, "file", f"receiver is {self.states[to].value}", **about)
        # To the run a file is of one kind and one size, as a thing is to an actor.
        known = self._holds.get(INTAKE, {}).get(digest)
        if known is not None and known[0] != kind:
            raise self._deny(INTAKE, "file", "held as another type", **about)
        if known is not None and known[1] != size:
            raise self._deny(INTAKE, "file", "held with another size", **about)
        body = {"name": name, "file": digest}
        # What comes from outside the run is marked as that.
        # And as what its rule says besides.
        labels = self.policy.files_in[rule].labels | {UNTRUSTED_PREFIX + INTAKE}
        message = Message(INTAKE, to, schema, body, frozenset(labels))
        named = message.digest()
        self._keep(named, body)
        entered = {"digest": digest, "type": kind, "size": size, "name": name, "to": to, "rule": rule}
        if made is not None and came is not None:
            entered |= {"by": made[0], "from_digest": came[0], "from_type": came[1], "from_size": came[2]}
        self._record(j.THING_ENTERED, {**entered, "message": named})
        self._holds.setdefault(INTAKE, {})[digest] = (kind, size, True)
        self._queues[to].append(message)
        return to

    def emit(self: Kernel, actor_id: str, name: str, digest: str) -> str | int:
        """Have a thing an actor holds written out as a file under a name.

        Gives the name it was written under, or the number it is held under when its rule holds
        it for an operator: nothing is written then until an operator lets it go (`approve`),
        and nothing ever if one does not (`reject`).
        """
        self._running(actor_id)
        self._spend(actor_id, "files_out")
        self._texts(actor_id, "file", name=name, digest=digest)
        if not is_out_name(name):
            raise self._deny(actor_id, "file", "not named as a file written out is", digest=digest)
        known = self._holds.get(actor_id, {}).get(digest)
        if known is None or not known[2]:
            raise self._deny(actor_id, "file", "not held by the actor", digest=digest)
        kind, size, _ = known
        carried = self._taint[actor_id]
        rule = self.policy.file_out_rule_with(actor_id, kind, size, carried)
        if rule is None:
            # Said apart: no rule for the kind at all, none that takes one so large, or rules that
            # what the actor carries keeps it from.
            if self.policy.file_out_rule(actor_id, kind, size) is not None:
                kept = {
                    label
                    for r in self.policy.files_out
                    if actor_id in r.actors and size <= r.max_bytes and any(type_matches(p, kind) for p in r.types)
                    for label in kept_back(r.not_with, carried)
                }
                reason = "what the actor carries is let out by no rule"
                raise self._deny(actor_id, "file", reason, digest=digest, type=kind, labels=sorted(kept))
            some = self.policy.file_out_rule(actor_id, kind, 0) is not None
            reason = "larger than its rule allows" if some else "no rule allows it"
            raise self._deny(actor_id, "file", reason, digest=digest, type=kind)
        # What the actor carries now: what it comes to carry while the thing waits is not the thing's.
        thing = {"actor": actor_id, "digest": digest, "name": name, "type": kind, "size": size}
        thing = {**thing, "labels": sorted(carried), "rule": rule}
        if self.policy.files_out[rule].hold:
            hold_id = self._next_id
            self._record(j.FILE_OUT_HELD, {**thing, "hold": hold_id})
            self._next_id += 1
            self._leaving[hold_id] = thing
            return hold_id
        return self._write_out(thing, None)

    def leaving(self: Kernel) -> dict[int, dict[str, object]]:
        """The things that wait for an operator before they are written out: each by the number of its hold."""
        return {hold: dict(thing) for hold, thing in self._leaving.items()}

    def _let_leave(self: Kernel, hold_id: int, operator: str) -> None:
        """An operator lets a held thing be written out: as it was asked for, whatever became of the actor since."""
        self._serving()
        self._operator(operator)
        self._write_out(self._leaving[hold_id], (hold_id, operator))
        self._leaving.pop(hold_id, None)

    def _keep_back(self: Kernel, hold_id: int, operator: str) -> None:
        """An operator does not let a held thing be written out."""
        self._record(j.FILE_OUT_REJECTED, {"hold": hold_id, "operator": operator, "reason": "operator"})
        del self._leaving[hold_id]

    def _let_leave_vouched(self: Kernel, hold_id: int, operator: str, off: list[str]) -> None:
        """The same, with an operator's word for it: these marks are taken off what is recorded of the thing."""
        thing = dict(self._leaving[hold_id])
        thing["labels"] = [label for label in thing["labels"] if label not in off]  # type: ignore[union-attr]
        self._write_out(thing, (hold_id, operator), off)
        self._leaving.pop(hold_id, None)

    def _write_out(
        self: Kernel, thing: dict[str, object], released: tuple[int, str] | None, off: list[str] | None = None
    ) -> str:
        """Write a thing out and record that it left; before that, if it was held, who let it go and took what off."""
        name = str(thing["name"])
        leave = getattr(self._journal, "leave", None)
        written = name
        if leave is not None:
            try:
                written = leave(thing["actor"], thing["digest"], name)
            except Exception as exc:
                if released is not None:
                    # Let go by an operator, and not there to be written or with nowhere to be written
                    # to: it is held no longer, and that is on the record. The run goes on.
                    reason = "could not be written out"
                    rejected = {"hold": released[0], "operator": released[1], "reason": reason}
                    self._record(j.FILE_OUT_REJECTED, rejected)
                    del self._leaving[released[0]]
                    raise ScriptError(f"held thing {released[0]} dropped: {reason}") from exc
                self._journal_down()
                raise JournalUnavailable(f"could not write a thing out: {exc}") from exc
        if released is not None and off:
            self._record(j.FILE_OUT_VOUCHED, {"hold": released[0], "operator": released[1], "labels": off})
        elif released is not None:
            self._record(j.FILE_OUT_RELEASED, {"hold": released[0], "operator": released[1]})
        self._record(j.THING_LEFT, {**thing, "as": written})
        # On the record first, to be seen after.
        let_be_seen = getattr(self._journal, "left_as", None)
        if let_be_seen is not None:
            try:
                let_be_seen(written)
            except Exception as exc:
                self._journal_down()
                raise JournalUnavailable(f"could not write a thing out: {exc}") from exc
        return written
