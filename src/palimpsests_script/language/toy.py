"""A model with no weights: for trying everything around a model without one.

It has a small vocabulary of pieces of text and scores them by a fixed rule
from everything it has been given so far and a seed. What it writes means
nothing. It is the same every time, on every machine, and that is what it
is for: the kernel, the grammar and the stops can be tried against it, and
a difference between two runs is a difference in them.
"""

from __future__ import annotations

import hashlib
import struct
from collections.abc import Sequence
from typing import Any

# Pieces a writer needs to be able to pick: words, with and without a space
# in front; the signs JSON is written with, alone and run together the way a
# real vocabulary has them; digits; and pieces no grammar here lets through.
_WORDS = [
    "the",
    "a",
    "to",
    "of",
    "and",
    "is",
    "it",
    "we",
    "you",
    "this",
    "that",
    "task",
    "report",
    "plan",
    "step",
    "done",
    "ready",
    "wait",
    "next",
    "first",
    "last",
    "hello",
    "thanks",
    "please",
    "check",
    "send",
    "read",
    "write",
    "count",
    "stop",
    "go",
    "on",
    "yes",
    "no",
    "maybe",
    "result",
    "answer",
    "question",
    "one",
    "two",
    "three",
    "four",
    "five",
    "again",
    "later",
    "now",
    "here",
    "there",
    "good",
    "bad",
    "new",
    "old",
    "small",
    "large",
]
_SIGNS = [
    '"',
    '",',
    '":',
    '"}',
    '","',
    "{",
    "}",
    ",",
    ":",
    '{"',
    "\\",
    "\\n",
    "\n",
    "\t",
    " ",
    ".",
    "!",
    "?",
    "-",
    "true",
    "false",
    "tr",
    "ue",
    "fal",
    "se",
    "null",
]
VOCABULARY: tuple[str, ...] = (
    "",
    *_SIGNS,
    *[str(n) for n in range(10)],
    "10",
    "42",
    "00",
    *_WORDS,
    *[" " + word for word in _WORDS],
)
_ID = {piece: token for token, piece in enumerate(VOCABULARY)}
_LONGEST = max(len(piece) for piece in VOCABULARY)


class ToyBackend:
    """Scores from a rule. Token 0 is "nothing more to say" and has no text."""

    def __init__(self, seed: int = 0) -> None:
        self._seed = seed
        self._sequences: dict[int, list[int]] = {}
        self.passes = 0  # how many passes were made: what a step of the kernel's is spent on

    def tokenize(self, text: str, *, add_special: bool = True) -> list[int]:
        tokens = []
        at = 0
        while at < len(text):
            # The longest piece that fits; a letter that is in no piece is passed over.
            for length in range(min(_LONGEST, len(text) - at), 0, -1):
                token = _ID.get(text[at : at + length])
                if token is not None:
                    tokens.append(token)
                    at += length
                    break
            else:
                at += 1
        return tokens

    def detokenize(self, tokens: Sequence[int]) -> str:
        return "".join(VOCABULARY[token] for token in tokens)

    def n_tokens(self) -> int:
        return len(VOCABULARY)

    def decode(self, entries: Sequence[Any]) -> dict[int, list[float]]:
        scores = {}
        for entry in entries:
            sequence = self._sequences.setdefault(entry.seq_id, [])
            if entry.start_pos != len(sequence):
                raise ValueError(f"sequence {entry.seq_id} is {len(sequence)} tokens long, not {entry.start_pos}")
            sequence.extend(entry.tokens)
            if entry.wants_logits:
                given = ",".join(map(str, sequence))
                # A fixed rule that looks like no rule: the bytes of a digest, four to a score.
                stream = hashlib.shake_256(f"{self._seed}|{given}".encode()).digest(4 * len(VOCABULARY))
                scores[entry.seq_id] = [number / 2**32 for (number,) in struct.iter_unpack(">I", stream)]
        self.passes += 1
        return scores

    def seq_remove(self, seq_id: int, p0: int = -1, p1: int = -1) -> None:
        sequence = self._sequences.get(seq_id, [])
        start = 0 if p0 < 0 else p0
        end = len(sequence) if p1 < 0 else p1
        del sequence[start:end]

    def close(self) -> None:
        self._sequences.clear()
