"""What a model is reached through: a few primitives, and nothing that decides.

A backend turns text into tokens and back, and makes one pass over the
tokens it is given that comes back with a score for every token there is.
What to do with the scores is not the backend's business.

This is the surface the Palimpsests library's native level is written
against (its `NativeBackend`), in the part a single writer needs. The
library's backend over llama.cpp is used as it is; nothing of the library
is needed to run without it.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any, Protocol


@dataclass(frozen=True)
class Entry:
    """Tokens for one pass: whose they are, where they go, and whether scores are wanted back.

    It has the fields of the library's `BatchEntry`, by the same names.
    """

    seq_id: int
    tokens: Sequence[int]
    start_pos: int = 0
    wants_logits: bool = True


class Backend(Protocol):
    def tokenize(self, text: str, *, add_special: bool = True) -> list[int]: ...

    def detokenize(self, tokens: Sequence[int]) -> str: ...

    def decode(self, entries: Sequence[Any]) -> dict[int, Any]:
        """One pass. For each sequence that wanted them, the scores of every token after its last one."""
        ...

    def seq_remove(self, seq_id: int, p0: int = -1, p1: int = -1) -> None: ...

    def close(self) -> None: ...


class PlainText:
    """The library's backend over llama.cpp, with text taken and given as text and nothing else.

    A model's vocabulary has tokens that are not text: the marks that end a
    turn or begin a role. The library reads their written forms in text as
    those tokens, and writes those tokens out as their written forms. Under
    a kernel neither will do: what one actor wrote would be read by the
    next as marks, and a model's own mark for "no more" would be written
    into a message as letters. Here text is only ever text: a mark's
    written form is read as the letters it is made of, and a token that is
    a mark has no text at all, so no grammar takes it.

    A vocabulary may also hold tokens its maker added, and some models keep
    their marks for a turn or a role among those. llama.cpp reads the
    written form of such a token as the token whatever it is told. So every
    token a model's maker added whose written form is longer than one
    character is taken for a mark here: it has no text, and a text that
    holds its written form is read in pieces, cut inside every such form,
    so that it is never read whole. What is lost is that a model with such
    a token for a common word reads that word as its letters.

    The calls are made on the library's own handle to llama.cpp. A version
    of the library that does not have it where this looks is refused: this
    is not done by halves.
    """

    # What llama.cpp says of a token its maker added (`LLAMA_TOKEN_ATTR_USER_DEFINED`).
    _ADDED = 1 << 4

    def __init__(self, inner: Any) -> None:
        self._inner = inner
        self._lib = getattr(inner, "_lib", None)
        self._vocab = getattr(inner, "_vocab", None)
        calls = ("llama_tokenize", "llama_token_to_piece")
        if self._vocab is None or not all(hasattr(self._lib, call) for call in calls):
            raise RuntimeError("this version of the Palimpsests library cannot be asked for text that is only text")
        # Tokens that are taken for marks, and where a text is to be cut so that none is read whole.
        self._marks: frozenset[int] = frozenset()
        self._inside: Any = None
        if hasattr(self._lib, "llama_n_vocab"):
            # How many tokens the model has: with it, a writer learns them before its first step.
            self.n_tokens = lambda: int(self._lib.llama_n_vocab(self._vocab))
            if not hasattr(self._lib, "llama_vocab_get_attr"):
                raise RuntimeError("this version of the Palimpsests library cannot be asked what a token is")
            self._learn_marks()

    def _learn_marks(self) -> None:
        import re

        added = getattr(self._lib, "LLAMA_TOKEN_ATTR_USER_DEFINED", self._ADDED)
        forms: dict[int, str] = {}
        for token in range(self.n_tokens()):
            if int(self._lib.llama_vocab_get_attr(self._vocab, token)) & added:
                form = self._piece(token, True).decode("utf-8", errors="replace")
                if len(form) > 1:
                    forms[token] = form
        self._marks = frozenset(forms)
        if forms:
            # Every place where a form begins, those that overlap included.
            longest_first = sorted(set(forms.values()), key=len, reverse=True)
            self._inside = re.compile("(?=" + "|".join(re.escape(form) for form in longest_first) + ")")

    def _piece(self, token: int, written_out: bool) -> bytes:
        import ctypes

        size = 64
        for _ in range(2):
            piece = (ctypes.c_char * size)()
            count = self._lib.llama_token_to_piece(self._vocab, int(token), piece, size, 0, written_out)
            if count >= 0:
                return bytes(piece[:count])
            size = -count
        raise RuntimeError(f"token {token} could not be turned into text")

    def tokenize(self, text: str, *, add_special: bool = True) -> list[int]:
        if self._inside is None:
            return self._tokens(text, add_special)
        # Cut one character into every written form of a mark: read in such pieces, no form is whole.
        cuts = sorted({found.start() + 1 for found in self._inside.finditer(text)})
        tokens: list[int] = []
        for begin, end in zip([0, *cuts], [*cuts, len(text)], strict=True):
            tokens += self._tokens(text[begin:end], add_special and begin == 0)
        return tokens

    def _tokens(self, text: str, add_special: bool) -> list[int]:
        import ctypes

        raw = text.encode("utf-8")
        size = len(raw) + 16
        for _ in range(2):
            tokens = (ctypes.c_int32 * size)()
            # The last is whether marks written out in the text are read as marks: never.
            count = self._lib.llama_tokenize(self._vocab, raw, len(raw), tokens, size, add_special, False)
            if count >= 0:
                return [int(tokens[at]) for at in range(count)]
            size = -count  # it says how much room it needs
        raise RuntimeError("the text could not be turned into tokens")

    def detokenize(self, tokens: Sequence[int]) -> str:
        out = bytearray()
        for token in tokens:
            # Whether a mark is written out: never, so a mark has no text.
            if int(token) not in self._marks:
                out.extend(self._piece(int(token), False))
        return out.decode("utf-8", errors="replace")

    def decode(self, entries: Sequence[Any]) -> dict[int, Any]:
        return self._inner.decode(entries)

    def seq_remove(self, seq_id: int, p0: int = -1, p1: int = -1) -> None:
        self._inner.seq_remove(seq_id, p0, p1)

    def close(self) -> None:
        self._inner.close()


def llamacpp(model: str, n_ctx: int = 4096) -> Backend:
    """The Palimpsests library's backend over llama.cpp, for a model in a GGUF file.

    Needs the library with its native part: `pip install "palimpsests-script[native]"`.
    """
    try:
        from palimpsests.providers.native.llamacpp_backend import LlamaCppBackend
    except ImportError as error:  # pragma: no cover - depends on what is installed
        raise RuntimeError(
            'a model in a file needs the Palimpsests library: pip install "palimpsests-script[native]"'
        ) from error
    return PlainText(LlamaCppBackend(model_path=model, n_ctx=n_ctx, n_seq_max=1))  # pragma: no cover - needs a model
