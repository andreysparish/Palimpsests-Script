"""Actors, messages and message schemas.

An actor is one process running one model or one deterministic function. The
kernel knows actors only through their manifests: what class they are, which
typed ports they have, and what a stop means for them.
"""

from __future__ import annotations

import enum
import hashlib
import json
import re
import tomllib
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path

from .errors import ManifestError, SchemaError


class ActorClass(enum.Enum):
    DELIBERATIVE = "deliberative"  # a language model; stops between tokens
    REACTIVE = "reactive"  # a fast decision loop; stops between steps
    PERCEPTION = "perception"  # video or audio; stops between frames
    TOOL = "tool"  # deterministic code
    FALLBACK = "fallback"  # simple deterministic controller, never stopped by actors
    OPERATOR = "operator"  # a human, through the interface


class OnStop(enum.Enum):
    HALT = "halt"  # freeze at the actor's own boundary
    HOLD = "hold"  # keep emitting the last safe value
    SWITCH = "switch"  # hand control to the fallback actor


UNTRUSTED_PREFIX = "untrusted:"

# Ids carry no colon, so "operator:x", "untrusted:x" and the like can never be an actor.
_ID = re.compile(r"[a-z0-9][a-z0-9_-]*")

_FIELD_TYPES: dict[str, type | tuple[type, ...]] = {
    "str": str,
    "int": int,
    "bool": bool,
    "list": list,
    "dict": dict,
}


@dataclass(frozen=True)
class Schema:
    """A flat description of a message body: field name to type name."""

    name: str
    fields: Mapping[str, str]

    def __post_init__(self) -> None:
        for key, type_name in self.fields.items():
            if type_name not in _FIELD_TYPES:
                raise SchemaError(f"schema {self.name!r}: field {key!r} has unknown type {type_name!r}")

    def validate(self, body: Mapping[str, object]) -> None:
        missing = sorted(set(self.fields) - set(body))
        extra = sorted(set(body) - set(self.fields))
        if missing or extra:
            raise SchemaError(f"schema {self.name!r}: missing {missing}, unexpected {extra}")
        for key, type_name in self.fields.items():
            value = body[key]
            expected = _FIELD_TYPES[type_name]
            # bool is an int in Python; an int field must not accept True.
            if isinstance(value, bool) and type_name != "bool":
                raise SchemaError(f"schema {self.name!r}: field {key!r} must be {type_name}")
            if not isinstance(value, expected):
                raise SchemaError(f"schema {self.name!r}: field {key!r} must be {type_name}")


@dataclass(frozen=True)
class ActorManifest:
    id: str
    cls: ActorClass
    role: str = ""
    reads_untrusted: bool = False
    ports_in: Mapping[str, str] = field(default_factory=dict)  # port name -> schema name
    ports_out: Mapping[str, str] = field(default_factory=dict)
    on_stop: OnStop = OnStop.HALT
    fallback: str | None = None
    can: str = ""  # what the actor is able to do, for the human overseeing it
    cannot: str = ""  # its known limits

    def digest(self) -> str:
        return canonical_digest(
            {
                "id": self.id,
                "class": self.cls.value,
                "role": self.role,
                "reads_untrusted": self.reads_untrusted,
                "in": dict(self.ports_in),
                "out": dict(self.ports_out),
                "on_stop": self.on_stop.value,
                "fallback": self.fallback,
            }
        )

    def accepts(self, schema: str) -> bool:
        return schema in self.ports_in.values()

    def emits(self, schema: str) -> bool:
        return schema in self.ports_out.values()


_ACTOR_KEYS = {"id", "class", "role", "on_stop", "fallback"}
_TOP_KEYS = {"actor", "ports", "io", "about"}


def _only(table: Mapping[str, object], allowed: set[str], where: str) -> None:
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise ManifestError(f"{where}: unknown keys {unknown}")


def _str_map(value: object, where: str) -> dict[str, str]:
    if not isinstance(value, Mapping):
        raise ManifestError(f"{where}: expected a table")
    out: dict[str, str] = {}
    for key, item in value.items():
        if not isinstance(item, str):
            raise ManifestError(f"{where}.{key}: expected a schema name")
        out[str(key)] = item
    return out


def parse_manifest(data: Mapping[str, object]) -> ActorManifest:
    """Build a manifest from parsed TOML. Unknown keys are an error."""
    _only(data, _TOP_KEYS, "manifest")
    actor = data.get("actor")
    if not isinstance(actor, Mapping):
        raise ManifestError("manifest: [actor] table is required")
    _only(actor, _ACTOR_KEYS, "[actor]")
    actor_id = actor.get("id")
    if not isinstance(actor_id, str) or not _ID.fullmatch(actor_id):
        raise ManifestError("[actor].id: lower-case letters, digits, '-' and '_' only, starting with a letter or digit")
    try:
        cls = ActorClass(actor.get("class"))
        on_stop = OnStop(actor.get("on_stop", "halt"))
    except ValueError as exc:
        raise ManifestError(f"[actor] of {actor_id!r}: {exc}") from exc

    ports = data.get("ports", {})
    if not isinstance(ports, Mapping):
        raise ManifestError("[ports]: expected a table")
    _only(ports, {"in", "out"}, "[ports]")

    io = data.get("io", {})
    about = data.get("about", {})
    if not isinstance(io, Mapping) or not isinstance(about, Mapping):
        raise ManifestError("[io] and [about]: expected tables")
    _only(io, {"reads_untrusted"}, "[io]")
    _only(about, {"can", "cannot"}, "[about]")

    untrusted = io.get("reads_untrusted", False)
    if not isinstance(untrusted, bool):
        raise ManifestError("[io].reads_untrusted: expected true or false")

    fallback = actor.get("fallback")
    if fallback is not None and not isinstance(fallback, str):
        raise ManifestError("[actor].fallback: expected an actor id")

    # Free text is text. Anything else would be turned into text differently
    # by different kernels, and the role is part of the manifest's digest.
    role, can, cannot = actor.get("role", ""), about.get("can", ""), about.get("cannot", "")
    if not all(isinstance(text, str) for text in (role, can, cannot)):
        raise ManifestError("[actor].role, [about].can and [about].cannot: expected text")

    return ActorManifest(
        id=actor_id,
        cls=cls,
        role=role,
        reads_untrusted=untrusted,
        ports_in=_str_map(ports.get("in", {}), "[ports.in]"),
        ports_out=_str_map(ports.get("out", {}), "[ports.out]"),
        on_stop=on_stop,
        fallback=fallback,
        can=can,
        cannot=cannot,
    )


def load_manifest(path: str | Path) -> ActorManifest:
    with open(path, "rb") as handle:
        try:
            data = tomllib.load(handle)
        except tomllib.TOMLDecodeError as exc:
            raise ManifestError(f"{path}: {exc}") from exc
    return parse_manifest(data)


def canonical_digest(value: object) -> str:
    """SHA-256 over a canonical JSON rendering; used for bodies and policies."""
    text = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


@dataclass(frozen=True)
class Message:
    sender: str
    to: str
    schema: str
    body: Mapping[str, object]
    labels: frozenset[str] = frozenset()

    def digest(self) -> str:
        return canonical_digest(dict(self.body))
