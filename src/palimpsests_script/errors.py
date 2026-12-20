"""Exception types raised by the kernel and its parts."""

from __future__ import annotations


class ScriptError(Exception):
    """Base class for every error this package raises."""


class ManifestError(ScriptError):
    """An actor manifest is malformed."""


class PolicyError(ScriptError):
    """A policy file is malformed, or failed the pre-run check."""


class PolicyDenied(ScriptError):
    """The policy does not allow the requested action.

    The denial has already been written to the journal when this is raised.
    """

    def __init__(self, what: str, reason: str) -> None:
        super().__init__(f"{what}: {reason}")
        self.what = what
        self.reason = reason


class SchemaError(ScriptError):
    """A message or patch body does not match its declared schema."""


class JournalUnavailable(ScriptError):
    """The journal could not be written, so the kernel refuses to proceed."""


class StopLatched(ScriptError):
    """A full manual stop is in effect; nothing runs until an operator resets it."""


class ActorNotRunning(ScriptError):
    """The actor is paused, stopped, switched out or killed."""
