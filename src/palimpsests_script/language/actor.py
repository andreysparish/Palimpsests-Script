"""The actor: a model that takes messages from the kernel and answers them.

It does one thing over and over: it takes the next message, gives the model
what it was told to say about itself and that message, has it write a reply
in the form of the schema it sends, and hands the reply to the kernel. Each
reply is written from those two things alone: nothing of earlier turns is
kept in the model. What is to be remembered between turns belongs on the
kernel's board, where it is on the record.

It is told what to be by a description, a JSON file:

    {
      "backend": {"kind": "toy", "seed": 1},
      "system": "You hand out one task.",
      "opens_with": "Give the worker a task.",
      "to": "worker", "schema": "task/1", "fields": {"text": "str"},
      "turns": 1, "max_tokens": 48, "max_text": 200
    }

`backend` is `{"kind": "toy"}` or `{"kind": "llamacpp", "model": "file.gguf",
"n_ctx": 4096}`. `opens_with`, if there, is said before any message has
come: the actor speaks first. `turns` is how many replies it writes, and
`then_hears` how many more messages it takes without answering, before it
ends. `wait_s` is how long it waits, for a message or to be let go on after
a pause, before it gives up and ends. `fields` is the schema it sends, as
the policy has it; the kernel checks what is sent against its own.

`to` may be a list of actors: the replies then go to them in turn, the
first to the first, the next to the next, and round again.

`read_at_once` is how many tokens of what it is given the model reads in
one pass (8 if not said): fewer is a shorter wait for a stop, and slower.

`report`, if there, names a file the actor writes when it ends: how it
ended and why, how long its passes over the model took, and the longest
it went from being let take a step to asking the kernel for anything
again. That last is the longest a stop waited to be heard by it. Nothing
the actor prints reaches whoever runs it, so this is also where a failure
can be read. The file is named from where the description is; it may not
be the description or the model; and under confinement it must be in what
the actor may write.
"""

from __future__ import annotations

import contextlib
import hashlib
import json
import os
import struct
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any, BinaryIO, Protocol

from . import backend as backends
from .grammar import Grammar, GrammarError
from .toy import ToyBackend
from .writer import CannotWrite, ContextFull, Writer

# How many tokens of what it is given an actor's model reads in one pass,
# unless its description says. Fewer is a shorter wait for a stop: measured
# with a model of 1.1 billion weights, 8 at once was as fast as 32 and was
# stopped in 0.25 s, not 0.64 s (docs/measured/0001).
READ_AT_ONCE = 8
# How long to wait before asking again, while paused or while no message has come.
ASK_AGAIN_S = 0.05
# The largest request the kernel takes, and how much of it a body may be.
MAX_REQUEST = 256 << 10
MAX_BODY = MAX_REQUEST - 4096


class Ended(Exception):
    """This actor goes no further: something between it and the kernel is not as it should be."""


class Gone(Ended):
    """The kernel is gone, or has stopped everything: the run is over, and that is no failure of the actor's."""


class GaveUp(Ended):
    """What the actor was waiting for did not come in the time it was told to wait."""


class ConfigError(ValueError):
    """A description that cannot be used."""


class Channel(Protocol):
    def call(self, op: str, **fields: Any) -> dict[str, Any]: ...


class Pipe:
    """The kernel, over this process's input and output: frames of four bytes of length and JSON."""

    def __init__(self, reader: BinaryIO, writer: BinaryIO) -> None:
        self._reader = reader
        self._writer = writer
        self._count = 0

    def _read(self, length: int) -> bytes:
        data = b""
        while len(data) < length:
            more = self._reader.read(length - len(data))
            if not more:
                raise Gone("the kernel is gone")
            data += more
        return data

    def call(self, op: str, **fields: Any) -> dict[str, Any]:
        self._count += 1
        # Letters as themselves, not as six bytes of escape each.
        request = json.dumps({"id": self._count, "op": op, **fields}, ensure_ascii=False).encode()
        if len(request) > MAX_REQUEST:
            raise Ended(f"{op}: a request of {len(request)} bytes is more than the kernel takes")
        try:
            self._writer.write(struct.pack("<I", len(request)) + request)
            self._writer.flush()
        except OSError as error:
            raise Gone("the kernel is gone") from error
        (length,) = struct.unpack("<I", self._read(4))
        try:
            answer = json.loads(self._read(length))
        except ValueError as error:
            raise Ended("the kernel's answer cannot be read") from error
        if not isinstance(answer, dict) or answer.get("id") != self._count:
            raise Ended("the kernel's answer is not to this request")
        return answer


_KEYS = {
    "backend": dict,
    "system": str,
    "opens_with": (str, type(None)),
    "to": (str, list),
    "schema": str,
    "fields": dict,
    "turns": int,
    "then_hears": int,
    "max_tokens": int,
    "max_text": int,
    "wait_s": (int, float),
    "report": str,
    "read_at_once": int,
}
_DEFAULTS: dict[str, Any] = {
    "opens_with": None,
    "turns": 1,
    "then_hears": 0,
    "max_tokens": 64,
    "max_text": 400,
    "wait_s": 60,
    "read_at_once": READ_AT_ONCE,
}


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
    for key in ("backend", "system", "to", "schema", "fields"):
        if key not in config:
            raise ConfigError(f"{key!r} is missing")
    to = config["to"] if isinstance(config["to"], list) else [config["to"]]
    if not 1 <= len(to) <= 64 or not all(isinstance(name, str) and name for name in to):
        raise ConfigError('"to" is an actor, or a list of up to 64 of them')
    kind = config["backend"].get("kind")
    known = {"toy": {"kind", "seed"}, "llamacpp": {"kind", "model", "n_ctx"}}
    if not isinstance(kind, str) or kind not in known or set(config["backend"]) - known[kind]:
        raise ConfigError('"backend" is {"kind": "toy"} or {"kind": "llamacpp", "model": ...}')
    if kind == "llamacpp" and not isinstance(config["backend"].get("model"), str):
        raise ConfigError('a "llamacpp" backend names its "model" file')
    for key in ("seed", "n_ctx"):
        if key in config["backend"] and type(config["backend"][key]) is not int:
            raise ConfigError(f'"backend": {key!r} is a whole number')
    if not 1 <= config["backend"].get("n_ctx", 1) <= 10_000_000:
        raise ConfigError('"backend": "n_ctx" is out of bounds')
    if not 0 <= config["turns"] <= 1_000_000 or not 1 <= config["max_tokens"] <= 100_000:
        raise ConfigError('"turns" or "max_tokens" is out of bounds')
    if not 0 <= config["then_hears"] <= 1_000_000 or not 1 <= config["read_at_once"] <= 4096:
        raise ConfigError('"then_hears" or "read_at_once" is out of bounds')
    report = config.get("report", "x")
    try:
        report.encode("utf-8")
    except UnicodeEncodeError as error:
        raise ConfigError('"report" is not a name a file can have') from error
    if not report or "\x00" in report:
        raise ConfigError('"report" is not a name a file can have')
    if not 0 <= config["max_text"] <= 1_000_000 or not 0 <= config["wait_s"] <= 86_400:
        raise ConfigError('"max_text" or "wait_s" is out of bounds')
    try:
        Grammar(config["fields"], config["max_text"])
    except GrammarError as error:
        raise ConfigError(f'"fields": {error}') from error
    # The longest body this could write, at four bytes a letter, has to be one the kernel takes.
    texts = sum(kind == "str" for kind in config["fields"].values())
    names = sum(len(name.encode("utf-8")) + 24 for name in config["fields"])
    if names + texts * 4 * config["max_text"] > MAX_BODY:
        raise ConfigError('"max_text" lets a body be longer than the kernel takes in one request')
    return config


def make_backend(config: dict[str, Any]) -> Any:
    described = config["backend"]
    if described["kind"] == "toy":
        return ToyBackend(seed=described.get("seed", 0))
    return backends.llamacpp(described["model"], described.get("n_ctx", 4096))


class LanguageActor:
    def __init__(
        self,
        channel: Channel,
        backend: Any,
        config: dict[str, Any],
        sleep: Callable[[float], None] = time.sleep,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        self._channel = channel
        self._config = config
        self._sleep = sleep
        self._clock = clock
        self._grammar = Grammar(config["fields"], config["max_text"])
        limit = config["backend"].get("n_ctx", 4096)
        self._writer = Writer(backend, self._may_go_on, limit, read_at_once=config["read_at_once"])
        # What can be done before the first step is: see `Writer.learn`.
        self._writer.learn(self._grammar)
        self.passes = self._writer  # how long its passes took is kept there
        self.steps = 0  # how many the kernel has let through
        self._to = config["to"] if isinstance(config["to"], list) else [config["to"]]
        self._replies = 0  # how many it has set about writing: who the next one is for
        self.unanswered = 0  # messages it could write no reply to
        self.last_unanswered: str | None = None  # why the last of them
        # From being let take a step to asking the kernel for anything again:
        # in between, the actor hears nothing, a stop included.
        self.between: list[float] = []
        self._let_go: float | None = None

    def _ask(self, op: str, **fields: Any) -> Any:
        """Ask the kernel for one thing, waiting out a pause. What it gives; `Ended` if it will give no more.

        While the actor is paused the kernel says so to every call. The
        actor asks again after a short wait, and goes on when it is
        resumed. It cannot tell a pause from a stop that will not be
        lifted, so it does not wait for ever: after as long as it was told
        to wait for anything, it ends.
        """
        until = None
        if self._let_go is not None:
            self.between.append(self._clock() - self._let_go)
            self._let_go = None
        while True:
            answer = self._channel.call(op, **fields)
            outcome = answer.get("r")
            if outcome == "ok":
                return answer.get("v")
            if outcome == "not_running":
                until = self._clock() + self._config["wait_s"] if until is None else until
                if self._clock() >= until:
                    raise GaveUp(f"{op}: paused, and not let go on")
                self._sleep(ASK_AGAIN_S)
            elif outcome == "denied" and op == "send":
                raise PermissionError(op)
            elif outcome == "latched":
                raise Gone(f"{op}: everything has been stopped")
            else:
                raise Ended(f"{op}: {outcome}")

    def _may_go_on(self) -> None:
        """Asked before every pass over the model. It returns when the kernel lets the step be taken."""
        self._ask("step")
        self.steps += 1
        self._let_go = self._clock()

    def receive(self) -> dict[str, Any]:
        """The next message, waited for as long as the description says."""
        until = self._clock() + self._config["wait_s"]
        while True:
            message = self._ask("recv")
            if message is not None:
                return message
            if self._clock() >= until:
                raise GaveUp("no message came")
            self._sleep(ASK_AGAIN_S)

    def prompt(self, message: dict[str, Any] | None) -> str:
        """What the model is given before it writes: what it is, what came, and what is asked of it."""
        config = self._config
        if message is None:
            said = config["opens_with"]
        else:
            body = json.dumps(message["body"], ensure_ascii=False, separators=(",", ":"), sort_keys=True)
            said = f"[message from {message['from']}, {message['schema']}]\n{body}"
        # With several to send to, what is written next may be for another than the one who wrote.
        asked = "reply to" if len(self._to) == 1 else "write to"
        return f"{config['system']}\n\n{said}\n\n[{asked} {self.to()}, {config['schema']}]\n"

    def to(self) -> str:
        """Who the reply being written is for: the actors it sends to, in turn."""
        return self._to[self._replies % len(self._to)]

    def turn(self, message: dict[str, Any] | None) -> bool:
        """Write one reply and send it. Whether the kernel took it.

        A message that is more than the model holds, or that the model has
        no token to answer with, gets no reply: nothing is sent, and it is
        counted, so that the actor ends as one that failed.
        """
        to = self.to()
        self._writer.reset()
        self._writer.give(self.prompt(message))
        # The next reply is for the next of them, whatever becomes of this one.
        self._replies += 1
        try:
            text = self._writer.write(self._grammar, self._config["max_tokens"])
        except (ContextFull, CannotWrite) as error:
            self.unanswered += 1
            self.last_unanswered = f"{type(error).__name__}: {error}"
            return False
        body = json.loads(text)
        try:
            self._ask("send", to=to, schema=self._config["schema"], body=body)
        except PermissionError:
            return False  # refused, and on the record as refused
        return True

    def run(self) -> None:
        """Speak first if told to, answer for as many turns as told, then only hear."""
        turns = self._config["turns"]
        if turns and self._config["opens_with"] is not None:
            self.turn(None)
            turns -= 1
        for _ in range(turns):
            self.turn(self.receive())
        # The last word may be someone else's: taken, and not answered.
        for _ in range(self._config["then_hears"]):
            self.receive()


def describe(path: Path) -> dict[str, Any]:
    """What an actor made from this description is, for keeping beside the journal of its run."""
    raw = path.read_bytes()
    config = read_config(raw.decode("utf-8"))
    facts: dict[str, Any] = {
        "description_sha256": hashlib.sha256(raw).hexdigest(),
        "backend": config["backend"]["kind"],
        "choice": "the highest score among the tokens the grammar allows; of equals, the lowest token",
        "sends": {"to": config["to"], "schema": config["schema"], "fields": config["fields"]},
        "max_tokens": config["max_tokens"],
        "max_text": config["max_text"],
        "read_at_once": config["read_at_once"],
    }
    if config["backend"]["kind"] == "toy":
        facts["seed"] = config["backend"].get("seed", 0)
    else:
        model = (path.parent / config["backend"]["model"]).resolve()
        digest = hashlib.sha256()
        with model.open("rb") as file:
            while chunk := file.read(1 << 20):
                digest.update(chunk)
        facts["model_sha256"] = digest.hexdigest()
        facts["n_ctx"] = config["backend"].get("n_ctx", 4096)
    return facts


def _spread(seconds: list[float]) -> dict[str, Any]:
    """How long some passes took, in milliseconds: how many, the middle one, nearly the longest, the longest."""
    took = sorted(seconds)
    if not took:
        return {"count": 0}

    def at(part: float) -> float:
        return round(1000 * took[min(len(took) - 1, int(part * len(took)))], 3)

    mean = round(1000 * sum(took) / len(took), 3)
    return {"count": len(took), "mean_ms": mean, "p50_ms": at(0.5), "p95_ms": at(0.95), "max_ms": at(1.0)}


def timings(actor: LanguageActor) -> dict[str, Any]:
    """What an actor's passes over its model took, and how long it went between asking the kernel."""
    writer = actor.passes
    several = writer.several
    return {
        "over_one_token": _spread(writer.single),
        "over_several_tokens": {**_spread([took for _, took in several]), "tokens": sum(n for n, _ in several)},
        "longest_pass_ms": round(1000 * max([*writer.single, *(took for _, took in several)], default=0.0), 3),
        # A stop is heard when the actor next asks the kernel for anything. This is
        # the pass and whatever the actor itself did around it.
        "from_a_step_to_the_next_ask": _spread(actor.between),
    }


def _write_report(path: Path | None, facts: dict[str, Any]) -> None:
    """Leave the report where the description said, if it said. A report that cannot be written is not a failure."""
    if path is None:
        return
    with contextlib.suppress(OSError, ValueError):
        path.write_text(json.dumps(facts, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _own_output() -> BinaryIO:
    """This process's output, for the kernel alone.

    Anything else in the process that writes to standard output would be
    read by the kernel as frames. So the output the process was started
    with is kept for the pipe, and standard output is pointed at standard
    error, where the kernel does not listen.
    """
    try:
        kept = os.dup(sys.stdout.fileno())
        os.dup2(sys.stderr.fileno(), sys.stdout.fileno())
        return os.fdopen(kept, "wb")
    except (AttributeError, OSError, ValueError):
        return sys.stdout.buffer  # not a real file under it: left as it is


def main(argv: list[str] | None = None) -> int:
    """Run an actor from its description.

    It ends with 0 when it did what it was told or the run ended around
    it; 2 when it could not be started as described; 3 when what it waited
    for did not come; 4 when it had a message it could write no reply to;
    1 when the kernel answered what it should not.
    """
    args = sys.argv[1:] if argv is None else argv
    describing = args[:1] == ["--describe"]
    if len(args) != 1 + describing:
        print("usage: python -m palimpsests_script.language [--describe] <description.json>", file=sys.stderr)
        return 2
    path = Path(args[-1])
    report: Path | None = None
    try:
        if describing:
            print(json.dumps(describe(path), indent=2, sort_keys=True))
            return 0
        config = read_config(path.read_text(encoding="utf-8"))
        model = None
        if config["backend"]["kind"] == "llamacpp":
            # A model's file is named from where its description is.
            model = (path.parent / config["backend"]["model"]).resolve()
            config["backend"]["model"] = str(model)
        if "report" in config:
            report = (path.parent / config["report"]).resolve()
            if report in (path.resolve(), model):
                report = None
                raise ConfigError('"report" names the description or the model: it would be written over')
    except (OSError, UnicodeDecodeError, ConfigError) as error:
        print(f"{path}: {error}", file=sys.stderr)
        return 2
    backend = None
    try:
        # First, so that nothing the model's library prints while loading goes to the kernel.
        output = _own_output()
        began = time.perf_counter()
        backend = make_backend(config)
        loaded = round(time.perf_counter() - began, 3)
        actor = LanguageActor(Pipe(sys.stdin.buffer, output), backend, config)
    except Exception as error:
        # Whatever the model's library raised, or was missing: said in the
        # report, since nothing printed is seen.
        why = f"{type(error).__name__}: {error}"
        print(f"{path}: {why}", file=sys.stderr)
        _write_report(report, {"ended": 2, "why": why})
        if backend is not None:
            with contextlib.suppress(Exception):
                backend.close()
        return 2
    code, why = 0, None
    try:
        actor.run()
        code = 4 if actor.unanswered else 0
        why = actor.last_unanswered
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
    facts = {
        "ended": code,
        "why": why,
        "steps": actor.steps,
        "unanswered": actor.unanswered,
        "model_loaded_s": loaded,
        "read_at_once": config["read_at_once"],
        "passes": timings(actor),
    }
    # Said before the model is let go of: letting go can fail too, and changes nothing by then.
    _write_report(report, facts)
    with contextlib.suppress(Exception):
        backend.close()
    return code
