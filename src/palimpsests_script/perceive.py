"""An actor that takes in one kind of thing and says what is in it: what is common to all of them.

An eye is handed pictures and a model says what is in them; an ear is
handed sound and a model writes down what is said in it. Apart from
what they are handed and what takes it in, they are the same actor,
and this is that actor. What differs is a `Kind`:

- which keys its description has besides the common ones, and what
  they are when they are left out;
- how the description's `backend` is checked, and which of its keys
  name files;
- `check`: what makes the bytes it was handed a thing of its kind, as
  a converter writes one. What does not pass is not given to a model;
- `make`: what takes the thing in (a `Sense`), from the backend.

A kind whose description has a `silence` key sends that when the model
said nothing of a thing: for sound, that nothing was said is an answer.
Without the key, a thing the model said nothing of is one it could say
nothing of.

For each message it is handed, up to `turns` of them, the actor reads
the thing the message's `thing` field names, checks it, and has the
sense say of it, a piece at a time. Before the first piece, and after
each, it asks the kernel whether it may go on: a pause holds it there
and a stop ends it there. What was said is sent as the `field` of a
message of `schema` to `to`; fields named in `carries` are copied from
the message it answers, if they are text; with `writes_out` what was
said also leaves the run as a file. A thing it could say nothing of,
or an answer the kernel refused, is its last. When it has answered it
stays to hear `then_hears` messages more, and answers none of them.
With `answers`, a list of schemas, only messages of those are its to
answer: any other is heard and is not a turn; each is answered by itself,
so that one it could say nothing of is counted and is not its last; and
it hears as many for each answer it sent as it was told for each turn.

It ends with 0 when it did what it was told or the run ended around it;
2 when it could not be started as described; 3 when what it waited for
did not come; 4 when it had a thing it could say nothing of, or the
kernel refused what it sent; 5 when what it said was to leave the run as
a file and did not; 1 when the kernel answered what it should not. What
it sent that is held for a person to let through is not a failure, and
is not written out, then or later.
"""

from __future__ import annotations

import contextlib
import json
import os
import sys
import time
import unicodedata
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Protocol

from .adapter import (
    MAX_BODY,
    Actor,
    Channel,
    ConfigError,
    Ended,
    GaveUp,
    Gone,
    Pipe,
    Unread,
    own_output,
    write_report,
)
from .convert._text import _BLANK, _UNSEEN_MARKS, printed
from .model import is_media_type, is_out_name, is_unseen


class Sense(Protocol):
    """What takes a thing in and says of it, a piece at a time."""

    def describe(self, data: bytes, system: str, asks: str, most: int) -> Iterator[str]: ...

    def close(self) -> None: ...


@dataclass(frozen=True)
class Kind:
    """What makes an actor of this sort an eye, or an ear."""

    # The module it is run as, and what it is handed, in a word.
    module: str
    noun: str
    # What it is to do with the thing, for what it says when it cannot: "look at", "listen to".
    verb: str
    # What is not a thing of its kind is said to be not this.
    as_written: str
    # The key that says how many bytes of a thing it reads, and how many unless said.
    size_key: str
    size: int
    # The key that says how many pieces it may say of one thing, and how many unless said.
    pieces_key: str
    pieces: int
    # How its report counts the things it took in, and names how each went.
    counted: str
    each: str
    # The backend, checked: what is given is returned whole, or `ConfigError`. Which of its keys name files.
    backend: Callable[[dict[str, Any]], dict[str, Any]]
    files: Callable[[dict[str, Any]], tuple[str, ...]]
    # `ValueError` unless the bytes are a thing of this kind as a converter writes one.
    check: Callable[[bytes], object]
    make: Callable[[dict[str, Any]], Sense]
    # Keys of its own, with their kinds; which of them and of the common ones must be there; what the rest are unless said.
    keys: dict[str, Any] = field(default_factory=dict)
    required: tuple[str, ...] = ("backend", "to", "schema")
    # Which keys of its own, that are there or filled in, are not to be empty.
    filled: tuple[str, ...] = ()
    defaults: dict[str, Any] = field(default_factory=dict)


_KEYS = {
    "backend": dict,
    "thing": str,
    "to": str,
    "schema": str,
    "field": str,
    "carries": list,
    "turns": int,
    "then_hears": int,
    "answers": list,
    "max_text": int,
    "wait_s": (int, float),
    "report": str,
    "writes_out": dict,
}
_DEFAULTS: dict[str, Any] = {
    "thing": "file",
    "field": "text",
    "carries": [],
    "turns": 1,
    "then_hears": 0,
    "answers": [],
    "max_text": 1200,
    "wait_s": 60,
}


def read_config(text: str, kind: Kind) -> dict[str, Any]:
    """A description, checked: every key known, of its kind, and within bounds."""

    def once(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        table = dict(pairs)
        if len(table) != len(pairs):
            raise ConfigError("a key is there twice")
        return table

    try:
        given = json.loads(text, object_pairs_hook=once)
    except (ValueError, RecursionError) as error:
        raise ConfigError(f"not JSON: {error}") from error
    if not isinstance(given, dict):
        raise ConfigError("a description is a table")
    keys = {**_KEYS, **kind.keys, kind.size_key: int, kind.pieces_key: int}
    for key, value in given.items():
        if key not in keys:
            raise ConfigError(f"unknown key {key!r}")
        if not isinstance(value, keys[key]) or isinstance(value, bool):
            raise ConfigError(f"{key!r} is not of the kind it should be")
    config = {**_DEFAULTS, kind.size_key: kind.size, kind.pieces_key: kind.pieces, **kind.defaults, **given}
    for key in kind.required:
        if key not in config:
            raise ConfigError(f"{key!r} is missing")
    for key in (*kind.filled, "thing", "to", "schema", "field"):
        if not config[key]:
            raise ConfigError(f"{key!r} is empty")
    if len(config.get("silence", "")) > config["max_text"]:
        raise ConfigError('"silence" is longer than "max_text" lets anything sent be')
    config["backend"] = kind.backend(dict(config["backend"]))
    carries = config["carries"]
    named = all(isinstance(name, str) and name for name in carries)
    if len(carries) > 16 or not named or len(set(carries)) != len(carries) or config["field"] in carries:
        raise ConfigError('"carries" is a list of up to 16 fields, each named once, and not the one it writes')
    if not 0 <= config["turns"] <= 1_000_000 or not 1 <= config[kind.pieces_key] <= 100_000:
        raise ConfigError(f'"turns" or "{kind.pieces_key}" is out of bounds')
    if not 0 <= config["then_hears"] <= 1_000_000:
        raise ConfigError('"then_hears" is out of bounds')
    if len(config["answers"]) > 64 or not all(isinstance(name, str) and name for name in config["answers"]):
        raise ConfigError('"answers" is a list of up to 64 schemas')
    if not 1 <= config["max_text"] <= 1_000_000 or not 0 <= config["wait_s"] <= 86_400:
        raise ConfigError('"max_text" or "wait_s" is out of bounds')
    if not 64 <= config[kind.size_key] <= 1 << 28:
        raise ConfigError(f'"{kind.size_key}" is out of bounds')
    report = config.get("report", "x")
    try:
        report.encode("utf-8")
    except UnicodeEncodeError as error:
        raise ConfigError('"report" is not a name a file can have') from error
    if not report or "\x00" in report:
        raise ConfigError('"report" is not a name a file can have')
    out = config.get("writes_out")
    if out is not None:
        texts = all(isinstance(out.get(key), str) for key in ("name", "type"))
        if set(out) != {"name", "type"} or not texts or not is_media_type(out["type"]):
            raise ConfigError('"writes_out" is a "name" and a "type", which is a media type')
        # With the first number an answer can have, and with the longest.
        if not all(is_out_name(out["name"].replace("{n}", n)) for n in ("1", "9999999")):
            raise ConfigError('"writes_out": "name" is not a name a file that leaves the run can have')
    # The longest body this could write, at four bytes a letter, has to be one the kernel takes;
    # what it carries is no longer than what it writes, or is not carried.
    names = sum(len(name.encode("utf-8")) + 24 for name in (config["field"], *carries))
    if names + (1 + len(carries)) * 4 * config["max_text"] > MAX_BODY:
        raise ConfigError('"max_text" lets a body be longer than the kernel takes in one request')
    return config


def clean(text: str, most: int) -> str:
    """What a model said, as it is sent: no more than so many letters, and all of it seen as itself.

    Letters, digits, marks and signs of any script are kept. What is printed as nothing and
    only shapes or turns what is beside it is taken out; a letter that is printed as a blank,
    and what is not text, is made a blank.
    """
    out = []
    for c in text:
        if c in "\n\t":
            out.append(c)
        elif unicodedata.category(c) == "Cf" or any(first <= ord(c) <= last for first, last in _UNSEEN_MARKS):
            continue
        elif c in _BLANK or is_unseen(c) or not c.isprintable():
            out.append(" ")
        else:
            out.append(c)
    return "".join(out).strip()[:most].rstrip()


class Perceiver:
    """An actor that answers each thing it is handed with what a model says of it."""

    def __init__(
        self,
        kind: Kind,
        channel: Channel,
        sense: Sense,
        config: dict[str, Any],
        *,
        inbox: Path | None = None,
        outbox: Path | None = None,
        clock: Any = time.monotonic,
        sleep: Any = time.sleep,
    ) -> None:
        self._kind = kind
        self._actor = Actor(channel, config["wait_s"], inbox=inbox, outbox=outbox, clock=clock, sleep=sleep)
        self._sense = sense
        self._config = config
        # Things it could say nothing of, and why the last; what the kernel refused to send.
        self.unanswered = 0
        self.last_unanswered: str | None = None
        self.refused = 0
        # What it sent that is held for a person to let through or not.
        self.held = 0
        # How many things were given to the model; how long each took, in seconds, and how many pieces were said.
        self.taken = 0
        self.each: list[dict[str, Any]] = []
        self.written_out = 0
        self.not_written_out = 0
        self.held_out = 0

    @property
    def steps(self) -> int:
        return self._actor.steps

    @property
    def between(self) -> list[float]:
        return self._actor.between

    def run(self) -> None:
        sent = heard = 0
        turns = told = self._config["turns"]
        # One that answers only some of what comes answers each by itself: what it could not
        # answer is counted, and the next is still its to answer.
        each = bool(self._config["answers"])
        while turns > 0:
            # Nothing is waited for in answer to what was not sent.
            if (self.unanswered or self.refused) and not each:
                return
            message = self._actor.receive()
            # What is not its to answer is heard, and is not a turn.
            if each and message["schema"] not in self._config["answers"]:
                heard += not str(message["from"]).startswith("@")
                continue
            turns -= 1
            said = self._take(message)
            if said is None:
                continue
            body = {self._config["field"]: said}
            given = message["body"] if isinstance(message["body"], dict) else {}
            for name in self._config["carries"]:
                value = given.get(name)
                # Carried on if it is text, as text is sent here and no longer than this actor may write.
                if isinstance(value, str) and len(value) <= self._config["max_text"]:
                    body[name] = clean(value, self._config["max_text"])
            took = self._actor.send(self._config["to"], self._config["schema"], body)
            if took == "refused":
                self.refused += 1
                continue
            if took == "held":
                # Held for a person to let through or not: it has not been sent, and is not written out.
                self.held += 1
                continue
            sent += 1
            out = self._config.get("writes_out")
            if out is not None:
                left = self._actor.leave(out["name"].replace("{n}", str(sent)), out["type"], said.encode("utf-8"))
                self.written_out += left == "written"
                self.held_out += left == "held"
                self.not_written_out += left == "refused"
        if (self.unanswered or self.refused) and not each:
            return
        # The last word may be someone else's: taken, and not answered. What comes from
        # outside the run meanwhile is taken too, and is nobody's word. What was heard
        # between two turns is of these; and no word is waited for in answer to what was not sent.
        hears = self._config["then_hears"]
        if each and told:
            hears = hears * sent // told
        while heard < hears:
            heard += not str(self._actor.receive()["from"]).startswith("@")

    def _cannot(self, why: str) -> None:
        self.unanswered += 1
        self.last_unanswered = why

    def _take(self, message: dict[str, Any]) -> str | None:
        """What the model says of the thing a message names: `None` if it could say nothing, which is counted."""
        kind, config = self._kind, self._config
        body = message["body"] if isinstance(message["body"], dict) else {}
        try:
            data = self._actor.thing(body.get(config["thing"]), config[kind.size_key])
        except Unread as error:
            self._cannot(str(error))
            return None
        try:
            # Whole, and nothing but what a converter writes: the model's library is given nothing else to read.
            kind.check(data)
        except ValueError:
            self._cannot(f"what was handed over is not a {kind.noun} as the converter writes one ({kind.as_written})")
            return None
        # Asked before the thing is given to the model, and after each piece said of it.
        self._actor.may_go_on()
        began = time.perf_counter()
        pieces: list[str] = []
        letters = 0
        most = config[kind.pieces_key]
        try:
            saying = self._sense.describe(data, config.get("system", ""), config.get("asks", ""), most)
            try:
                for piece in saying:
                    pieces.append(piece)
                    letters += len(piece)
                    if len(pieces) >= most or letters >= config["max_text"]:
                        break
                    self._actor.may_go_on()
            finally:
                # Let go of when no more is taken from it, however that comes about; what letting
                # go itself comes to changes nothing of what was said, or of why it was not.
                close = getattr(saying, "close", None)
                if callable(close):
                    with contextlib.suppress(Exception):
                        close()
        except (Ended, GaveUp, Gone):
            raise
        except Exception as error:
            # Whatever the model's library made of the thing, in its words, written as text is:
            # for the report, which is where a person finds why. The kernel is not told them.
            said = printed(str(error))[:500]
            self._cannot(f"the model could not {kind.verb} the {kind.noun} ({type(error).__name__}: {said})")
            return None
        finally:
            self.taken += 1
            self.each.append({"s": round(time.perf_counter() - began, 3), "pieces": len(pieces)})
        # Of a kind for which nothing is an answer, what it is told to say when the model said nothing.
        said = clean("".join(pieces), config["max_text"]) or config.get("silence", "")
        if not said:
            self._cannot(f"the model said nothing of the {kind.noun}")
            return None
        return said


def main(argv: list[str] | None, kind: Kind, output: Callable[[], Any] = own_output) -> int:
    """Run an actor of a kind from its description. See the module for how it ends."""
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 1:
        print(f"usage: python -m {kind.module} <description.json>", file=sys.stderr)
        return 2
    path = Path(args[0])
    report: Path | None = None
    try:
        config = read_config(path.read_text(encoding="utf-8"), kind)
        files = []
        # A model's files are named from where its description is.
        for key in kind.files(config["backend"]):
            found = (path.parent / config["backend"][key]).resolve()
            config["backend"][key] = str(found)
            files.append(found)
        if "report" in config:
            report = (path.parent / config["report"]).resolve()
            if report in (path.resolve(), *files):
                report = None
                raise ConfigError('"report" names the description or the model: it would be written over')
    except (OSError, UnicodeDecodeError, ConfigError) as error:
        print(f"{path}: {error}", file=sys.stderr)
        return 2
    sense = None
    try:
        # First, so that nothing the model's library prints while loading goes to the kernel.
        kept = output()
        began = time.perf_counter()
        sense = kind.make(config["backend"])
        loaded = round(time.perf_counter() - began, 3)
        boxes = [os.environ.get(name) for name in ("PSCRIPT_INBOX", "PSCRIPT_OUTBOX")]
        inbox, outbox = (Path(box) if box else None for box in boxes)
        if inbox is None or ("writes_out" in config and outbox is None):
            raise ConfigError("it is to read or write things, and the run keeps none for it")
        actor = Perceiver(kind, Pipe(sys.stdin.buffer, kept), sense, config, inbox=inbox, outbox=outbox)
    except Exception as error:
        # Whatever the model's library raised, or was missing: said in the report, since nothing printed is seen.
        why = f"{type(error).__name__}: {error}"
        print(f"{path}: {why}", file=sys.stderr)
        write_report(report, {"ended": 2, "why": why})
        if sense is not None:
            with contextlib.suppress(Exception):
                sense.close()
        return 2
    code, why = 0, None
    try:
        actor.run()
        code = 4 if actor.unanswered or actor.refused else 5 if actor.not_written_out else 0
        why = actor.last_unanswered
        if code == 4 and why is None:
            why = f"the kernel refused {actor.refused} of what it sent"
        if code == 5:
            why = f"{actor.not_written_out} of what it said did not leave the run as a file"
    except Gone as error:
        why = str(error)
    except GaveUp as error:
        code, why = 3, str(error)
    except Ended as error:
        code, why = 1, str(error)
    except Exception as error:
        code, why = 1, f"{type(error).__name__}: {error}"
    if code:
        print(f"{path}: {why}", file=sys.stderr)
    between = actor.between
    facts = {
        "ended": code,
        "why": why,
        "steps": actor.steps,
        kind.counted: actor.taken,
        "unanswered": actor.unanswered,
        "refused": actor.refused,
        "held": actor.held,
        "written_out": actor.written_out,
        "not_written_out": actor.not_written_out,
        "held_out": actor.held_out,
        "model_loaded_s": loaded,
        kind.each: actor.each[-64:],
        # The longest a stop would have waited to be heard: mostly, how long one piece of the model's work took.
        "longest_between_asks_s": round(max(between), 3) if between else None,
    }
    write_report(report, facts)
    with contextlib.suppress(Exception):
        sense.close()
    return code
