"""What was said before in a run: kept on the kernel's board, and given to the model again.

An actor answers each message from what it is and that message alone. One that is told to
remember (`"remembers"` in its description) asks the kernel, before each reply, for what
was said before, and after each reply that was sent has the kernel keep that too: what it
was given, cut short, and what it wrote. It is kept in one area of the board as one value,
the last exchanges with the earliest first, which a rule of the policy must let this actor
write and read.

So what the model is shown again is the kernel's to give, and is on the record: the patch
that put it there is named by its digest and kept beside the journal, and each reading is
recorded. Whatever labels the actor had taken go with the area and come back with each
reading. Nothing is carried in the actor's process from one reply to the next: what it
has of an earlier reply while it writes is what the kernel gave it for this one.

The model may be given less than the actor was: only as many of the latest exchanges as it
holds with the message in hand. How many it was given is counted in the actor's report,
and is not in the journal.

What is said before is given to the model as passages are: every line of it begins with
`| `, and no line about it does, so that nothing written in it can say where it ends or
that something else begins.

What this does not do: the kernel does not look at what is kept (it is the actor that cuts
it and says what it was given); one that reads the area is given all of it or none; and
what is kept is the run's: it is gone from the board when the run ends. Each change of it
stays beside the journal, under its digest, with the beginnings of the documents in it.
"""

from __future__ import annotations

import json
from typing import Any

# How many exchanges are kept unless the description says, and the most it can say.
EXCHANGES = 6
EXCHANGES_AT_MOST = 64
# How many letters of them all are kept, and of what the actor was given in one of them.
LETTERS = 6000
HEARD = 1200
LETTERS_AT_MOST = 50_000
# The key of the one value an area that keeps the latest holds.
KEY = "value"


class RecallError(ValueError):
    """A description says to remember in a way that cannot be."""


def read_remembers(given: object, max_body: int) -> dict[str, Any]:
    """What a description says of remembering, checked and with what it leaves unsaid filled in."""
    if not isinstance(given, dict) or set(given) - {"area", "exchanges", "letters", "heard"}:
        raise RecallError('"remembers" is an "area", and if said how many "exchanges", "letters" and "heard"')
    area = given.get("area")
    if not isinstance(area, str) or not 1 <= len(area) <= 64 or not all(c.isascii() and c.isprintable() for c in area):
        raise RecallError('"remembers": "area" is the name of an area of the board, in plain letters')
    told = {"area": area, "exchanges": EXCHANGES, "letters": LETTERS, "heard": HEARD}
    for key, least, most in (
        ("exchanges", 1, EXCHANGES_AT_MOST),
        ("letters", 256, LETTERS_AT_MOST),
        ("heard", 64, LETTERS_AT_MOST),
    ):
        if key in given:
            if type(given[key]) is not int or not least <= given[key] <= most:
                raise RecallError(f'"remembers": {key!r} is a whole number from {least} to {most}')
            told[key] = given[key]
    # What is kept is sent to the kernel in one request: at four bytes a letter, with what
    # writing it as JSON adds at its worst (six bytes for one), it has to be one the kernel takes.
    if told["letters"] * 6 + told["exchanges"] * 64 > max_body:
        raise RecallError('"remembers": "letters" lets what is kept be longer than the kernel takes in one request')
    return told


def kept(answer: object) -> list[dict[str, str]] | None:
    """What the kernel gave of an area, as exchanges: `None` if it is not what this module keeps.

    Nothing kept yet is no exchanges. Anything that is not a list of exchanges is not
    this module's: it is not shown to the model, and is not written over without a word.
    """
    if answer is None:
        return []
    if not isinstance(answer, list) or len(answer) != 2:
        return None
    value = answer[0]
    if not isinstance(value, list) or len(value) > EXCHANGES_AT_MOST:
        return None
    for one in value:
        if not isinstance(one, dict) or set(one) != {"heard", "said"}:
            return None
        if not all(isinstance(one[key], str) for key in ("heard", "said")):
            return None
    return [{"heard": one["heard"], "said": one["said"]} for one in value]


def _lines(text: str) -> str:
    """A text with every line begun by `| `, whatever ends a line in it."""
    return "\n".join(f"| {line}" for line in text.splitlines() or [""])


def _one(exchange: dict[str, str]) -> str:
    return f"[given]\n{_lines(exchange['heard'])}\n[written in answer]\n{_lines(exchange['said'])}\n"


def shown(exchanges: list[dict[str, str]], latest: int) -> str:
    """What was said before, as the model is given it: the `latest` so many exchanges of it.

    The earliest of them first. An exchange is given whole or not at all, and it is the
    earliest that are left out; the first line says how many are given, of how many
    that are kept. Nothing if none is to be given.
    """
    given = exchanges[len(exchanges) - latest :] if latest > 0 else []
    if not given:
        return ""
    head = f"[said before in this run, the earliest first: {len(given)} of {len(exchanges)}]\n"
    return head + "".join(_one(one) for one in given) + "[what was said before ends]"


def _letters(exchanges: list[dict[str, str]]) -> int:
    return sum(len(one["heard"]) + len(one["said"]) for one in exchanges)


def with_new(exchanges: list[dict[str, str]], heard: str, said: str, told: dict[str, Any]) -> list[dict[str, str]]:
    """The exchanges with one more: the last of them that are to be kept, within the letters told.

    What the actor was given is cut to as much as is kept of it. The earliest go first;
    the newest stays, cut short itself if it alone is more than is kept: what was given
    before what was written.
    """
    new = {"heard": heard[: told["heard"]], "said": said}
    now = [*exchanges, new][-told["exchanges"] :]
    while len(now) > 1 and _letters(now) > told["letters"]:
        now = now[1:]
    over = _letters(now) - told["letters"]
    if over > 0:
        cut = min(over, len(new["heard"]))
        new["heard"] = new["heard"][: len(new["heard"]) - cut]
        new["said"] = new["said"][: len(new["said"]) - (over - cut)]
    return now


def patch(exchanges: list[dict[str, str]]) -> dict[str, Any]:
    """The change to the area that keeps these exchanges, and no others."""
    return {KEY: exchanges}


def said_of(body: dict[str, Any]) -> str:
    """What was written, as it is kept: the reply's body as it was sent."""
    return json.dumps(body, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
