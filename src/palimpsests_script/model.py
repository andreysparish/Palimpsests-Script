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
import unicodedata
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


# The largest a thing may be said to be: a rule's `max_bytes` goes no higher.
MAX_THING_BYTES = 1 << 40

_DIGEST = re.compile(r"[0-9a-f]{64}")
_TYPE_PART = r"[a-z0-9][a-z0-9.+-]{0,62}"
_MEDIA_TYPE = re.compile(rf"{_TYPE_PART}/{_TYPE_PART}")
_TYPE_PATTERN = re.compile(rf"\*/\*|{_TYPE_PART}/(?:{_TYPE_PART}|\*)")


# The longest name an actor may ask a file to be written out under: short enough that a number can be put into it.
MAX_OUT_NAME = 200

# Names that are a device, not a file, on Windows, whatever follows a dot.
_DEVICES = frozenset({"CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"})
_NOT_IN_A_NAME = frozenset('/\\:<>"|?*')


def is_file_name(name: object) -> bool:
    """Whether a text can be the name of one file in a directory, on any system a run is carried out on."""
    if not isinstance(name, str) or not name:
        return False
    try:
        if len(name.encode("utf-8")) > 255:
            return False
    except UnicodeEncodeError:
        return False
    # A name that ends in a dot or a space loses it on Windows; `.` and `..` are among them.
    if name.endswith((".", " ")):
        return False
    # Windows takes a device's name with spaces after it, and with what follows a dot, for the device.
    stem = "".join(c.upper() if "a" <= c <= "z" else c for c in name.split(".", 1)[0].rstrip(" "))
    if stem in _DEVICES:
        return False
    if len(stem) == 4 and stem[:3] in ("COM", "LPT") and stem[3] in "0123456789¹²³":
        return False
    return not any(unicodedata.category(c) == "Cc" or c in _NOT_IN_A_NAME or is_unseen(c) for c in name)


# Characters that are not seen in a name, or change the order it is read in: a name with one can look
# like another name. The list is fixed here, so that it is the same whatever the system knows of characters.
_UNSEEN = (
    (0xAD, 0xAD),
    (0x600, 0x605),
    (0x61C, 0x61C),
    (0x6DD, 0x6DD),
    (0x70F, 0x70F),
    (0x180E, 0x180E),
    (0x200B, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x206F),
    (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB),
)


def is_unseen(c: str) -> bool:
    return any(first <= ord(c) <= last for first, last in _UNSEEN)


_CONVERTER = re.compile(r"[a-z0-9][a-z0-9_-]{0,63}\Z")


def is_converter_name(name: object) -> bool:
    """Whether a text names a converter: lowercase letters, digits, `-` and `_`, at most 64, not beginning with a sign."""
    return isinstance(name, str) and _CONVERTER.match(name) is not None


def is_out_name(name: object) -> bool:
    """Whether an actor may ask for a file to be written out under this name."""
    if not is_file_name(name):
        return False
    return len(name.encode("utf-8")) <= MAX_OUT_NAME and not name.startswith((".", " ", "-", "~"))


def beside(name: str, n: int) -> str:
    """The name of the nth file written out under a name: `report.md` is followed by `report.2.md`."""
    if n <= 1:
        return name
    at = name.rfind(".")
    return f"{name[:at]}.{n}{name[at:]}" if at > 0 else f"{name}.{n}"


def is_digest(text: object) -> bool:
    """Whether a text is a digest as the kernel writes one."""
    return isinstance(text, str) and _DIGEST.fullmatch(text) is not None


def is_media_type(text: object) -> bool:
    """Whether a text names what a thing is, the way it is written here: `image/png`."""
    return isinstance(text, str) and _MEDIA_TYPE.fullmatch(text) is not None


def is_type_pattern(text: object) -> bool:
    """Whether a text says which things are meant: a media type, `image/*`, or `*/*`."""
    return isinstance(text, str) and _TYPE_PATTERN.fullmatch(text) is not None


def type_matches(pattern: str, kind: str) -> bool:
    """Whether a media type is among those a pattern means."""
    if pattern in ("*/*", kind):
        return True
    return pattern.endswith("/*") and "/" in kind and kind.split("/", 1)[0] == pattern[:-2]


def thing_pattern(type_name: object) -> str | None:
    """Which things a field takes, if it takes a thing: `thing` any, `thing:image/*` those meant."""
    if type_name == "thing":
        return "*/*"
    if isinstance(type_name, str) and type_name.startswith("thing:") and is_type_pattern(type_name[6:]):
        return type_name[6:]
    return None


@dataclass(frozen=True)
class Schema:
    """A flat description of a message body: field name to type name."""

    name: str
    fields: Mapping[str, str]

    def __post_init__(self) -> None:
        for key, type_name in self.fields.items():
            if not isinstance(type_name, str) or (type_name not in _FIELD_TYPES and thing_pattern(type_name) is None):
                raise SchemaError(f"schema {self.name!r}: field {key!r} has unknown type {type_name!r}")

    def validate(self, body: Mapping[str, object]) -> None:
        missing = sorted(set(self.fields) - set(body))
        extra = sorted(set(body) - set(self.fields))
        if missing or extra:
            raise SchemaError(f"schema {self.name!r}: missing {missing}, unexpected {extra}")
        for key, type_name in self.fields.items():
            value = body[key]
            if type_name not in _FIELD_TYPES:
                # A thing is named by its digest. Whether the sender holds it is the kernel's to say.
                if not is_digest(value):
                    raise SchemaError(f"schema {self.name!r}: field {key!r} must name a thing by its digest")
                continue
            expected = _FIELD_TYPES[type_name]
            # bool is an int in Python; an int field must not accept True.
            if isinstance(value, bool) and type_name != "bool":
                raise SchemaError(f"schema {self.name!r}: field {key!r} must be {type_name}")
            if not isinstance(value, expected):
                raise SchemaError(f"schema {self.name!r}: field {key!r} must be {type_name}")

    def things(self, body: Mapping[str, object]) -> list[tuple[str, str]]:
        """The things a body names: for each field that takes one, in the order of the names, pattern and digest."""
        found = []
        for key in sorted(self.fields):
            pattern = thing_pattern(self.fields[key])
            value = body.get(key)
            if pattern is not None and isinstance(value, str):
                found.append((pattern, value))
        return found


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
