"""Writing a message's body with a model, token by token, held to its form.

The writer keeps what the model has been given so far and what it is still
to be given. Text that is not the model's to decide (what the writer was
told to say, and the fixed stretches of the body) is handed to it as it
is. Where a value goes, the model is asked for its scores, and of the
tokens whose text may be written there the one it scores highest is taken.
There is no chance in it: the same model on the same machine, given the
same text, writes the same body.

Every pass over the model is one step, and before each the writer asks:
`step` is called first, and if it does not come back the pass is not made.
That is the whole of how a stop reaches the writer in the middle of a
body. What the model is given to read goes to it a stretch at a time, a
step for each, so that reading a long text is not one long pass that
nothing can come between.

How much a model writes is bounded where it could go on for ever: text.
A text that has used up its tokens, or that the model would end (its
highest score is for a token with no text: its way of saying there is no
more), is ended there. A number or a true-or-false is never made up for
it: those are short by their nature and are always the model's own, and if
it has no token that could begin one, nothing is written at all.
"""

from __future__ import annotations

import time
from collections.abc import Callable, Sequence
from typing import Any

from .backend import Backend, Entry
from .grammar import Grammar, Position

SEQUENCE = 0
# How many tokens of what it is to read a model is given in one pass, when
# whoever makes the writer does not say. An actor says: see its own default.
READ_AT_ONCE = 32
# How many places the tokens allowed there are remembered for.
REMEMBERED = 4096


class ContextFull(RuntimeError):
    """What the model was to be given does not fit in what it can hold."""


class CannotWrite(RuntimeError):
    """The model has no token for a value that must be its own."""


def best(scores: Any, allowed: Sequence[int]) -> int:
    """Of the tokens allowed, the one scored highest; of equals, the first.

    `allowed` is in rising order, so of equals it is the lowest token.
    """
    if hasattr(scores, "take"):  # an array: the comparing is done outside Python
        return allowed[int(scores.take(allowed).argmax())]
    return max(allowed, key=scores.__getitem__)


def top(scores: Any) -> int:
    """Of all tokens, the one scored highest; of equals, the lowest."""
    if hasattr(scores, "argmax"):
        return int(scores.argmax())
    return max(range(len(scores)), key=scores.__getitem__)


class Writer:
    def __init__(
        self,
        backend: Backend,
        step: Callable[[], None],
        limit: int = 4096,
        clock: Callable[[], float] = time.perf_counter,
        read_at_once: int = READ_AT_ONCE,
    ) -> None:
        self._backend = backend
        self._step = step
        self._limit = limit
        # Fewer at once is a shorter wait for a stop and a slower reading:
        # a model reads many tokens in one pass far faster than one by one.
        self._at_once = max(1, read_at_once)
        self._clock = clock
        # How long each pass took, in seconds: those over one token, and
        # those over several (with how many). Most of the first are a token
        # the model has just written, and all of the second are reading.
        self.single: list[float] = []
        self.several: list[tuple[int, float]] = []
        self._held = 0  # tokens the model has been given
        self._waiting: list[int] = []  # tokens it is still to be given
        self._pieces: list[str] = []  # the text of every token, once known
        self._by_first: dict[str, list[int]] = {}  # tokens by the first letter of their text
        # Kept by the grammar itself, not by where it happens to be in memory.
        self._masks: dict[tuple[Grammar, Position], list[int]] = {}
        self._texts: dict[tuple[Grammar, int], tuple[list[int], list[int], list[int]]] = {}

    def reset(self) -> None:
        """Forget everything the model was given."""
        self._backend.seq_remove(SEQUENCE)
        self._held = 0
        self._waiting = []

    def give(self, text: str) -> None:
        """Text for the model to have read before it goes on."""
        first = self._held == 0 and not self._waiting
        self._waiting.extend(self._backend.tokenize(text, add_special=first))

    def room(self) -> int:
        """How many more tokens the model can hold, after what it holds and what waits to be read."""
        return self._limit - self._held - len(self._waiting)

    def _pass(self, tokens: list[int], wanted: bool) -> Any:
        """One pass over some tokens, asked for first. One step."""
        self._step()
        entry = Entry(SEQUENCE, tuple(tokens), start_pos=self._held, wants_logits=wanted)
        began = self._clock()
        scores = self._backend.decode([entry])
        took = self._clock() - began
        if len(tokens) == 1:
            self.single.append(took)
        else:
            self.several.append((len(tokens), took))
        self._held += len(tokens)
        return scores.get(SEQUENCE)

    def _scores(self) -> Any:
        """The model reads what is waiting, a stretch to a pass, and scores every token after it."""
        if not self._waiting:
            raise ValueError("the model has been given nothing to go on from")
        if self._held + len(self._waiting) > self._limit:
            raise ContextFull(f"{self._held + len(self._waiting)} tokens, and the model holds {self._limit}")
        while len(self._waiting) > self._at_once:
            self._pass(self._waiting[: self._at_once], wanted=False)
            del self._waiting[: self._at_once]
        scores = self._pass(self._waiting, wanted=True)
        self._waiting = []
        if not self._pieces:
            self._know(len(scores))
        return scores

    def _know(self, count: int) -> None:
        """Turn every token into its text, once."""
        self._pieces = [self._backend.detokenize([token]) for token in range(count)]
        for token, piece in enumerate(self._pieces):
            if piece:
                self._by_first.setdefault(piece[0], []).append(token)

    def learn(self, grammar: Grammar) -> None:
        """Do now what would otherwise be done between two steps.

        Turning a whole vocabulary into text, and sorting out which tokens
        can stand in a text, takes a model with many tokens a good part of
        a second. Done when it first comes up, that is time between two
        asks in which a stop is not heard. So it is done before the first
        step, where the backend says how many tokens it has.
        """
        count = getattr(self._backend, "n_tokens", None)
        if not self._pieces and callable(count):
            self._know(int(count()))
        if not self._pieces:
            return
        at = grammar.start()
        while not grammar.complete(at):
            if grammar.kind(at) == "str":
                self._text(grammar, at.part)
            more = grammar.fixed(at) or grammar.finish(at)
            moved = grammar.advance(at, more)
            if moved is None:  # pragma: no cover - the grammar takes its own endings
                return
            at = moved

    def _text(self, grammar: Grammar, part: int) -> tuple[list[int], list[int], list[int]]:
        """The tokens that can stand in the text at a part: plain ones with their lengths, and those that end it."""
        key = (grammar, part)
        if key not in self._texts:
            empty = Position(part, 0)
            plain, lengths, ending = [], [], []
            for token, piece in enumerate(self._pieces):
                if '"' in piece:
                    ending.append(token)
                elif piece and (moved := grammar.advance(empty, piece)) is not None and moved.part == part:
                    plain.append(token)
                    lengths.append(len(piece))
            self._texts[key] = (plain, lengths, ending)
        return self._texts[key]

    def _allowed(self, grammar: Grammar, at: Position) -> list[int]:
        """The tokens whose text may be written at a position, in rising order."""
        pieces = self._pieces
        if grammar.kind(at) != "str":
            key = (grammar, at)
            if key in self._masks:
                return self._masks[key]
            # Few letters can come first here, so few tokens need looking at.
            tokens = [
                token
                for letter, group in self._by_first.items()
                if grammar.advance(at, letter) is not None
                for token in group
                if grammar.advance(at, pieces[token]) is not None
            ]
            tokens.sort()
            if len(self._masks) < REMEMBERED:
                self._masks[key] = tokens
            return tokens
        # Text: most tokens are plain letters, and whether one fits is only a
        # matter of its length. Those are sorted out once for each place.
        plain, lengths, ending = self._text(grammar, at.part)
        room = grammar.room(at)
        fitting = [token for token, length in zip(plain, lengths, strict=True) if length <= room]
        closing = [token for token in ending if grammar.advance(at, pieces[token]) is not None]
        return sorted(fitting + closing) if closing else fitting

    def write(self, grammar: Grammar, max_tokens: int) -> str:
        """Write one body. Its texts take at most `max_tokens` tokens between them."""
        at = grammar.start()
        written: list[str] = []
        of_text = 0
        while not grammar.complete(at):
            text = grammar.fixed(at)
            kind = grammar.kind(at)
            if text:
                self.give(text)
            elif kind == "str" and of_text >= max_tokens:
                text = grammar.finish(at)
                self.give(text)
            else:
                scores = self._scores()
                allowed = self._allowed(grammar, at)
                # A model's way of saying there is no more: its highest score is for a token with no text.
                no_more = kind == "str" and self._pieces[top(scores)] == ""
                if allowed and not no_more:
                    token = best(scores, allowed)
                    text = self._pieces[token]
                    self._waiting.append(token)
                    of_text += kind == "str"
                elif kind == "str" or at.inner not in ("", "-"):
                    # A text can be cut short. A number or a word that was begun is
                    # the model's own as far as it goes, and is ended as it stands.
                    text = grammar.finish(at)
                    self.give(text)
                else:
                    raise CannotWrite(f"the model has no token that begins a value of kind {kind!r}")
            moved = grammar.advance(at, text)
            if moved is None:  # pragma: no cover - the grammar gave or allowed this text itself
                raise AssertionError(f"the grammar does not take {text!r} where it said it would")
            at = moved
            written.append(text)
        return "".join(written)
