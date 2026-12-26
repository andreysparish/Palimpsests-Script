"""Palimpsests Scriptor: a kernel for several AI models working together under control."""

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
from .journal import Event, FileJournal, Journal, MemoryJournal
from .kernel import ActorState, Kernel, SystemState
from .model import ActorClass, ActorManifest, Message, OnStop, Schema, load_manifest, parse_manifest
from .policy import Finding, Policy, StopLevel, check, load_policy, parse_policy
from .watchdog import FullStopReport, Watchdog

__version__ = "0.2.0.dev0"

__all__ = [
    "ActorClass",
    "ActorManifest",
    "ActorNotRunning",
    "ActorState",
    "Event",
    "FileJournal",
    "Finding",
    "FullStopReport",
    "Journal",
    "JournalUnavailable",
    "Kernel",
    "ManifestError",
    "MemoryJournal",
    "Message",
    "OnStop",
    "Policy",
    "PolicyDenied",
    "PolicyError",
    "Schema",
    "SchemaError",
    "ScriptError",
    "StopLatched",
    "StopLevel",
    "SystemState",
    "Watchdog",
    "__version__",
    "check",
    "load_manifest",
    "load_policy",
    "parse_manifest",
    "parse_policy",
]
