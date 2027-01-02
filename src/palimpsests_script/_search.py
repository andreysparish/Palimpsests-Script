"""Search: what an actor asks of the run's knowledge, and what it is answered.

A run may keep collections of texts to be read. Searching them is not the
kernel's work and not an actor's: a program of the run does it, and no
actor is given the texts. An actor asks the kernel, naming a collection
and what it looks for; a rule of the policy must let that actor search
that collection. The kernel records who asked what, and from then on the
actor carries what the rule says such an answer is marked with. Whoever
searched tells the kernel what was found: passages, each with the digest
of the document it is from, where in it, and its text. The kernel holds
the answer to what the rule allows, keeps it, and records which documents
the actor was shown.

These are the kernel's own calls, kept in a file of their own only to keep
`kernel.py` small: `Kernel` is made of this class. See
`kernel/src/kernel/search.rs`, which says the same.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from . import journal as j
from .errors import ActorNotRunning, ScriptError
from .model import UNTRUSTED_PREFIX, canonical_digest, is_digest
from .policy import is_collection

if TYPE_CHECKING:
    from .kernel import Kernel

# The most characters a passage's text has.
MAX_PASSAGE = 4000
_INT_MAX = 2**63 - 1


def _is_passage(value: object) -> bool:
    """Whether a value is one passage: the document it is from, where in it, and its text."""
    if not isinstance(value, dict) or set(value) != {"doc", "at", "text"}:
        return False
    doc, at, text = value["doc"], value["at"], value["text"]
    if not isinstance(doc, str) or not is_digest(doc) or type(at) is not int or not 0 <= at <= _INT_MAX:
        return False
    if not isinstance(text, str) or len(text) > MAX_PASSAGE:
        return False
    try:
        text.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


class Search:
    """The calls of the kernel that are about searching what the run keeps to be read."""

    def _search_labels(self: Kernel, rule: int) -> list[str]:
        """What an actor comes to carry for being answered under a rule."""
        found = self.policy.searches[rule]
        own = [f"{UNTRUSTED_PREFIX}search:{found.collection}"] if found.returns_untrusted else []
        return sorted({*found.labels, *own})

    def search(self: Kernel, actor_id: str, collection: str, query: str) -> int:
        """Let an actor's question through. Returns its number; searching is not the kernel's job."""
        self._running(actor_id)
        self._spend(actor_id, "searches")
        self._texts(actor_id, "search", collection=collection, query=query)
        if not is_collection(collection):
            raise self._deny(actor_id, "search", "not a collection's name")
        rule = self.policy.search_rule(actor_id, collection)
        if rule is None:
            raise self._deny(actor_id, "search", "no rule allows it", collection=collection)
        # Carried from when the question is let through, not from when an answer is recorded: the actor
        # may have the answer before that.
        labels = self._search_labels(rule)
        ask = self._next_id
        asked = {"query": query}
        digest = canonical_digest(asked)
        self._keep(digest, asked)
        self._record(
            j.SEARCH_ASKED,
            {
                "actor": actor_id,
                "ask": ask,
                "collection": collection,
                "digest": digest,
                "rule": rule,
                "labels": labels,
            },
        )
        self._next_id += 1
        self._asks[ask] = (actor_id, rule)
        self._taint[actor_id].update(labels)
        return ask

    def _asked(self: Kernel, ask: int) -> tuple[str, int]:
        """The open question of that number, if the one who asked can still be answered."""
        self._serving()
        if type(ask) is not int or ask not in self._asks:
            raise ScriptError(f"no open search {ask}")
        actor_id, rule = self._asks[ask]
        if not self._deliverable(actor_id):
            reason = f"actor is {self.states[actor_id].value}"
            self._record(j.SEARCH_FAILED, {"actor": actor_id, "ask": ask, "reason": reason})
            del self._asks[ask]
            # Said apart from a question that is not open and from an answer written wrongly: whoever
            # searched has nothing more to do about this one.
            raise ActorNotRunning(f"search {ask} dropped: {reason}")
        return actor_id, rule

    def search_answer(self: Kernel, ask: int, passages: object) -> str:
        """Record what was found for an open question, and give the digest it was recorded under.

        What is handed to the one who asked is what has that digest, and is handed over only once this
        has said so. The answer is held to what the rule allows; one that is not as an answer is written
        is refused, and the question stays open.
        """
        actor_id, rule = self._asked(ask)
        most = self.policy.searches[rule].max_passages
        if not isinstance(passages, list) or len(passages) > most or not all(_is_passage(one) for one in passages):
            raise ScriptError(
                f"an answer is at most {most} passages, each a document's digest, a place in it and a text "
                f"of at most {MAX_PASSAGE} characters"
            )
        found = [{"doc": one["doc"], "at": one["at"], "text": one["text"]} for one in passages]
        digest = canonical_digest(found)
        self._keep(digest, found)
        self._record(
            j.SEARCH_ANSWERED,
            {
                "actor": actor_id,
                "ask": ask,
                "digest": digest,
                "docs": sorted({one["doc"] for one in found}),
                "passages": len(found),
                "labels": self._search_labels(rule),
            },
        )
        del self._asks[ask]
        return digest

    def search_fail(self: Kernel, ask: int, reason: str) -> None:
        """Record that an open question could not be answered, and why."""
        actor_id, _ = self._asked(ask)
        self._operator(reason)
        self._record(j.SEARCH_FAILED, {"actor": actor_id, "ask": ask, "reason": reason})
        del self._asks[ask]
