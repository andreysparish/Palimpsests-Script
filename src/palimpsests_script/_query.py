"""Query: what an actor asks of a source of records outside the run, and what it is answered.

A run may be given sources: a database of whoever runs it. Asking one is not the kernel's work and
not an actor's: a program of the run does it, and no actor is given the way to the source. An actor
asks the kernel, naming a source and either a query a rule of the policy writes, with what that query
takes, or, where a rule lets it, what it asks in its own words. The kernel records who asked what, and
from then on the actor carries what the rule says such an answer is marked with. Whoever asked the
source tells the kernel what came back: the names of the columns, and rows of what is under them. The
kernel holds the answer to what the rule allows, keeps it, and records how much the actor was shown.

What the kernel does not judge: what the source's language means, and so whether what was asked only
reads. That is the asking program's to hold, and the source's.

These are the kernel's own calls, kept in a file of their own only to keep `kernel.py` small: `Kernel`
is made of this class. See `kernel/src/kernel/query.rs`, which says the same.
"""

from __future__ import annotations

import json
from typing import TYPE_CHECKING

from . import journal as j
from .errors import ActorNotRunning, ScriptError
from .model import UNTRUSTED_PREFIX, canonical_digest
from .policy import is_collection, is_query_name, is_sql

if TYPE_CHECKING:
    from .kernel import Kernel

# The most columns an answer has, and the most characters a column's name has.
MAX_COLUMNS = 64
MAX_COLUMN = 128
# The most characters a text has in a row of an answer.
MAX_CELL = 4000
# The most bytes an answer has, written as it is kept: one that is larger could not be handed to the one
# who asked.
MAX_ANSWER_BYTES = 512 * 1024
_INT_MIN, _INT_MAX = -(2**63), 2**63 - 1


def _is_whole(value: object) -> bool:
    return type(value) is int and _INT_MIN <= value <= _INT_MAX


def _is_written(value: object, most: int) -> bool:
    """Whether a value is a text of no more than so many characters that can go into a record."""
    if not isinstance(value, str) or len(value) > most:
        return False
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


def _is_cell(value: object) -> bool:
    """Whether a value is what stands in a row: nothing, yes or no, a whole number, or a text."""
    return value is None or type(value) is bool or _is_whole(value) or _is_written(value, MAX_CELL)


def _shape(answer: object, most: int) -> tuple[int, int] | None:
    """How many rows and columns an answer has, if it is one."""
    if not isinstance(answer, dict) or set(answer) != {"columns", "rows"}:
        return None
    columns, rows = answer["columns"], answer["rows"]
    if not isinstance(columns, list) or not isinstance(rows, list):
        return None
    named = 1 <= len(columns) <= MAX_COLUMNS and all(_is_written(name, MAX_COLUMN) for name in columns)
    filled = len(rows) <= most and all(
        isinstance(row, list) and len(row) == len(columns) and all(_is_cell(cell) for cell in row) for row in rows
    )
    if not (named and filled):
        return None
    kept = json.dumps(answer, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return (len(rows), len(columns)) if len(kept.encode("utf-8")) <= MAX_ANSWER_BYTES else None


class Query:
    """The calls of the kernel that are about asking a source of records outside the run."""

    def _query_labels(self: Kernel, rule: int) -> list[str]:
        """What an actor comes to carry for being answered under a rule."""
        found = self.policy.queries[rule]
        own = [f"{UNTRUSTED_PREFIX}query:{found.source}"] if found.returns_untrusted else []
        return sorted({*found.labels, *own})

    def _query_let(self: Kernel, actor_id: str, source: str, name: str | None, about: dict) -> int:
        """The rule that lets this actor, carrying what it carries, ask this.

        Refused on the record where there is none: said apart, no rule at all, or rules that what the
        actor carries keeps it from.
        """
        carried = self._taint[actor_id]
        rule = self.policy.query_rule(actor_id, source, name, carried)
        if rule is not None:
            return rule
        kept = self.policy.query_kept_back(actor_id, source, name, carried)
        if kept is None:
            raise self._deny(actor_id, "query", "no rule allows it", **about)
        reason = "what the one who asks carries is let through by no rule"
        raise self._deny(actor_id, "query", reason, **about, labels=kept)

    def _query_asked(self: Kernel, actor_id: str, source: str, name: str, rule: int, asked: dict) -> int:
        """Record a question that a rule lets through, and give its number."""
        # Carried from when the question is let through, not from when an answer is recorded: the actor
        # may have the answer before that.
        labels = self._query_labels(rule)
        ask = self._next_id
        digest = canonical_digest(asked)
        self._keep(digest, asked)
        self._record(
            j.QUERY_ASKED,
            {
                "actor": actor_id,
                "ask": ask,
                "source": source,
                "query": name,
                "digest": digest,
                "rule": rule,
                "labels": labels,
            },
        )
        self._next_id += 1
        self._queries[ask] = (actor_id, rule)
        self._taint[actor_id].update(labels)
        return ask

    def query(self: Kernel, actor_id: str, source: str, name: str, params: object) -> int:
        """Let through an actor's asking of a query that a rule writes, with what the query takes.

        Returns its number; asking the source is not the kernel's job.
        """
        self._running(actor_id)
        self._spend(actor_id, "queries")
        self._texts(actor_id, "query", source=source, query=name)
        if not is_collection(source):
            raise self._deny(actor_id, "query", "not a source's name")
        if not is_query_name(name):
            raise self._deny(actor_id, "query", "not a query's name")
        rule = self._query_let(actor_id, source, name, {"source": source, "query": name})
        takes = self.policy.queries[rule].params

        def given(value: object, kind: str) -> bool:
            if kind == "text":
                return self._is_text(value)
            return _is_whole(value) if kind == "integer" else type(value) is bool

        if (
            not isinstance(params, dict)
            or set(params) != set(takes)
            or not all(given(params[key], kind) for key, kind in takes.items())
        ):
            raise self._deny(actor_id, "query", "what is given is not what the query takes", source=source, query=name)
        return self._query_asked(actor_id, source, name, rule, {"query": name, "params": dict(params)})

    def query_free(self: Kernel, actor_id: str, source: str, sql: str) -> int:
        """Let through what an actor asks of a source in its own words, where a rule lets it write that.

        Returns its number. Recorded with no query's name.
        """
        self._running(actor_id)
        self._spend(actor_id, "queries")
        self._texts(actor_id, "query", source=source)
        if not is_collection(source):
            raise self._deny(actor_id, "query", "not a source's name")
        if not is_sql(sql):
            raise self._deny(actor_id, "query", "what is asked is nothing, or longer than is taken", source=source)
        rule = self._query_let(actor_id, source, None, {"source": source})
        return self._query_asked(actor_id, source, "", rule, {"sql": sql})

    def queried(self: Kernel, ask: int) -> object:
        """The rule that let an open question through, if it is open."""
        open_ = self._queries.get(ask) if type(ask) is int else None
        return None if open_ is None else self.policy.queries[open_[1]]

    def _querying(self: Kernel, ask: int) -> tuple[str, int]:
        """The open question of that number, if the one who asked can still be answered."""
        self._serving()
        if type(ask) is not int or ask not in self._queries:
            raise ScriptError(f"no open query {ask}")
        actor_id, rule = self._queries[ask]
        if not self._deliverable(actor_id):
            reason = f"actor is {self.states[actor_id].value}"
            self._record(j.QUERY_FAILED, {"actor": actor_id, "ask": ask, "reason": reason})
            del self._queries[ask]
            # Said apart from a question that is not open and from an answer written wrongly: whoever
            # asked the source has nothing more to do about this one.
            raise ActorNotRunning(f"query {ask} dropped: {reason}")
        return actor_id, rule

    def query_answer(self: Kernel, ask: int, answer: object) -> str:
        """Record what came back for an open question, and give the digest it was recorded under.

        What is handed to the one who asked is what has that digest, and is handed over only once this
        has said so. The answer is held to what the rule allows; one that is not as an answer is written
        is refused, and the question stays open.
        """
        actor_id, rule = self._querying(ask)
        most = self.policy.queries[rule].max_rows
        shape = _shape(answer, most)
        if shape is None:
            raise ScriptError(
                f"an answer is the names of 1 to {MAX_COLUMNS} columns, each of at most {MAX_COLUMN} "
                f"characters, and at most {most} rows of as many things, each nothing, true or false, a "
                f"whole number, or a text of at most {MAX_CELL} characters; and no more than "
                f"{MAX_ANSWER_BYTES} bytes in all"
            )
        found = {"columns": list(answer["columns"]), "rows": [list(row) for row in answer["rows"]]}
        digest = canonical_digest(found)
        self._keep(digest, found)
        self._record(
            j.QUERY_ANSWERED,
            {
                "actor": actor_id,
                "ask": ask,
                "digest": digest,
                "rows": shape[0],
                "columns": shape[1],
                "labels": self._query_labels(rule),
            },
        )
        del self._queries[ask]
        return digest

    def query_fail(self: Kernel, ask: int, reason: str) -> None:
        """Record that an open question could not be answered, and why."""
        actor_id, _ = self._querying(ask)
        self._operator(reason)
        self._record(j.QUERY_FAILED, {"actor": actor_id, "ask": ask, "reason": reason})
        del self._queries[ask]
