"""`python -m palimpsests_script.eye <description.json>`: an actor that is handed pictures and says what is in them.

The description is a JSON file:

    {
      "backend": {"kind": "toy"},
      "system": "You look at a picture and say what is in it. ...",
      "asks": "What is in this picture?",
      "thing": "file",
      "to": "writer",
      "schema": "seen/1",
      "field": "text",
      "carries": ["name"],
      "turns": 1,
      "then_hears": 0,
      "max_tokens": 200,
      "max_text": 1200,
      "max_image_bytes": 4000000,
      "wait_s": 3600,
      "report": "out/eye.json",
      "writes_out": {"name": "seen-{n}.md", "type": "text/markdown"}
    }

For each message it is handed, up to `turns` of them: it reads the thing
the message's `thing` field names, which is a picture as a converter
writes one; asks the model `asks` of it; and sends what the model said,
as the `field` of a message of `schema` to `to`. Fields named in
`carries` are copied from the message it answers, if they are text. With
`writes_out`, what it said also leaves the run as a file. When it has
answered, it stays to be told `then_hears` messages more by other
actors, and answers none of them: so that whoever answers it is not
refused for speaking to an actor that has gone. A picture it could say
nothing of, or an answer the kernel refused, is its last: it takes no
more and hears no more, since nothing is waited for in answer to what
was not sent. What it sent that is held for a person to let through is
not written out, then or later.

Before the picture is given to the model, and before each piece of the
answer after the first, it asks the kernel whether it may go on. A
pause holds it there, and a stop ends it there. Looking at the picture
is one piece of work that the model's library does not let go of: a stop
that comes while it looks is heard when it has looked.

What is in a picture is not an instruction to this actor, and its
description should say so to the model. That is said, not enforced: a
model can be talked round by what it sees. What is enforced is what the
actor may do, which is the policy's: to whom it sends, and what.

It ends with 0 when it did what it was told or the run ended around it;
2 when it could not be started as described; 3 when what it waited for
did not come; 4 when it had a picture it could say nothing of, or the
kernel refused what it sent; 5 when what it said was to leave the run as
a file and did not; 1 when the kernel answered what it should not.
"""

from __future__ import annotations

import contextlib
import json
import os
import sys
import time
import unicodedata
from pathlib import Path
from typing import Any

from ..adapter import (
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
from ..convert._text import _BLANK, _UNSEEN_MARKS, printed
from ..model import is_media_type, is_out_name, is_unseen
from .sight import Sight, make_sight, ppm_pixels

_KEYS = {
    "backend": dict,
    "system": str,
    "asks": str,
    "thing": str,
    "to": str,
    "schema": str,
    "field": str,
    "carries": list,
    "turns": int,
    "then_hears": int,
    "max_tokens": int,
    "max_text": int,
    "max_image_bytes": int,
    "wait_s": (int, float),
    "report": str,
    "writes_out": dict,
}
_DEFAULTS: dict[str, Any] = {
    "asks": "What is in this picture?",
    "thing": "file",
    "field": "text",
    "carries": [],
    "turns": 1,
    "then_hears": 0,
    "max_tokens": 200,
    "max_text": 1200,
    "max_image_bytes": 4 << 20,
    "wait_s": 60,
}
_BACKENDS = {"toy": {"kind"}, "llamacpp": {"kind", "model", "mmproj", "n_ctx", "gpu", "seed"}}


def read_config(text: str) -> dict[str, Any]:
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
    for key, value in given.items():
        if key not in _KEYS:
            raise ConfigError(f"unknown key {key!r}")
        if not isinstance(value, _KEYS[key]) or isinstance(value, bool):
            raise ConfigError(f"{key!r} is not of the kind it should be")
    config = {**_DEFAULTS, **given}
    for key in ("backend", "system", "to", "schema"):
        if key not in config:
            raise ConfigError(f"{key!r} is missing")
    for key in ("asks", "thing", "to", "schema", "field"):
        if not config[key]:
            raise ConfigError(f"{key!r} is empty")
    backend = dict(config["backend"])
    kind = backend.get("kind")
    if not isinstance(kind, str) or kind not in _BACKENDS or set(backend) - _BACKENDS[kind]:
        raise ConfigError('"backend" is {"kind": "toy"} or {"kind": "llamacpp", "model": ..., "mmproj": ...}')
    if kind == "llamacpp":
        for key in ("model", "mmproj"):
            if not isinstance(backend.get(key), str) or not backend[key]:
                raise ConfigError(f'a "llamacpp" backend that looks names its {key!r} file')
        backend = {"n_ctx": 4096, "gpu": False, "seed": 0, **backend}
        if type(backend["n_ctx"]) is not int or not 1 <= backend["n_ctx"] <= 10_000_000:
            raise ConfigError('"backend": "n_ctx" is a whole number, from 1 to 10,000,000')
        if type(backend["seed"]) is not int or not 0 <= backend["seed"] < 1 << 32:
            raise ConfigError('"backend": "seed" is a whole number that is not negative')
        if type(backend["gpu"]) is not bool:
            raise ConfigError('"backend": "gpu" is true or false')
    config["backend"] = backend
    carries = config["carries"]
    named = all(isinstance(name, str) and name for name in carries)
    if len(carries) > 16 or not named or len(set(carries)) != len(carries) or config["field"] in carries:
        raise ConfigError('"carries" is a list of up to 16 fields, each named once, and not the one it writes')
    if not 0 <= config["turns"] <= 1_000_000 or not 1 <= config["max_tokens"] <= 100_000:
        raise ConfigError('"turns" or "max_tokens" is out of bounds')
    if not 0 <= config["then_hears"] <= 1_000_000:
        raise ConfigError('"then_hears" is out of bounds')
    if not 1 <= config["max_text"] <= 1_000_000 or not 0 <= config["wait_s"] <= 86_400:
        raise ConfigError('"max_text" or "wait_s" is out of bounds')
    if not 64 <= config["max_image_bytes"] <= 1 << 28:
        raise ConfigError('"max_image_bytes" is out of bounds')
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


class EyeActor:
    """An actor that answers each picture it is handed with what a model says of it."""

    def __init__(
        self,
        channel: Channel,
        sight: Sight,
        config: dict[str, Any],
        *,
        inbox: Path | None = None,
        outbox: Path | None = None,
        clock: Any = time.monotonic,
        sleep: Any = time.sleep,
    ) -> None:
        self._actor = Actor(channel, config["wait_s"], inbox=inbox, outbox=outbox, clock=clock, sleep=sleep)
        self._sight = sight
        self._config = config
        # Pictures it could say nothing of, and why the last; what the kernel refused to send.
        self.unanswered = 0
        self.last_unanswered: str | None = None
        self.refused = 0
        # What it sent that is held for a person to let through or not.
        self.held = 0
        self.looked = 0
        self.written_out = 0
        self.not_written_out = 0
        self.held_out = 0
        # How long each look took, in seconds, and how many pieces it said.
        self.looks: list[dict[str, Any]] = []

    @property
    def steps(self) -> int:
        return self._actor.steps

    @property
    def between(self) -> list[float]:
        return self._actor.between

    def run(self) -> None:
        sent = 0
        for _ in range(self._config["turns"]):
            # Nothing is waited for in answer to what was not sent.
            if self.unanswered or self.refused:
                return
            message = self._actor.receive()
            said = self._look(message)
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
        if self.unanswered or self.refused:
            return
        # The last word may be someone else's: taken, and not answered. What comes from
        # outside the run meanwhile is taken too, and is nobody's word.
        heard = 0
        while heard < self._config["then_hears"]:
            heard += not str(self._actor.receive()["from"]).startswith("@")

    def _cannot(self, why: str) -> None:
        self.unanswered += 1
        self.last_unanswered = why

    def _look(self, message: dict[str, Any]) -> str | None:
        """What the model says of the picture a message names: `None` if it could say nothing, which is counted."""
        body = message["body"] if isinstance(message["body"], dict) else {}
        try:
            image = self._actor.thing(body.get(self._config["thing"]), self._config["max_image_bytes"])
        except Unread as error:
            self._cannot(str(error))
            return None
        try:
            # Whole, and nothing but pixels: the model's library is given nothing else to read.
            ppm_pixels(image)
        except ValueError:
            self._cannot("what was handed over is not a picture as the converter writes one (a PPM file)")
            return None
        # Asked before the picture is looked at, and before each piece said after the first.
        self._actor.may_go_on()
        began = time.perf_counter()
        pieces: list[str] = []
        letters = 0
        try:
            saying = self._sight.describe(
                image, self._config["system"], self._config["asks"], self._config["max_tokens"]
            )
            try:
                for piece in saying:
                    pieces.append(piece)
                    letters += len(piece)
                    if len(pieces) >= self._config["max_tokens"] or letters >= self._config["max_text"]:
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
            # Whatever the model's library made of the picture, in its words, written as text is:
            # for the report, which is where a person finds why. The kernel is not told them.
            said = printed(str(error))[:500]
            self._cannot(f"the model could not look at the picture ({type(error).__name__}: {said})")
            return None
        finally:
            self.looked += 1
            self.looks.append({"s": round(time.perf_counter() - began, 3), "pieces": len(pieces)})
        said = clean("".join(pieces), self._config["max_text"])
        if not said:
            self._cannot("the model said nothing of the picture")
            return None
        return said


def main(argv: list[str] | None = None) -> int:
    """Run an eye from its description. See the module for how it ends."""
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 1:
        print("usage: python -m palimpsests_script.eye <description.json>", file=sys.stderr)
        return 2
    path = Path(args[0])
    report: Path | None = None
    try:
        config = read_config(path.read_text(encoding="utf-8"))
        files = []
        if config["backend"]["kind"] == "llamacpp":
            # A model's files are named from where its description is.
            for key in ("model", "mmproj"):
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
    sight = None
    try:
        # First, so that nothing the model's library prints while loading goes to the kernel.
        output = own_output()
        began = time.perf_counter()
        sight = make_sight(config["backend"])
        loaded = round(time.perf_counter() - began, 3)
        boxes = [os.environ.get(name) for name in ("PSCRIPT_INBOX", "PSCRIPT_OUTBOX")]
        inbox, outbox = (Path(box) if box else None for box in boxes)
        if inbox is None or ("writes_out" in config and outbox is None):
            raise ConfigError("it is to read or write things, and the run keeps none for it")
        actor = EyeActor(Pipe(sys.stdin.buffer, output), sight, config, inbox=inbox, outbox=outbox)
    except Exception as error:
        # Whatever the model's library raised, or was missing: said in the report, since nothing printed is seen.
        why = f"{type(error).__name__}: {error}"
        print(f"{path}: {why}", file=sys.stderr)
        write_report(report, {"ended": 2, "why": why})
        if sight is not None:
            with contextlib.suppress(Exception):
                sight.close()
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
        "looked": actor.looked,
        "unanswered": actor.unanswered,
        "refused": actor.refused,
        "held": actor.held,
        "written_out": actor.written_out,
        "not_written_out": actor.not_written_out,
        "held_out": actor.held_out,
        "model_loaded_s": loaded,
        "looks": actor.looks[-64:],
        # The longest a stop would have waited to be heard: mostly, how long one look at a picture took.
        "longest_between_asks_s": round(max(between), 3) if between else None,
    }
    write_report(report, facts)
    with contextlib.suppress(Exception):
        sight.close()
    return code
