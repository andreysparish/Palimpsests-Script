"""The form of a message's body, as something text can be held to letter by letter.

A body is a table with the fields its schema names. Written out it is JSON
in one fixed way: the fields in the schema's order, no spaces, like

    {"text":"...","count":12,"done":true}

Most of that is not for a model to decide: the brackets, the names and the
commas are the same every time. What is left are the places where a value
goes, and for each kind of value there is a rule for what may be written
there:

- text: anything but a quote, a backslash or a control character, up to a
  length; it ends at the quote. So what is written needs no escapes, and
  cannot close its own quotes early and go on as something else;
- a whole number: an optional minus, then digits with no needless zero in
  front, up to a length;
- true or false.

Lists and tables as values are not written under this grammar: a schema
that has them is refused when the grammar is made.

A `Grammar` does not hold a position. A position is a small value of its
own, so that many can be tried from the same one.
"""

from __future__ import annotations

import json
from dataclasses import dataclass

# The longest text and the longest number a grammar lets be written, unless told otherwise.
MAX_TEXT = 2000
MAX_DIGITS = 15


class GrammarError(ValueError):
    """A schema that cannot be written under this grammar."""


@dataclass(frozen=True)
class _Part:
    """One stretch of a body: what is fixed, or a place for a value."""

    kind: str  # "fixed", "str", "int" or "bool"
    text: str = ""  # for "fixed": what it is


@dataclass(frozen=True)
class Position:
    """Where in the body the writing has come to.

    `part` is which stretch; `inner` is what has been written of it: for
    fixed text and for text how many letters, for a number and for
    true-or-false the letters themselves.
    """

    part: int = 0
    inner: int | str = 0


class Grammar:
    """The form of the body of one schema."""

    def __init__(self, fields: dict[str, str], max_text: int = MAX_TEXT) -> None:
        if not isinstance(fields, dict) or not all(
            isinstance(k, str) and isinstance(v, str) for k, v in fields.items()
        ):
            raise GrammarError("a schema's fields are names with the kind of value each takes")
        if type(max_text) is not int or max_text < 0:
            raise GrammarError("the longest text is a whole number from zero up")
        self.max_text = max_text
        parts: list[_Part] = []
        fixed = "{"
        for index, (name, kind) in enumerate(fields.items()):
            if kind not in ("str", "int", "bool"):
                raise GrammarError(f"field {name!r}: a value of kind {kind!r} is not written under this grammar")
            fixed += ("," if index else "") + json.dumps(name, ensure_ascii=False) + ":"
            if kind == "str":
                # The quotes belong to what is fixed: the text between them is the place.
                parts += [_Part("fixed", fixed + '"'), _Part("str")]
                fixed = '"'
            else:
                parts += [_Part("fixed", fixed), _Part(kind)]
                fixed = ""
        parts.append(_Part("fixed", fixed + "}"))
        self._parts = tuple(parts)

    # ---- where the writing is -------------------------------------------------

    def start(self) -> Position:
        return Position()

    def complete(self, at: Position) -> bool:
        """Whether the whole body has been written."""
        return at.part == len(self._parts)

    def kind(self, at: Position) -> str:
        """What is being written at a position: "fixed", "str", "int", "bool", or "end"."""
        return "end" if self.complete(at) else self._parts[at.part].kind

    def fixed(self, at: Position) -> str:
        """What must be written next whatever anyone wants; empty where there is a choice."""
        if self.kind(at) != "fixed":
            return ""
        return self._parts[at.part].text[at.inner :]  # type: ignore[index]

    def room(self, at: Position) -> int:
        """How many more letters a text may take at a position; nothing elsewhere."""
        return self.max_text - at.inner if self.kind(at) == "str" else 0  # type: ignore[operator]

    # ---- writing ---------------------------------------------------------------

    def _after(self, part: int) -> Position:
        """The position past a stretch that is done."""
        part += 1
        lettered = part < len(self._parts) and self._parts[part].kind in ("int", "bool")
        return Position(part, "" if lettered else 0)

    def _letter(self, at: Position, letter: str) -> Position | None:
        """The position after one more letter, or None if that letter cannot come here."""
        part = self._parts[at.part]
        if part.kind == "fixed":
            if part.text[at.inner] != letter:  # type: ignore[index]
                return None
            inner = at.inner + 1  # type: ignore[operator]
            return self._after(at.part) if inner == len(part.text) else Position(at.part, inner)
        if part.kind == "str":
            if letter == '"':
                return self._letter(self._after(at.part), letter)
            if letter == "\\" or ord(letter) < 0x20 or ord(letter) == 0x7F or 0xD800 <= ord(letter) <= 0xDFFF:
                return None
            # What stands for "this could not be read as text" is not text.
            if letter == "\ufffd" or at.inner >= self.max_text:  # type: ignore[operator]
                return None
            return Position(at.part, at.inner + 1)  # type: ignore[operator]
        if part.kind == "int":
            digits: str = at.inner  # type: ignore[assignment]
            if letter == "-" and digits == "":
                return Position(at.part, "-")
            if letter.isascii() and letter.isdigit():
                # No zero in front of other digits, and no minus zero: one way to write each number.
                if digits == "0" or (digits == "-" and letter == "0") or len(digits.lstrip("-")) >= MAX_DIGITS:
                    return None
                return Position(at.part, digits + letter)
            if digits in ("", "-"):
                return None
            return self._letter(self._after(at.part), letter)
        # true or false: which of the two is known from the first letter
        so_far: str = at.inner  # type: ignore[assignment]
        for word in ("true", "false"):
            if word.startswith(so_far + letter):
                return self._after(at.part) if so_far + letter == word else Position(at.part, so_far + letter)
        return None

    def advance(self, at: Position, text: str) -> Position | None:
        """The position after `text`, or None if it cannot be written here.

        Text that goes on past the end of the body cannot be written, and
        neither can no text at all: every step must get somewhere.
        """
        if not text:
            return None
        for letter in text:
            if self.complete(at):
                return None
            moved = self._letter(at, letter)
            if moved is None:
                return None
            at = moved
        return at

    def finish(self, at: Position) -> str:
        """The shortest text that ends the value being written and gets to what is fixed after it.

        For when a value has to end now: the writer has no steps left, or
        nothing it could write would fit. Nothing where no value is being
        written.
        """
        kind = self.kind(at)
        if kind in ("fixed", "end"):
            return ""
        if kind == "bool":
            so_far: str = at.inner  # type: ignore[assignment]
            return ("true" if so_far.startswith("t") else "false")[len(so_far) :]
        # Text and numbers end at the first letter of what is fixed after them.
        after = self._parts[at.part + 1].text[0]
        if kind == "int" and at.inner in ("", "-"):
            return ("0" if at.inner == "" else "1") + after
        return after
