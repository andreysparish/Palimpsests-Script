"""What a run's policy lets, said for a program to show.

A run that has been packed carries its policy whole (`run.json`), and that
is the policy the kernel holds the run to: not `policy.toml` beside it, which
may have been written again since. This reads the one the run carries and
gives it rule by rule, so that a window can show a person who may send what
to whom, what comes in and goes out as files, what waits for a person, and
what stops whom, without reading the policy's own language.

Nothing is decided here: the policy is read as the kernel reads it
(`parse_policy`), and is named by the digest the kernel prints when the run
begins.

Every part of a rule is given, but for what is named in `LEFT_OUT`: what the
fields of a message are (its schema is named, not spelled out). Where there
are more rules of a kind, or more names in a rule, than are given, that is
said (`more`, `names_more`): one who shows this must not say that what is not
shown is not let.
"""

from __future__ import annotations

import itertools
import json
import tomllib
from collections.abc import Iterable
from pathlib import Path

from .errors import PolicyError, ScriptError
from .policy import Policy, parse_policy

# The largest description of a run that is read, the most rules of one kind that are given,
# and the most names one rule is given with.
RUN_AT_MOST = 16 << 20
RULES_AT_MOST = 200
NAMES_AT_MOST = 64


# What of a policy is not given, by the name of its field, and why.
LEFT_OUT = {
    "Policy.version": "one version is read",
    "Policy.schemas": "a message's kind is named by each rule; what fields it has is not spelled out",
}


def described(policy: Policy) -> dict:
    """A policy, rule by rule, in the order its rules were written."""
    cut = 0

    def _names(names: Iterable[str]) -> list[str]:
        nonlocal cut
        all_of = sorted(names)
        cut += max(0, len(all_of) - NAMES_AT_MOST)
        return all_of[:NAMES_AT_MOST]

    def some(rules: Iterable[dict]) -> list[dict]:
        # Only the rules that are given are looked at: names cut from one that is not are not counted.
        return list(itertools.islice(rules, RULES_AT_MOST))

    kinds = (
        policy.messages,
        policy.boards,
        policy.files_in,
        policy.files_out,
        policy.tools,
        policy.searches,
        policy.queries,
        policy.things,
        policy.signals,
        policy.stop_requests,
        policy.stops,
    )
    told = {
        "digest": policy.digest(),
        # Rules there are that are not among those given: more of a kind than are given at once.
        "more": sum(max(0, len(kind) - RULES_AT_MOST) for kind in kinds),
        "messages": some(
            {
                "from": _names(rule.senders),
                "to": _names(rule.receivers),
                "schema": rule.schema,
                "hold": rule.hold,
                "not_with": _names(rule.not_with),
                # What a person may take off what this rule holds, vouching for it.
                "vouch": _names(rule.vouch),
            }
            for rule in policy.messages
        ),
        "boards": some(
            {"area": rule.area, "mode": rule.mode, "writers": _names(rule.writers), "readers": _names(rule.readers)}
            for rule in policy.boards
        ),
        "files_in": some(
            {
                "to": rule.to,
                "schema": rule.schema,
                "types": _names(rule.types),
                "max_bytes": rule.max_bytes,
                # Not as it is: what makes it, and into what.
                "by": None if rule.made is None else rule.made[0],
                "makes": None if rule.made is None else rule.made[1],
                # The most that may be made of it.
                "max_made_bytes": None if rule.made is None else rule.made[2],
                "labels": _names(rule.labels),
            }
            for rule in policy.files_in
        ),
        "files_out": some(
            {
                "actors": _names(rule.actors),
                "types": _names(rule.types),
                "max_bytes": rule.max_bytes,
                "hold": rule.hold,
                "not_with": _names(rule.not_with),
                "vouch": _names(rule.vouch),
            }
            for rule in policy.files_out
        ),
        "tools": some(
            {"actors": _names(rule.actors), "tool": rule.tool, "returns_untrusted": rule.returns_untrusted}
            for rule in policy.tools
        ),
        "searches": some(
            {
                "actors": _names(rule.actors),
                "collection": rule.collection,
                "max_passages": rule.max_passages,
                "returns_untrusted": rule.returns_untrusted,
                # What one who was answered comes to carry besides.
                "labels": _names(rule.labels),
            }
            for rule in policy.searches
        ),
        "queries": some(
            {
                "actors": _names(rule.actors),
                "source": rule.source,
                # The name of what the rule writes and what it writes, to the letter; neither where
                # the actor writes what it asks itself.
                "query": rule.query,
                "sql": rule.sql,
                # What the actor gives for it, each with its kind.
                "params": _names(f"{name}: {kind}" for name, kind in rule.params.items()),
                "max_rows": rule.max_rows,
                "returns_untrusted": rule.returns_untrusted,
                "labels": _names(rule.labels),
                # What one who asks must not carry.
                "not_with": _names(rule.not_with),
            }
            for rule in policy.queries
        ),
        "things": some(
            {"actors": _names(rule.actors), "types": _names(rule.types), "max_bytes": rule.max_bytes}
            for rule in policy.things
        ),
        "signals": some({"from": _names(rule.senders), "signal": rule.signal} for rule in policy.signals),
        "stop_requests": some(
            {
                "from": _names(rule.requesters),
                "targets": _names(rule.targets),
                "levels": sorted(level.value for level in rule.levels),
            }
            for rule in policy.stop_requests
        ),
        "stops": some(
            {
                "target": rule.target,
                "level": rule.level.value,
                "budget": rule.budget,
                "over": rule.over,
                "window_ms": rule.window_ms,
                "signal": rule.signal,
            }
            for rule in policy.stops
        ),
    }
    # Names there are, in the rules given, that are not among those given with them.
    told["names_more"] = cut
    return told


def of_run(run_file: Path) -> dict:
    """The policy a packed run carries, described."""
    try:
        if run_file.stat().st_size > RUN_AT_MOST:
            raise ScriptError(f"{run_file}: larger than a run's description is read")
        run = json.loads(run_file.read_text(encoding="utf-8"))
    except OSError as error:
        raise ScriptError(f"{run_file}: {error.strerror or error}") from error
    except (ValueError, RecursionError) as error:
        raise ScriptError(f"{run_file}: not a run's description: {error}") from error
    policy = run.get("policy") if isinstance(run, dict) else None
    if not isinstance(policy, dict):
        raise ScriptError(f"{run_file}: it carries no policy: a run is packed with `pscript pack`")
    try:
        return described(parse_policy(policy))
    except (PolicyError, UnicodeError, RecursionError) as error:
        raise ScriptError(f"{run_file}: its policy is not one: {error}") from error


def of_profile(profile: str, files: int = 1, remember: int = 0, ask_out: bool = False) -> dict:
    """The policy a run made of a profile would carry, described: as the run's own is, before it is made."""
    from . import starter

    written = starter.policy_of(profile, files, remember, ask_out)
    try:
        return described(parse_policy(tomllib.loads(written)))
    except (PolicyError, tomllib.TOMLDecodeError, UnicodeError, RecursionError) as error:
        raise ScriptError(f"the {profile} profile: its policy is not one: {error}") from error
