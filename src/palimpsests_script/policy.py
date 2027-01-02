"""Topology and stops as data.

A policy answers one question for the kernel: is this actor allowed to do this
to that? There is no rule that says "no"; anything not allowed is denied. The
same file carries the stop rules, because who may be stopped by what depends on
the topology.

A policy can be checked before anything runs (`check`), and a run is refused
when the check finds an error.
"""

from __future__ import annotations

import enum
import re
import tomllib
import unicodedata
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from pathlib import Path

from .errors import PolicyError
from .model import (
    MAX_THING_BYTES,
    UNTRUSTED_PREFIX,
    ActorClass,
    ActorManifest,
    OnStop,
    Schema,
    canonical_digest,
    is_converter_name,
    is_file_name,
    is_media_type,
    is_type_pattern,
    is_unseen,
    thing_pattern,
    type_matches,
)

ALL = "@all"

# What a budget can count. An unknown name would be a rule that never fires.
COUNTERS = frozenset(
    {
        "messages",
        "steps",
        "tool_calls",
        "searches",
        "queries",
        "board_patches",
        "board_reads",
        "signals",
        "stop_requests",
        "denials",
        "things",
        "files_out",
    }
)

# A budget that could never fire would bound nothing, so its numbers are kept sane.
MAX_OVER = 1_000_000
MAX_WINDOW_MS = 366 * 24 * 3600 * 1000
_INT_MAX = 2**63 - 1


class StopLevel(enum.Enum):
    PAUSE = "pause"  # freeze, keep state, resumable
    STOP = "stop"  # cancel current work
    SWITCH = "switch"  # hand over to the fallback actor
    EMERGENCY = "emergency"  # kill the actor's process


@dataclass(frozen=True)
class MessageRule:
    senders: frozenset[str]
    receivers: frozenset[str]
    schema: str
    hold: bool = False  # deliver only after an operator approves
    # What the sender must not carry for this rule to let its message through: labels, or the
    # beginnings of labels (`untrusted:*`).
    not_with: frozenset[str] = frozenset()
    # What an operator may take off a message this rule holds, vouching for it: labels, or the
    # beginnings of labels. Only a rule that holds has any.
    vouch: frozenset[str] = frozenset()


@dataclass(frozen=True)
class BoardRule:
    area: str
    writers: frozenset[str]
    readers: frozenset[str]
    mode: str = "log"  # "log" keeps every key; "latest" keeps one value with its age


@dataclass(frozen=True)
class ToolRule:
    actors: frozenset[str]
    tool: str
    returns_untrusted: bool = True  # what the tool hands back counts as outside data


# The most passages a rule can let an answer have, how many one has that does not say, and the longest a
# collection's name is.
MAX_PASSAGES = 64
PASSAGES = 8
MAX_COLLECTION = 64
# The most rows a rule can let an answer from a source have, and how many one has that does not say.
MAX_ROWS = 1000
ROWS = 50
# The longest a query's or a parameter's name is, and the most parameters a query takes.
MAX_QUERY_NAME = 64
MAX_PARAMS = 16
# The most characters what is asked of a source has, written in a rule or by an actor.
MAX_SQL = 8000
KINDS = ("text", "integer", "boolean")
_QUERY_NAME = re.compile(r"[a-z][a-z0-9_]{0,63}")


def is_query_name(name: object) -> bool:
    """Whether a text names a query or a parameter: 1 to 64 of a-z, 0-9 and `_`, beginning with a letter."""
    return isinstance(name, str) and _QUERY_NAME.fullmatch(name) is not None


def is_sql(sql: object) -> bool:
    """Whether a text can be what is asked of a source: something, and no longer than is taken."""
    if not isinstance(sql, str) or not 1 <= len(sql) <= MAX_SQL:
        return False
    try:
        sql.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


_COLLECTION = re.compile(r"[a-z0-9]([a-z0-9._-]{0,62}[a-z0-9])?")


def is_collection(name: object) -> bool:
    """Whether a text names a collection.

    1 to 64 of a-z, 0-9 and `. _ -`, beginning and ending with a letter or a digit, with no two dots
    together, and not a name some system takes for a device: it is a directory's name on every system.
    """
    if not isinstance(name, str) or _COLLECTION.fullmatch(name) is None:
        return False
    return ".." not in name and is_file_name(name)


@dataclass(frozen=True)
class SearchRule:
    """Who may search which collection of what the run keeps to be read."""

    actors: frozenset[str]
    collection: str
    labels: frozenset[str] = frozenset()  # what one who was answered comes to carry besides
    returns_untrusted: bool = True  # what is found counts as outside data
    max_passages: int = PASSAGES


@dataclass(frozen=True)
class QueryRule:
    """Who may ask what of which source of records outside the run."""

    actors: frozenset[str]
    source: str
    query: str | None = None  # the name of what the rule writes; None: the actor writes what it asks
    sql: str | None = None
    params: Mapping[str, str] = field(default_factory=dict)  # what the actor gives, each by its kind
    labels: frozenset[str] = frozenset()  # what one who was answered comes to carry besides
    returns_untrusted: bool = True  # what is read counts as outside data
    max_rows: int = ROWS
    # Labels, or the beginnings of labels, that one who asks must not carry: the rule passes over one who does.
    not_with: frozenset[str] = frozenset()

    def fits(self, actor: str, source: str, name: str | None) -> bool:
        """Whether this rule is for this actor, source and query, whatever the actor carries."""
        return actor in self.actors and source == self.source and self.query == name


@dataclass(frozen=True)
class ThingRule:
    """Who may have the kernel keep a thing: of which kinds, and how large."""

    actors: frozenset[str]
    types: frozenset[str]  # media types, or patterns of them: "image/png", "image/*", "*/*"
    max_bytes: int


def _made_items(made: object) -> tuple[object, ...]:
    """What a rule's converter adds to the rule as the digest has it: nothing where there is none."""
    if made is None:
        return ()
    if isinstance(made, tuple) and len(made) == 3:
        return made
    # Not a converter a rule can have, and still not the rule without one.
    return (repr(made),)


@dataclass(frozen=True)
class FileInRule:
    """What may come in as a file, and to whom: as a message of this schema, which has a `name` and a `file`."""

    to: str
    schema: str
    types: frozenset[str]
    max_bytes: int
    # If the file does not come in as it is: the converter's name, the kind it makes, and the most it may make.
    made: tuple[str, str, int] | None = None
    # What a file that comes in by this rule is marked with, besides being marked as from outside.
    labels: frozenset[str] = frozenset()


@dataclass(frozen=True)
class FileOutRule:
    """Who may have a thing written out as a file: of which kinds, how large, and carrying what not."""

    actors: frozenset[str]
    types: frozenset[str]
    max_bytes: int
    # As a message rule's: an actor that carries one of these has nothing written out by this rule.
    not_with: frozenset[str] = frozenset()
    # What this rule lets out waits for an operator before it is written.
    hold: bool = False
    # As a message rule's: what an operator may take off what this rule holds.
    vouch: frozenset[str] = frozenset()


# The most labels a rule names, and the longest a label is.
MAX_RULE_LABELS = 32
MAX_LABEL = 200


# Blanks other than a space: a label has none, and no space at either end.
_BLANKS = frozenset(
    "\u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u202f\u205f\u3000\u0085"
)


def is_label_text(label: str) -> bool:
    """Whether a text can be a label as it is written: nothing in it that is not seen, and no blank but a
    space within it. A label is compared as it is written, so one that looks as another and is not it is
    refused."""
    if label.startswith(" ") or label.endswith(" "):
        return False
    return not any(unicodedata.category(c) == "Cc" or is_unseen(c) or c in _BLANKS for c in label)


def label_matches(pattern: str, label: str) -> bool:
    """Whether a label is one a rule names: the label itself, or the beginning of it where the rule's ends in `*`."""
    return label.startswith(pattern[:-1]) if pattern.endswith("*") else pattern == label


def kept_back(not_with: Iterable[str], labels: Iterable[str]) -> list[str]:
    """Which of these labels a rule does not let through."""
    patterns = list(not_with)
    return sorted({label for label in labels if any(label_matches(pattern, label) for pattern in patterns)})


@dataclass(frozen=True)
class SignalRule:
    senders: frozenset[str]
    signal: str


@dataclass(frozen=True)
class StopRequestRule:
    requesters: frozenset[str]
    targets: frozenset[str]
    levels: frozenset[StopLevel]


@dataclass(frozen=True)
class StopRule:
    """A condition under which the kernel stops an actor on its own."""

    target: str
    level: StopLevel
    budget: str | None = None  # counter name, e.g. "messages" or "tool_calls"
    over: int = 0
    window_ms: int = 0  # whole milliseconds: a fraction has no single agreed text form
    signal: str | None = None


@dataclass(frozen=True)
class Policy:
    version: int
    schemas: Mapping[str, Schema] = field(default_factory=dict)
    messages: tuple[MessageRule, ...] = ()
    boards: tuple[BoardRule, ...] = ()
    tools: tuple[ToolRule, ...] = ()
    things: tuple[ThingRule, ...] = ()
    files_in: tuple[FileInRule, ...] = ()
    # Who may have a thing it holds written out as a file: of which kinds, and how large.
    files_out: tuple[FileOutRule, ...] = ()
    # Who may search which collection of what the run keeps to be read.
    searches: tuple[SearchRule, ...] = ()
    # Who may ask what of which source of records outside the run.
    queries: tuple[QueryRule, ...] = ()
    signals: tuple[SignalRule, ...] = ()
    stop_requests: tuple[StopRequestRule, ...] = ()
    stops: tuple[StopRule, ...] = ()

    def digest(self) -> str:
        """A digest of the rules as they are enforced, not of the file they came from."""
        rules: dict[str, object] = {
            "version": self.version,
            "schemas": {name: dict(schema.fields) for name, schema in self.schemas.items()},
            "messages": [[sorted(r.senders), sorted(r.receivers), r.schema, r.hold] for r in self.messages],
            "boards": [[r.area, sorted(r.writers), sorted(r.readers), r.mode] for r in self.boards],
            "tools": [[sorted(r.actors), r.tool, r.returns_untrusted] for r in self.tools],
            "signals": [[sorted(r.senders), r.signal] for r in self.signals],
            "stop_requests": [
                [sorted(r.requesters), sorted(r.targets), sorted(level.value for level in r.levels)]
                for r in self.stop_requests
            ],
            "stops": [[r.target, r.level.value, r.budget, r.over, r.window_ms, r.signal] for r in self.stops],
        }
        # A policy with no rule for things is the policy it was before there were any: its digest does not change.
        if self.things:
            rules["things"] = [[sorted(r.actors), sorted(r.types), r.max_bytes] for r in self.things]
        if self.files_in:
            # A rule with no converter is written as it was before there were any.
            rules["files_in"] = [
                [r.to, r.schema, sorted(r.types), r.max_bytes, *_made_items(r.made)] for r in self.files_in
            ]
        if self.files_out:
            rules["files_out"] = [[sorted(r.actors), sorted(r.types), r.max_bytes] for r in self.files_out]
            # A policy that holds nothing written out is the policy it was: its digest does not change.
            held = [at for at, r in enumerate(self.files_out) if r.hold]
            if held:
                rules["files_out_held"] = held
        if self.searches:
            rules["searches"] = [
                [sorted(r.actors), r.collection, sorted(r.labels), r.returns_untrusted, r.max_passages]
                for r in self.searches
            ]
        if self.queries:
            rules["queries"] = [
                [
                    sorted(r.actors),
                    r.source,
                    None
                    if r.query is None
                    else [r.query, r.sql, [[name, r.params[name]] for name in sorted(r.params)]],
                    sorted(r.labels),
                    r.returns_untrusted,
                    r.max_rows,
                    sorted(r.not_with),
                ]
                for r in self.queries
            ]
        # A policy that says nothing of labels is the policy it was before rules could: its digest does
        # not change. One that does names the rules that do, by their place.

        def said(sets: Iterable[frozenset[str]]) -> list[list[object]]:
            return [[at, sorted(one)] for at, one in enumerate(sets) if one]

        messages = said(r.not_with for r in self.messages)
        files_out = said(r.not_with for r in self.files_out)
        files_in = said(r.labels for r in self.files_in)
        if messages or files_out or files_in:
            rules["labels"] = {"messages_not_with": messages, "files_out_not_with": files_out, "files_in": files_in}
        # And one that lets nothing be vouched for is the policy it was.
        messages = said(r.vouch for r in self.messages)
        files_out = said(r.vouch for r in self.files_out)
        if messages or files_out:
            rules["vouch"] = {"messages": messages, "files_out": files_out}
        return canonical_digest(rules)

    # Each lookup returns the index of the matching rule, or None when nothing
    # allows the action. The index goes into the journal so an investigation
    # can see which rule let something through.

    def message_rule(self, sender: str, to: str, schema: str) -> int | None:
        for index, rule in enumerate(self.messages):
            if sender in rule.senders and to in rule.receivers and schema == rule.schema:
                return index
        return None

    def message_rule_with(self, sender: str, to: str, schema: str, labels: Iterable[str]) -> int | None:
        """The first rule that lets this message through from a sender that carries these labels.

        A rule that names one of them as not to be carried is passed over, and a later one may hold the
        message for an operator instead.
        """
        carried = list(labels)
        for index, rule in enumerate(self.messages):
            fits = sender in rule.senders and to in rule.receivers and schema == rule.schema
            if fits and not kept_back(rule.not_with, carried):
                return index
        return None

    def board_rule(self, area: str) -> BoardRule | None:
        for rule in self.boards:
            if rule.area == area:
                return rule
        return None

    def tool_rule(self, actor: str, tool: str) -> int | None:
        for index, rule in enumerate(self.tools):
            if actor in rule.actors and tool == rule.tool:
                return index
        return None

    def search_rule(self, actor: str, collection: str) -> int | None:
        """The first rule that lets this actor search this collection."""
        for index, rule in enumerate(self.searches):
            if actor in rule.actors and collection == rule.collection:
                return index
        return None

    def query_rule(self, actor: str, source: str, name: str | None, labels: Iterable[str] = ()) -> int | None:
        """The first rule that lets this actor, carrying these labels, ask this source this query.

        With no name, one that lets the actor write what it asks. A rule that names one of the labels as
        not to be carried is passed over.
        """
        carried = list(labels)
        for index, rule in enumerate(self.queries):
            if rule.fits(actor, source, name) and not kept_back(rule.not_with, carried):
                return index
        return None

    def query_kept_back(self, actor: str, source: str, name: str | None, labels: Iterable[str]) -> list[str] | None:
        """What of these labels the rules for this actor, source and query name as not to be carried.

        `None` if there is no such rule at all.
        """
        carried = list(labels)
        rules = [rule for rule in self.queries if rule.fits(actor, source, name)]
        if not rules:
            return None
        return sorted({label for rule in rules for label in kept_back(rule.not_with, carried)})

    def thing_rule(self, actor: str, kind: str) -> int | None:
        for index, rule in enumerate(self.things):
            if actor in rule.actors and any(type_matches(pattern, kind) for pattern in rule.types):
                return index
        return None

    def file_in_rule(self, kind: str, size: int) -> int | None:
        """The rule that lets a file of this kind and size in.

        Its schema's `file` field takes what comes in: this kind, or what the rule's converter makes of it.
        """
        for index, rule in enumerate(self.files_in):
            schema = self.schemas.get(rule.schema)
            pattern = thing_pattern(schema.fields.get("file")) if schema is not None else None
            comes = rule.made[1] if rule.made is not None else kind
            takes = pattern is not None and type_matches(pattern, comes)
            if takes and size <= rule.max_bytes and any(type_matches(p, kind) for p in rule.types):
                return index
        return None

    def file_out_rule(self, actor: str, kind: str, size: int) -> int | None:
        """The first rule that lets this actor have a thing of this kind and size written out."""
        for index, rule in enumerate(self.files_out):
            fits = actor in rule.actors and size <= rule.max_bytes
            if fits and any(type_matches(pattern, kind) for pattern in rule.types):
                return index
        return None

    def file_out_rule_with(self, actor: str, kind: str, size: int, labels: Iterable[str]) -> int | None:
        """As `file_out_rule`, for an actor that carries these labels: a rule that names one is passed over."""
        carried = list(labels)
        for index, rule in enumerate(self.files_out):
            fits = actor in rule.actors and size <= rule.max_bytes
            if fits and any(type_matches(p, kind) for p in rule.types) and not kept_back(rule.not_with, carried):
                return index
        return None

    def signal_rule(self, actor: str, signal: str) -> int | None:
        for index, rule in enumerate(self.signals):
            if actor in rule.senders and signal == rule.signal:
                return index
        return None

    def stop_request_rule(self, requester: str, target: str, level: StopLevel) -> int | None:
        for index, rule in enumerate(self.stop_requests):
            if requester in rule.requesters and target in rule.targets and level in rule.levels:
                return index
        return None


def _names(value: object, where: str) -> frozenset[str]:
    if isinstance(value, str):
        return frozenset({value})
    if isinstance(value, list) and value and all(isinstance(item, str) for item in value):
        return frozenset(value)
    raise PolicyError(f"{where}: expected an actor id or a non-empty list of ids")


def _only(table: Mapping[str, object], allowed: set[str], where: str) -> None:
    unknown = sorted(set(table) - allowed)
    if unknown:
        raise PolicyError(f"{where}: unknown keys {unknown}")


def _labels(table: Mapping[str, object], key: str, patterns: bool, where: str) -> frozenset[str]:
    """The labels a rule names under `key`, if it names any.

    `patterns`: a label may end in `*`, for all that begin as it does; else it is a label a file is marked
    with, which is not one of the kernel's own (`untrusted:`) and has no `*` in it.
    """
    value = table.get(key)
    if value is None:
        return frozenset()
    items = [value] if isinstance(value, str) else value

    def sound(label: object) -> bool:
        if not isinstance(label, str) or not 1 <= len(label) <= MAX_LABEL:
            return False
        try:
            label.encode("utf-8")
        except UnicodeEncodeError:
            return False
        body = label[:-1] if patterns and label.endswith("*") else label
        return is_label_text(label) and "*" not in body and (patterns or not label.startswith(UNTRUSTED_PREFIX))

    if not isinstance(items, list) or not 1 <= len(items) <= MAX_RULE_LABELS or not all(sound(one) for one in items):
        kind = ", with `*` only at its end" if patterns else " with no `*` in it, and not beginning with `untrusted:`"
        text = f"a label or a list of up to {MAX_RULE_LABELS} labels, each a text of 1 to {MAX_LABEL} characters"
        raise PolicyError(f"{where}: `{key}` is {text}{kind}")
    return frozenset(items)


def _flag(table: Mapping[str, object], key: str, default: bool, where: str) -> bool:
    value = table.get(key, default)
    if not isinstance(value, bool):
        raise PolicyError(f"{where}.{key}: expected true or false")
    return value


def _tables(value: object, where: str) -> list[Mapping[str, object]]:
    if value is None:
        return []
    if not isinstance(value, list) or not all(isinstance(item, Mapping) for item in value):
        raise PolicyError(f"{where}: expected an array of tables")
    return list(value)


def _level(value: object, where: str) -> StopLevel:
    try:
        return StopLevel(value)
    except ValueError as exc:
        raise PolicyError(f"{where}: {exc}") from exc


def _vouched(rule: Mapping[str, object], hold: bool, where: str) -> frozenset[str]:
    """What a rule lets an operator take off what it holds. Only what waits for an operator is vouched for."""
    vouch = _labels(rule, "vouch", True, where)
    if vouch and not hold:
        raise PolicyError(f"{where}: `vouch` goes with `hold`: only what waits for an operator is vouched for")
    # That a thing is from outside is the kernel's own mark, and what it closes is closed for the run:
    # no rule lets it be taken off, by its name or by a beginning that takes it in.
    own = UNTRUSTED_PREFIX
    for pattern in sorted(vouch):
        begins = pattern[:-1] if pattern.endswith("*") else None
        outside = pattern.startswith(own) if begins is None else own.startswith(begins) or begins.startswith(own)
        if outside:
            raise PolicyError(
                f"{where}: `vouch` cannot name {pattern!r}: that a thing is from outside (`{own}`) is not vouched away"
            )
    return vouch


def parse_policy(data: Mapping[str, object]) -> Policy:
    """Build a policy from parsed TOML. Unknown keys are an error."""
    _only(data, {"version", "schema", "allow", "stop"}, "policy")
    version = data.get("version")
    if type(version) is not int or not 0 <= version <= _INT_MAX:
        raise PolicyError("policy: an integer `version`, zero or more, is required")

    schemas: dict[str, Schema] = {}
    raw_schemas = data.get("schema", {})
    if not isinstance(raw_schemas, Mapping):
        raise PolicyError("[schema]: expected a table")
    for name, fields in raw_schemas.items():
        if not isinstance(fields, Mapping) or not all(isinstance(v, str) for v in fields.values()):
            raise PolicyError(f'[schema.{name!r}]: expected field = "type" pairs')
        try:
            schemas[name] = Schema(name, dict(fields))
        except Exception as exc:
            raise PolicyError(str(exc)) from exc

    allow = data.get("allow", {})
    if not isinstance(allow, Mapping):
        raise PolicyError("[allow]: expected a table")
    _only(
        allow,
        {"message", "board", "tool", "thing", "file_in", "file_out", "search", "query", "signal", "stop_request"},
        "[allow]",
    )

    messages = []
    for i, rule in enumerate(_tables(allow.get("message"), "allow.message")):
        where = f"allow.message[{i}]"
        _only(rule, {"from", "to", "schema", "hold", "not_with", "vouch"}, where)
        schema = rule.get("schema")
        if not isinstance(schema, str):
            raise PolicyError(f"{where}: `schema` is required")
        hold = _flag(rule, "hold", False, where)
        messages.append(
            MessageRule(
                _names(rule.get("from"), f"{where}.from"),
                _names(rule.get("to"), f"{where}.to"),
                schema,
                hold,
                _labels(rule, "not_with", True, where),
                _vouched(rule, hold, where),
            )
        )

    boards = []
    for i, rule in enumerate(_tables(allow.get("board"), "allow.board")):
        where = f"allow.board[{i}]"
        _only(rule, {"area", "write", "read", "mode"}, where)
        area = rule.get("area")
        mode = rule.get("mode", "log")
        if not isinstance(area, str) or mode not in ("log", "latest"):
            raise PolicyError(f'{where}: `area` is required and `mode` is "log" or "latest"')
        boards.append(
            BoardRule(
                area,
                _names(rule.get("write"), f"{where}.write"),
                _names(rule.get("read"), f"{where}.read"),
                str(mode),
            )
        )

    tools = []
    for i, rule in enumerate(_tables(allow.get("tool"), "allow.tool")):
        where = f"allow.tool[{i}]"
        _only(rule, {"actor", "tool", "returns_untrusted"}, where)
        tool = rule.get("tool")
        if not isinstance(tool, str):
            raise PolicyError(f"{where}: `tool` is required")
        tools.append(
            ToolRule(
                _names(rule.get("actor"), f"{where}.actor"),
                tool,
                _flag(rule, "returns_untrusted", True, where),
            )
        )

    things = []
    for i, rule in enumerate(_tables(allow.get("thing"), "allow.thing")):
        where = f"allow.thing[{i}]"
        _only(rule, {"actor", "types", "max_bytes"}, where)
        types = rule.get("types")
        types = [types] if isinstance(types, str) else types
        if not isinstance(types, list) or not types or not all(is_type_pattern(kind) for kind in types):
            raise PolicyError(f'{where}: `types` is a media type or a list of them, as "image/png", "image/*" or "*/*"')
        max_bytes = rule.get("max_bytes")
        if type(max_bytes) is not int or not 1 <= max_bytes <= MAX_THING_BYTES:
            raise PolicyError(f"{where}: `max_bytes` is a whole number between 1 and {MAX_THING_BYTES}")
        things.append(ThingRule(_names(rule.get("actor"), f"{where}.actor"), frozenset(types), max_bytes))

    def kinds(rule: Mapping[str, object], where: str) -> tuple[frozenset[str], int]:
        """What a rule about files says of kinds and sizes, read as a rule about things reads it."""
        types = rule.get("types")
        types = [types] if isinstance(types, str) else types
        if not isinstance(types, list) or not types or not all(is_type_pattern(kind) for kind in types):
            raise PolicyError(f"{where}: `types` is a media type or a list of them")
        max_bytes = rule.get("max_bytes")
        if type(max_bytes) is not int or not 1 <= max_bytes <= MAX_THING_BYTES:
            raise PolicyError(f"{where}: `max_bytes` is a whole number between 1 and {MAX_THING_BYTES}")
        return frozenset(types), max_bytes

    files_in = []
    for i, rule in enumerate(_tables(allow.get("file_in"), "allow.file_in")):
        where = f"allow.file_in[{i}]"
        _only(rule, {"to", "schema", "types", "max_bytes", "by", "makes", "max_made_bytes", "labels"}, where)
        types, max_bytes = kinds(rule, where)
        # A converter is named with what it makes and how much: all three, or none.
        by, makes, most = rule.get("by"), rule.get("makes"), rule.get("max_made_bytes")
        made = None
        if by is not None or makes is not None or most is not None:
            sound = is_converter_name(by) and is_media_type(makes)
            if not sound or type(most) is not int or not 1 <= most <= MAX_THING_BYTES:
                text = "`by` is a converter's name, `makes` a media type and `max_made_bytes` a whole number"
                raise PolicyError(f"{where}: {text} between 1 and {MAX_THING_BYTES}")
            made = (by, makes, most)
        to, schema = rule.get("to"), rule.get("schema")
        if not isinstance(to, str) or not isinstance(schema, str):
            raise PolicyError(f"{where}: `to` and `schema` are required")
        files_in.append(FileInRule(to, schema, types, max_bytes, made, _labels(rule, "labels", False, where)))
    files_out = []
    for i, rule in enumerate(_tables(allow.get("file_out"), "allow.file_out")):
        where = f"allow.file_out[{i}]"
        _only(rule, {"actor", "types", "max_bytes", "not_with", "hold", "vouch"}, where)
        types, max_bytes = kinds(rule, where)
        not_with = _labels(rule, "not_with", True, where)
        actors, hold = _names(rule.get("actor"), f"{where}.actor"), _flag(rule, "hold", False, where)
        files_out.append(FileOutRule(actors, types, max_bytes, not_with, hold, _vouched(rule, hold, where)))

    signals = []
    for i, rule in enumerate(_tables(allow.get("signal"), "allow.signal")):
        where = f"allow.signal[{i}]"
        _only(rule, {"from", "signal"}, where)
        name = rule.get("signal")
        if not isinstance(name, str):
            raise PolicyError(f"{where}: `signal` is required")
        signals.append(SignalRule(_names(rule.get("from"), f"{where}.from"), name))

    stop_requests = []
    for i, rule in enumerate(_tables(allow.get("stop_request"), "allow.stop_request")):
        where = f"allow.stop_request[{i}]"
        _only(rule, {"from", "target", "level"}, where)
        levels = frozenset(_level(v, f"{where}.level") for v in _names(rule.get("level"), f"{where}.level"))
        stop_requests.append(
            StopRequestRule(
                _names(rule.get("from"), f"{where}.from"),
                _names(rule.get("target"), f"{where}.target"),
                levels,
            )
        )

    stops = []
    for i, rule in enumerate(_tables(data.get("stop"), "stop")):
        where = f"stop[{i}]"
        _only(rule, {"when", "target", "level"}, where)
        when = rule.get("when")
        target = rule.get("target")
        if not isinstance(when, Mapping) or not isinstance(target, str):
            raise PolicyError(f"{where}: `when` and `target` are required")
        _only(when, {"budget", "over", "window_ms", "signal"}, f"{where}.when")
        budget, signal = when.get("budget"), when.get("signal")
        if (budget is None) == (signal is None):
            raise PolicyError(f"{where}.when: give exactly one of `budget` or `signal`")
        over, window = when.get("over", 0), when.get("window_ms", 0)
        if budget is not None:
            if not isinstance(budget, str) or budget not in COUNTERS:
                raise PolicyError(f"{where}.when.budget: expected one of {sorted(COUNTERS)}")
            if type(over) is not int or not 1 <= over <= MAX_OVER:
                raise PolicyError(f"{where}.when: a budget needs `over` between 1 and {MAX_OVER}")
            if type(window) is not int or not 1 <= window <= MAX_WINDOW_MS:
                raise PolicyError(f"{where}.when: a budget needs `window_ms`, whole, between 1 and {MAX_WINDOW_MS}")
        elif not isinstance(signal, str) or not signal:
            raise PolicyError(f"{where}.when.signal: expected a signal name")
        elif "over" in when or "window_ms" in when:
            raise PolicyError(f"{where}.when: `over` and `window_ms` belong to a budget, not a signal")
        stops.append(
            StopRule(
                target=target,
                level=_level(rule.get("level"), f"{where}.level"),
                budget=budget,
                over=over,
                window_ms=window,
                signal=signal,
            )
        )

    searches = []
    for i, rule in enumerate(_tables(allow.get("search"), "allow.search")):
        where = f"allow.search[{i}]"
        _only(rule, {"actor", "collection", "labels", "returns_untrusted", "max_passages"}, where)
        collection = rule.get("collection")
        if not isinstance(collection, str):
            raise PolicyError(f"{where}: `collection` is required")
        if not is_collection(collection):
            raise PolicyError(
                f"{where}: `collection` is a name of 1 to {MAX_COLLECTION} of a-z, 0-9 and . _ -, "
                "beginning and ending with a letter or a digit"
            )
        most = rule.get("max_passages", PASSAGES)
        if type(most) is not int or not 1 <= most <= MAX_PASSAGES:
            raise PolicyError(f"{where}: `max_passages` is a whole number from 1 to {MAX_PASSAGES}")
        searches.append(
            SearchRule(
                _names(rule.get("actor"), f"{where}.actor"),
                collection,
                _labels(rule, "labels", False, where),
                _flag(rule, "returns_untrusted", True, where),
                most,
            )
        )

    queries = []
    for i, rule in enumerate(_tables(allow.get("query"), "allow.query")):
        where = f"allow.query[{i}]"
        keys = {"actor", "source", "query", "sql", "params", "free", "labels", "returns_untrusted", "max_rows"}
        keys.add("not_with")
        _only(rule, keys, where)
        source = rule.get("source")
        if not isinstance(source, str):
            raise PolicyError(f"{where}: `source` is required")
        if not is_collection(source):
            raise PolicyError(
                f"{where}: `source` is a name of 1 to {MAX_COLLECTION} of a-z, 0-9 and . _ -, "
                "beginning and ending with a letter or a digit"
            )
        name = sql = None
        params: dict[str, str] = {}
        if _flag(rule, "free", False, where):
            if {"query", "sql", "params"} & set(rule):
                raise PolicyError(
                    f"{where}: a rule that is `free` has no `query`, `sql` or `params`: the actor writes what it asks"
                )
        else:
            name, sql = rule.get("query"), rule.get("sql")
            if not isinstance(name, str):
                raise PolicyError(f"{where}: `query` is required")
            if not is_query_name(name):
                raise PolicyError(
                    f"{where}: `query` is a name of 1 to {MAX_QUERY_NAME} of a-z, 0-9 and _, beginning with a letter"
                )
            if not isinstance(sql, str):
                raise PolicyError(f"{where}: `sql` is required")
            if not is_sql(sql):
                raise PolicyError(f"{where}: `sql` is a text of 1 to {MAX_SQL} characters")
            given = rule.get("params", {})
            if (
                not isinstance(given, Mapping)
                or len(given) > MAX_PARAMS
                or not all(
                    is_query_name(key) and isinstance(kind, str) and kind in KINDS for key, kind in given.items()
                )
            ):
                raise PolicyError(
                    f"{where}: `params` is a table of up to {MAX_PARAMS} names, each of 1 to {MAX_QUERY_NAME} of "
                    'a-z, 0-9 and _, beginning with a letter, and each "text", "integer" or "boolean"'
                )
            params = dict(given)
        most = rule.get("max_rows", ROWS)
        if type(most) is not int or not 1 <= most <= MAX_ROWS:
            raise PolicyError(f"{where}: `max_rows` is a whole number from 1 to {MAX_ROWS}")
        queries.append(
            QueryRule(
                _names(rule.get("actor"), f"{where}.actor"),
                source,
                name,
                sql,
                params,
                _labels(rule, "labels", False, where),
                _flag(rule, "returns_untrusted", True, where),
                most,
                _labels(rule, "not_with", True, where),
            )
        )

    return Policy(
        version=version,
        schemas=schemas,
        messages=tuple(messages),
        boards=tuple(boards),
        tools=tuple(tools),
        things=tuple(things),
        files_in=tuple(files_in),
        files_out=tuple(files_out),
        searches=tuple(searches),
        queries=tuple(queries),
        signals=tuple(signals),
        stop_requests=tuple(stop_requests),
        stops=tuple(stops),
    )


def load_policy(path: str | Path) -> Policy:
    with open(path, "rb") as handle:
        try:
            data = tomllib.load(handle)
        except tomllib.TOMLDecodeError as exc:
            raise PolicyError(f"{path}: {exc}") from exc
    return parse_policy(data)


@dataclass(frozen=True)
class Finding:
    code: str
    text: str


def _cycles(edges: dict[str, set[str]]) -> list[frozenset[str]]:
    """The groups of actors that can each reach every other of the group, and itself, along the edges."""

    def reachable(start: str) -> set[str]:
        seen: set[str] = set()
        stack = list(edges.get(start, ()))
        while stack:
            node = stack.pop()
            if node not in seen:
                seen.add(node)
                stack.extend(edges.get(node, ()))
        return seen

    reach = {node: reachable(node) for node in edges}
    groups: set[frozenset[str]] = set()
    for node, seen in reach.items():
        if node in seen:
            groups.add(frozenset(other for other in seen if node in reach.get(other, set())) | {node})
    return sorted(groups, key=sorted)


def check(policy: Policy, manifests: Iterable[ActorManifest]) -> list[Finding]:
    """Check a policy against the actors before a run. An empty list means it may run."""
    actors = {m.id: m for m in manifests}
    found: list[Finding] = []

    def known(ids: Iterable[str], where: str, all_ok: bool = False) -> None:
        for actor_id in sorted(set(ids) - set(actors) - ({ALL} if all_ok else set())):
            found.append(Finding("unknown-actor", f"{where}: no actor named {actor_id!r}"))

    for i, first in enumerate(policy.messages):
        for k in range(i + 1, len(policy.messages)):
            later = policy.messages[k]
            same = first.schema == later.schema and first.senders & later.senders and first.receivers & later.receivers
            # One that passes some senders over, for what they carry, leaves them to the rules after it:
            # unless the one after passes the same over.
            if same and first.hold != later.hold and first.not_with <= later.not_with:
                found.append(
                    Finding(
                        "shadowed-rule", f"allow.message[{k}]: never applies where allow.message[{i}] matches first"
                    )
                )
            # What is held for an operator unless its sender carries a mark is not let through unheld to
            # one that does: a mark is not a way out of being held.
            if same and first.not_with and first.hold and not later.hold:
                text = f"allow.message[{k}]: lets through unheld what allow.message[{i}] holds, "
                found.append(Finding("weaker-after", text + "for a sender that carries what that rule names"))

    for i, rule in enumerate(policy.messages):
        where = f"allow.message[{i}]"
        known(rule.senders | rule.receivers, where)
        if rule.schema not in policy.schemas:
            found.append(Finding("unknown-schema", f"{where}: schema {rule.schema!r} is not defined"))
        for sender in sorted(rule.senders & set(actors)):
            if not actors[sender].emits(rule.schema):
                found.append(Finding("no-port", f"{where}: {sender!r} has no output port for {rule.schema!r}"))
        for receiver in sorted(rule.receivers & set(actors)):
            if not actors[receiver].accepts(rule.schema):
                found.append(Finding("no-port", f"{where}: {receiver!r} has no input port for {rule.schema!r}"))

    areas: set[str] = set()
    for i, rule in enumerate(policy.boards):
        known(rule.writers | rule.readers, f"allow.board[{i}]")
        if rule.area in areas:
            found.append(Finding("duplicate-area", f"allow.board[{i}]: area {rule.area!r} is defined twice"))
        areas.add(rule.area)

    for i, rule in enumerate(policy.tools):
        known(rule.actors, f"allow.tool[{i}]")
        for actor_id in sorted(rule.actors & set(actors)):
            if actors[actor_id].reads_untrusted:
                found.append(
                    Finding("quarantine", f"allow.tool[{i}]: {actor_id!r} reads untrusted data and may not call tools")
                )

    for i, rule in enumerate(policy.things):
        where = f"allow.thing[{i}]"
        known(rule.actors, where)
        # A policy made without the parser is held to what the parser holds one to.
        sound = (
            bool(rule.types)
            and all(is_type_pattern(kind) for kind in rule.types)
            and type(rule.max_bytes) is int
            and 1 <= rule.max_bytes <= MAX_THING_BYTES
        )
        if not sound:
            found.append(Finding("bad-rule", f"{where}: its types or its size are not ones a rule can have"))

    def sound(types: object, max_bytes: object) -> bool:
        kinds_ok = bool(types) and all(is_type_pattern(kind) for kind in types)
        return kinds_ok and type(max_bytes) is int and 1 <= max_bytes <= MAX_THING_BYTES

    for i, rule in enumerate(policy.files_in):
        where = f"allow.file_in[{i}]"
        known({rule.to}, where)
        if not sound(rule.types, rule.max_bytes):
            found.append(Finding("bad-rule", f"{where}: its types or its size are not ones a rule can have"))
        # A file comes as a message with its name and the file, and nothing else.
        schema = policy.schemas.get(rule.schema)
        shaped = (
            schema is not None
            and len(schema.fields) == 2
            and schema.fields.get("name") == "str"
            and thing_pattern(schema.fields.get("file")) is not None
        )
        # A rule none of whose kinds its schema's `file` takes lets nothing in.
        takes = thing_pattern(schema.fields.get("file")) if shaped else None
        # A kind of file that one rule has made into something else, no other rule takes as it
        # is: which of the two a file met would go by its size and by the order of the rules.
        for k in range(i + 1, len(policy.files_in)):
            other = policy.files_in[k]
            shared = any(type_matches(a, b) or type_matches(b, a) for a in rule.types for b in other.types)
            if shared and (rule.made is None) != (other.made is None):
                text = f"{where} and allow.file_in[{k}]: one has a kind of file made into something else, "
                found.append(Finding("unconverted", text + "and the other takes it as it is"))
        made = rule.made
        made_sound = made is None or (
            isinstance(made, tuple)
            and len(made) == 3
            and is_converter_name(made[0])
            and is_media_type(made[1])
            and type(made[2]) is int
            and 1 <= made[2] <= MAX_THING_BYTES
        )
        if not made_sound:
            text = f"{where}: its converter, what it makes or how much are not ones a rule can have"
            found.append(Finding("bad-rule", text))
        # What comes in is what the converter makes, where there is one.
        meets = takes is None or (
            (not made_sound or type_matches(takes, made[1]))
            if made is not None
            else any(type_matches(takes, kind) or type_matches(kind, takes) for kind in rule.types)
        )
        if not meets:
            text = f"{where}: schema {rule.schema!r} takes no file of a kind the rule names"
            found.append(Finding("bad-rule", text))
        if not shaped:
            text = f"{where}: schema {rule.schema!r} is not one of a `name` that is `str` and a `file` that is a thing"
            found.append(Finding("unknown-schema", text))
        if rule.to in actors and not actors[rule.to].accepts(rule.schema):
            found.append(Finding("no-port", f"{where}: {rule.to!r} has no input port for {rule.schema!r}"))
    for i, rule in enumerate(policy.files_out):
        where = f"allow.file_out[{i}]"
        known(rule.actors, where)
        if not sound(rule.types, rule.max_bytes):
            found.append(Finding("bad-rule", f"{where}: its types or its size are not ones a rule can have"))
    # A mark a rule names that nothing is ever marked with keeps no one back: a word written wrongly
    # would let through what it was meant to keep. The kernel's own marks begin `untrusted:`; all others
    # are a file's coming in.
    for i, rule in enumerate(policy.searches):
        where = f"allow.search[{i}]"
        known(rule.actors, where)
        shaped = type(rule.max_passages) is int and 1 <= rule.max_passages <= MAX_PASSAGES
        marked = len(rule.labels) <= MAX_RULE_LABELS and all(
            isinstance(label, str)
            and 1 <= len(label) <= MAX_LABEL
            and is_label_text(label)
            and "*" not in label
            and not label.startswith(UNTRUSTED_PREFIX)
            for label in rule.labels
        )
        if not is_collection(rule.collection) or not rule.actors or not shaped or not marked:
            text = f"{where}: its collection, its labels or its passages are not ones a rule can have"
            found.append(Finding("bad-rule", text))
        before = [
            k
            for k, first in enumerate(policy.searches[:i])
            if first.collection == rule.collection and rule.actors <= first.actors
        ]
        if before:
            text = f"{where}: never applies where allow.search[{before[0]}] matches first"
            found.append(Finding("shadowed-rule", text))
    for i, rule in enumerate(policy.queries):
        where = f"allow.query[{i}]"
        known(rule.actors, where)
        shaped = type(rule.max_rows) is int and 1 <= rule.max_rows <= MAX_ROWS
        marked = len(rule.labels) <= MAX_RULE_LABELS and all(
            isinstance(label, str)
            and 1 <= len(label) <= MAX_LABEL
            and is_label_text(label)
            and "*" not in label
            and not label.startswith(UNTRUSTED_PREFIX)
            for label in rule.labels
        )
        asked = (
            (rule.sql is None and not rule.params)
            if rule.query is None
            else (
                is_query_name(rule.query)
                and is_sql(rule.sql)
                and len(rule.params) <= MAX_PARAMS
                and all(is_query_name(key) and kind in KINDS for key, kind in rule.params.items())
            )
        )
        if not is_collection(rule.source) or not rule.actors or not shaped or not marked or not asked:
            text = f"{where}: its source, its query, its labels or its rows are not ones a rule can have"
            found.append(Finding("bad-rule", text))
        before = [
            k
            for k, first in enumerate(policy.queries[:i])
            if first.source == rule.source
            and first.query == rule.query
            and rule.actors <= first.actors
            # One that passes some over, for what they carry, leaves them to the rules after it: unless
            # the one after passes the same over.
            and first.not_with <= rule.not_with
        ]
        if before:
            text = f"{where}: never applies where allow.query[{before[0]}] matches first"
            found.append(Finding("shadowed-rule", text))
    # What is held for an operator unless its actor carries a mark is not written out unheld for one
    # that does: a mark is not a way out of being held. As for messages.
    for i, first in enumerate(policy.files_out):
        for k in range(i + 1, len(policy.files_out)):
            later = policy.files_out[k]
            meet = any(type_matches(a, b) or type_matches(b, a) for a in first.types for b in later.types)
            if first.actors & later.actors and meet and first.not_with and first.hold and not later.hold:
                text = f"allow.file_out[{k}]: lets out unheld what allow.file_out[{i}] holds, "
                found.append(Finding("weaker-after", text + "for an actor that carries what that rule names"))
            # Nor is size a way out: made larger, a thing would go by a later rule that takes larger ones.
            larger = first.hold and not later.hold and later.max_bytes > first.max_bytes
            if first.actors & later.actors and meet and larger:
                text = f"allow.file_out[{k}]: lets out unheld, when it is made larger, "
                found.append(Finding("weaker-after", text + f"what allow.file_out[{i}] holds"))
    given = [label for rule in (*policy.files_in, *policy.searches, *policy.queries) for label in rule.labels]

    def marks(pattern: str) -> bool:
        own = pattern.startswith(UNTRUSTED_PREFIX) or (
            pattern.endswith("*") and UNTRUSTED_PREFIX.startswith(pattern[:-1])
        )
        return own or any(label_matches(pattern, label) for label in given)

    named = [(f"allow.message[{i}]", rule.not_with) for i, rule in enumerate(policy.messages)]
    named += [(f"allow.file_out[{i}]", rule.not_with) for i, rule in enumerate(policy.files_out)]
    named += [(f"allow.query[{i}]", rule.not_with) for i, rule in enumerate(policy.queries)]
    named += [(f"allow.message[{i}].vouch", rule.vouch) for i, rule in enumerate(policy.messages)]
    named += [(f"allow.file_out[{i}].vouch", rule.vouch) for i, rule in enumerate(policy.files_out)]
    for where, patterns in named:
        for pattern in sorted(patterns):
            if not marks(pattern):
                found.append(Finding("unmatched-label", f"{where}: nothing is ever marked {pattern!r}"))

    for i, rule in enumerate(policy.stop_requests):
        where = f"allow.stop_request[{i}]"
        known(rule.requesters | rule.targets, where)
        for actor_id in sorted(rule.requesters & set(actors)):
            if actors[actor_id].reads_untrusted:
                found.append(
                    Finding("quarantine", f"{where}: {actor_id!r} reads untrusted data and may not request stops")
                )
        for actor_id in sorted(rule.targets & set(actors)):
            if actors[actor_id].cls in (ActorClass.FALLBACK, ActorClass.OPERATOR):
                found.append(
                    Finding("protected-target", f"{where}: {actor_id!r} cannot be the target of an actor's request")
                )

    stopping_signals = {rule.signal for rule in policy.stops if rule.signal}
    for i, rule in enumerate(policy.signals):
        where = f"allow.signal[{i}]"
        known(rule.senders, where)
        if rule.signal in stopping_signals:
            for actor_id in sorted(rule.senders & set(actors)):
                if actors[actor_id].reads_untrusted:
                    found.append(
                        Finding(
                            "quarantine",
                            f"{where}: {actor_id!r} reads untrusted data and {rule.signal!r} stops an actor",
                        )
                    )

    # A policy can be built without the parser, so what the parser refuses is
    # refused here as well: a run does not start on numbers that mean nothing.
    if type(policy.version) is not int or not 0 <= policy.version <= _INT_MAX:
        found.append(Finding("bad-rule", "policy: `version` is not a whole number from zero up"))
    for i, rule in enumerate(policy.stops):
        if rule.budget is not None and rule.signal is None:
            sound = (
                rule.budget in COUNTERS
                and type(rule.over) is int
                and 1 <= rule.over <= MAX_OVER
                and type(rule.window_ms) is int
                and 1 <= rule.window_ms <= MAX_WINDOW_MS
            )
        else:
            sound = (
                rule.budget is None
                and isinstance(rule.signal, str)
                and rule.signal != ""
                # `over` and `window_ms` belong to a budget; on a signal they are left at zero.
                and type(rule.over) is int
                and rule.over == 0
                and type(rule.window_ms) is int
                and rule.window_ms == 0
            )
        if not sound:
            found.append(Finding("bad-rule", f"stop[{i}]: not a budget within its limits, nor a named signal"))

    for i, rule in enumerate(policy.stops):
        where = f"stop[{i}]"
        known({rule.target}, where, all_ok=True)
        if rule.target in actors and actors[rule.target].cls in (ActorClass.FALLBACK, ActorClass.OPERATOR):
            found.append(
                Finding("protected-target", f"{where}: a fallback or operator actor is never stopped by a rule")
            )
        if rule.level is StopLevel.SWITCH:
            target = actors.get(rule.target)
            if target is None or target.fallback is None:
                found.append(Finding("no-fallback", f'{where}: level "switch" needs a target with a fallback actor'))

    for manifest in actors.values():
        if manifest.on_stop is OnStop.SWITCH or manifest.fallback is not None:
            fallback = actors.get(manifest.fallback or "")
            if fallback is None or fallback.cls is not ActorClass.FALLBACK:
                found.append(
                    Finding(
                        "no-fallback",
                        f"actor {manifest.id!r}: its fallback must be an existing actor of class fallback",
                    )
                )

    # A value goes round between actors by messages, and by the board: one
    # actor writes an area, another reads it and passes something on, by a
    # message or by an area of its own. A budget limits how fast an actor
    # does one of these, and pauses the actor that goes over it; nothing but
    # an operator lets it go on. So a pass is limited where a budget is on
    # it: on the sender's messages, on the writer's writing, on the reader's
    # reading. Those passes are left out, and a loop that is still there has
    # nothing in the policy to limit it. An actor reading what it wrote
    # itself is not a loop between actors.
    stoppable = {a for a, m in actors.items() if m.cls not in (ActorClass.FALLBACK, ActorClass.OPERATOR)}
    sending = _budgeted(policy, "messages", stoppable)
    writing = _budgeted(policy, "board_patches", stoppable)
    reading = _budgeted(policy, "board_reads", stoppable)
    sends: dict[str, set[str]] = {}
    for rule in policy.messages:
        for sender in rule.senders - sending:
            sends.setdefault(sender, set()).update(rule.receivers)
    writes: dict[str, set[str]] = {}
    for rule in policy.boards:
        for writer in rule.writers - writing:
            writes.setdefault(writer, set()).update(rule.readers - reading - {writer})
    for group in _cycles(sends):
        names = ", ".join(sorted(group))
        found.append(
            Finding("unbounded-cycle", f'actors {names} can message each other in a loop with no "messages" budget')
        )
    both = {actor: sends.get(actor, set()) | writes.get(actor, set()) for actor in sends.keys() | writes.keys()}
    for group in _cycles(both):
        if any(writes.get(actor, set()) & group for actor in group):
            names = ", ".join(sorted(group))
            found.append(
                Finding(
                    "unbounded-board-cycle",
                    f"actors {names} can pass values round in a loop through the board with no budget on it: "
                    'among them, put a "board_patches" budget on one that writes, a "board_reads" budget '
                    'on one that reads, or a "messages" budget on one that sends',
                )
            )

    return found


def _budgeted(policy: Policy, counter: str, stoppable: set[str]) -> set[str]:
    """The actors a budget on a counter can stop."""
    targets = {rule.target for rule in policy.stops if rule.budget == counter}
    return stoppable if ALL in targets else targets & stoppable
