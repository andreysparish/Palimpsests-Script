"""The actor: a model that takes messages from the kernel and answers them.

It does one thing over and over: it takes the next message, gives the model
what it was told to say about itself and that message, has it write a reply
in the form of the schema it sends, and hands the reply to the kernel. Each
reply is written from those two things alone: nothing of earlier turns is
kept in the model. What is to be remembered between turns belongs on the
kernel's board, where it is on the record: an actor told to remember
(`remembers`, below) has it kept there and is given it again from there.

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
ends. `answers`, if there, is the schemas it answers: a message of any other
is heard and is not a turn, so that one who is answered back does not answer
that in its turn. Such an actor answers each message by itself: one it could not
answer is counted and the next is still answered, and of `then_hears` it hears
as many for each answer it sent as it was told for each turn. `wait_s` is
how long it waits, for a message or to be let go on after a pause, before
it gives up and ends. `fields` is the schema it sends, as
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

In a run that keeps things the kernel tells each actor's process where
its own are (`PSCRIPT_INBOX`, `PSCRIPT_OUTBOX`). `things` lists the fields
of the messages it takes that name a thing: `{"things": ["file"]}`. Such
a message is given to the model with the thing's text after it, between
two lines that name the thing by its digest, as far as `read_at_most`
letters in all (6000 if not said). What the thing is beyond that is not
read, and the model is told so. If that is still more than the model
holds, half as much is read, and half of that, down to 64 letters. What is not
text is read as text all the same, with a mark where it is not. A thing
that cannot be read leaves the message unanswered: the model is not
asked about what it was not shown.

The lines around a thing's text name its digest, which the text cannot
hold; that is all that sets the text apart. What a thing says is still
read by the model as text is, and the actor that reads it is marked by
the kernel as having read what came from outside.

`writes_out`, if there, has what the model wrote also leave the run as a
file: `{"field": "text", "name": "report-{n}.md", "type": "text/markdown"}`
takes that field of each reply the kernel took and delivered, has the
kernel keep it as a thing of that type, and asks for it to be written out
under that name, with `{n}` the number of the reply among those sent: 1,
2, and on. A reply that is held for a person to let through is not
written out, and neither is one whose field is empty. A file whose rule
holds it for an operator is asked for and counted (`held_out`), and
is written when an operator lets it go. The policy says
whether a thing may be kept and written out; a refusal is on the record
and counted in the report, and the actor then ends with 5.

`searches`, if there, has the actor ask the run's knowledge before it
answers a message: `{"collection": "laws", "field": "text"}` takes that
field of the message as the question, asks the kernel to search that
collection with it (as much of it as a question may be long), and gives
the model the passages found after the message, each between two lines
that name the text it is from by its digest and where in it the passage
begins, and every line of it beginning with `| `: a passage cannot say
that it has ended or that something else begins. They are given as far
as `read_at_most` letters allow, together with the things the message
names and after them; the model is told how many were found and not
given, and told when nothing was found. A message that has no such
field, or has something other than text in it, is left unanswered, as
is one whose search is refused or cannot be made. The policy says whether this actor
may search that collection, and the kernel records what was asked and
what was shown; from the first question on, the actor carries what the
rule says. The model is not asked about what it could not look up.

`remembers`, if there, has the actor given again what was said before in
the run: `{"area": "said-before"}` names an area of the kernel's board,
which the policy must let this actor write and read. Before each reply the
actor asks the kernel for what is kept there, and gives the model the
latest of it before the message, between two lines that say what it is
and every line of it beginning with `| `. After each reply the kernel took
and delivered it has the kernel keep that exchange too: what it was given
(as far as `heard` letters, 1200 if not said) and what it wrote. As many
as `exchanges` are kept (6 if not said), within `letters` in all (6000 if
not said), the earliest going first. If what the model is given is more
than it holds, it is given one exchange fewer of what was said before,
the earliest, and so on to none, before less of the things is read; with
less of the things read it is given again as many as there is then room
for. How
many it was given is in the report (`recalled`: replies for which it was
given some; `given_before`: exchanges in all; `given_less`: replies for
which it was given fewer than were kept). A reply held for a person is
not kept: it has not been said. If the policy does not let the actor read
the area, or write it, that is on the record as refused and counted in
the report (`not_recalled`, `not_kept`), and the message is answered by
itself. Nothing of a reply is held by the actor when the reply is done.
See `recall.py`.

After a message it could write no reply to, or a reply the kernel
refused to send, an actor takes no more: it ends, with 4, and does not
wait for an answer to what it did not send.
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

from ..model import is_digest, is_media_type, is_out_name
from ..policy import is_collection
from . import backend as backends
from . import recall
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
# The most letters of a question to the run's knowledge: the kernel takes no longer one.
QUESTION_AT_MOST = 1024
# The fewest letters of the things a message names that are still worth reading to a model.
LEAST_READ = 64


class Ended(Exception):
    """This actor goes no further: something between it and the kernel is not as it should be."""


class Gone(Ended):
    """The kernel is gone, or has stopped everything: the run is over, and that is no failure of the actor's."""


class GaveUp(Ended):
    """What the actor was waiting for did not come in the time it was told to wait."""


class Unread(Exception):
    """A thing a message names could not be read: the message is not answered."""


class ConfigError(ValueError):
    """A description that cannot be used."""


def _is_found(one: object) -> bool:
    """Whether a value is a passage as the kernel gives one."""
    if not isinstance(one, dict):
        return False
    doc, at, text = one.get("doc"), one.get("at"), one.get("text")
    return isinstance(doc, str) and is_digest(doc) and type(at) is int and at >= 0 and isinstance(text, str)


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
    "answers": list,
    "max_tokens": int,
    "max_text": int,
    "wait_s": (int, float),
    "report": str,
    "read_at_once": int,
    "things": list,
    "read_at_most": int,
    "writes_out": dict,
    "searches": dict,
    "remembers": dict,
}
_DEFAULTS: dict[str, Any] = {
    "opens_with": None,
    "turns": 1,
    "then_hears": 0,
    "answers": [],
    "max_tokens": 64,
    "max_text": 400,
    "wait_s": 60,
    "read_at_once": READ_AT_ONCE,
    "read_at_most": 6000,
    "things": [],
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
    if len(config["answers"]) > 64 or not all(isinstance(name, str) and name for name in config["answers"]):
        raise ConfigError('"answers" is a list of up to 64 schemas')
    report = config.get("report", "x")
    try:
        report.encode("utf-8")
    except UnicodeEncodeError as error:
        raise ConfigError('"report" is not a name a file can have') from error
    if not report or "\x00" in report:
        raise ConfigError('"report" is not a name a file can have')
    if not 0 <= config["max_text"] <= 1_000_000 or not 0 <= config["wait_s"] <= 86_400:
        raise ConfigError('"max_text" or "wait_s" is out of bounds')
    named = config["things"]
    if len(named) > 16 or len(set(map(str, named))) != len(named) or not all(isinstance(f, str) and f for f in named):
        raise ConfigError('"things" is a list of up to 16 fields, each named once')
    if not 0 <= config["read_at_most"] <= 1_000_000:
        raise ConfigError('"read_at_most" is out of bounds')
    asks = config.get("searches")
    if asks is not None:
        texts = all(isinstance(asks.get(key), str) and asks.get(key) for key in ("collection", "field"))
        if set(asks) != {"collection", "field"} or not texts or not is_collection(asks["collection"]):
            raise ConfigError('"searches" is a "collection", named as one is, and a "field" of the message')
    if "remembers" in config:
        try:
            config["remembers"] = recall.read_remembers(config["remembers"], MAX_BODY)
        except recall.RecallError as error:
            raise ConfigError(str(error)) from error
    out = config.get("writes_out")
    if out is not None:
        texts = all(isinstance(out.get(key), str) for key in ("field", "name", "type"))
        if set(out) != {"field", "name", "type"} or not texts:
            raise ConfigError('"writes_out" is a "field", a "name" and a "type"')
        if config["fields"].get(out["field"]) != "str" or not is_media_type(out["type"]):
            raise ConfigError('"writes_out" takes a field of text that the actor sends, as a media type')
        # With the first number a reply can have, and with the longest.
        if not all(is_out_name(out["name"].replace("{n}", n)) for n in ("1", "9999999")):
            raise ConfigError('"writes_out": "name" is not a name a file that leaves the run can have')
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
        inbox: Path | None = None,
        outbox: Path | None = None,
    ) -> None:
        self._channel = channel
        # Where the kernel puts the things this actor is handed, and takes what it has for keeping.
        self._inbox, self._outbox = inbox, outbox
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
        self.refused = 0  # replies the kernel refused to send
        self._read = 0  # letters of things read into the last prompt
        # The passages found for the message being answered: none if nothing was asked.
        self._found: list[dict[str, Any]] | None = None
        self._unshown = 0  # how many of them the model was not given, the last time it was given any
        self.not_shown = 0  # passages found that the model was not given, in all
        self.searched = 0  # questions it asked of the run's knowledge and was answered
        # What was said before, as the kernel gave it for the message being answered: none
        # if the actor does not remember, or was not given it.
        self._before: list[dict[str, str]] | None = None
        self._shown_before = ""  # as much of it as the model is given this time, as it is given
        self._given = ""  # what the model was given to answer, as it is kept of an exchange
        self.recalled = 0  # replies for which the model was given some of what was said before
        self.given_before = 0  # exchanges the model was given again, in all
        self.given_less = 0  # replies for which it was given fewer than were kept, or none
        self.not_recalled = 0  # replies before which the kernel would not give what was kept
        self.kept = 0  # exchanges it had the kernel keep
        self.not_kept = 0  # and those the kernel would not keep
        self._sent = 0  # how many the kernel took and delivered
        self.written_out = 0  # replies that also left the run as a file
        self.not_written_out = 0  # and those that were to, and did not
        self.held_out = 0  # and those that wait for an operator before they do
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
            elif outcome == "denied" and op in ("send", "put", "file_out", "search", "board_read", "board_patch"):
                raise PermissionError(op)
            elif outcome == "error" and op == "search":
                raise Unread("the search could not be made")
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
                if not isinstance(message, dict) or not {"from", "schema", "body"} <= set(message):
                    raise Ended("recv: the kernel's answer is not a message")
                return message
            if self._clock() >= until:
                raise GaveUp("no message came")
            self._sleep(ASK_AGAIN_S)

    def prompt(self, message: dict[str, Any] | None, most: int | None = None) -> str:
        """What the model is given before it writes: what it is, what came, and what is asked of it.

        `most` is how many letters of the things a message names are read, in all: as many as
        the description says, unless told fewer. `Unread` if one of them cannot be read.
        What was said before in the run, if the actor has been given it for this message
        (`_shown_before`), comes after what the actor is and before the message.
        """
        config = self._config
        if message is None:
            said = self._given = config["opens_with"]
        else:
            body = json.dumps(message["body"], ensure_ascii=False, separators=(",", ":"), sort_keys=True)
            said = f"[message from {message['from']}, {message['schema']}]\n{body}"
            self._given = body
            left = config["read_at_most"] if most is None else most
            self._read = self._unshown = 0
            for field, digest in self._named(message):
                text, more = self._thing(field, digest, left)
                left -= len(text)
                self._read += len(text)
                self._given += f"\n{text}"
                noted = ", and there is more of it that was not read" if more else ""
                where = json.dumps(field, ensure_ascii=False)
                said += f"\n[the thing {digest}, in {where}, as text{noted}]\n{text}\n[the thing {digest} ends]"
            said += self._passages(left)
        # With several to send to, what is written next may be for another than the one who wrote.
        asked = "reply to" if len(self._to) == 1 else "write to"
        earlier = f"{self._shown_before}\n\n" if self._shown_before else ""
        return f"{config['system']}\n\n{earlier}{said}\n\n[{asked} {self.to()}, {config['schema']}]\n"

    def _recall(self) -> list[dict[str, str]] | None:
        """What was said before, if this actor remembers and the kernel gives it: asked once for each message."""
        told = self._config.get("remembers")
        if told is None:
            return None
        try:
            before = recall.kept(self._ask("board_read", area=told["area"], key=recall.KEY))
        except PermissionError:
            # Refused, and on the record as refused: the message is answered by itself.
            self.not_recalled += 1
            return None
        if before is None:
            raise Ended(f"board_read: what is kept in {told['area']!r} is not what was said before")
        return before

    def _keep(self, body: dict[str, Any]) -> None:
        """Have the kernel keep what was just said, with what was said before it."""
        told = self._config.get("remembers")
        if told is None or self._before is None:
            return
        now = recall.with_new(self._before, self._given, recall.said_of(body), told)
        try:
            self._ask("board_patch", area=told["area"], patch=recall.patch(now))
        except PermissionError:
            self.not_kept += 1
            return
        self.kept += 1

    def _passages(self, left: int) -> str:
        """What was found for the message, as the model is given it: as much as `left` letters allow.

        Every line of a passage begins with `| `, and no line about one does: a passage cannot
        say where it ends, or that something else begins, whatever is written in it. The lines
        about a passage are counted with it, so that less is given when less can be held.
        """
        if self._found is None:
            return ""
        if not self._found:
            return f"\n[nothing was found in {self._config['searches']['collection']} for this message]"
        said, shown = "", 0
        for found in self._found:
            of = f"{found['doc']} at {found['at']}"
            about = len(f"\n[a passage found, of the text {of}, cut short]\n\n[the passage of {of} ends]")
            if left <= about:
                break
            text = found["text"][: left - about]
            left -= about + len(text)
            self._read += about + len(text)
            noted = ", cut short" if len(text) < len(found["text"]) else ""
            lines = "\n".join(f"| {line}" for line in text.split("\n"))
            said += f"\n[a passage found, of the text {of}{noted}]\n{lines}\n[the passage of {of} ends]"
            shown += 1
        self._unshown = len(self._found) - shown
        if self._unshown:
            said += f"\n[{self._unshown} more passage(s) were found and are not given here]"
        return said

    def _search(self, message: dict[str, Any] | None) -> list[dict[str, Any]] | None:
        """What the run's knowledge has for a message, if this actor is to ask: asked once for each message."""
        asks = self._config.get("searches")
        if asks is None or message is None:
            return None
        body = message["body"] if isinstance(message["body"], dict) else {}
        question = body.get(asks["field"])
        if not isinstance(question, str):
            raise Unread(f"{asks['field']!r} of the message is no question to search with")
        try:
            answer = self._ask("search", collection=asks["collection"], query=question[:QUESTION_AT_MOST])
        except PermissionError:
            raise Unread(f"the kernel refused a search of {asks['collection']!r}") from None
        found = answer.get("passages") if isinstance(answer, dict) else None
        if not isinstance(found, list) or not all(_is_found(one) for one in found):
            raise Ended("search: the kernel's answer is not passages")
        self.searched += 1
        return found

    def _named(self, message: dict[str, Any]) -> list[tuple[str, str]]:
        """The things a message names, in the fields the description says name things: each once."""
        body = message["body"] if isinstance(message["body"], dict) else {}
        found: list[tuple[str, str]] = []
        for field in self._config["things"]:
            value = body.get(field)
            if value is None or value in [digest for _, digest in found]:
                continue
            if not isinstance(value, str) or not is_digest(value):
                raise Unread(f"{field!r} of the message does not name a thing")
            found.append((field, value))
        return found

    def _thing(self, field: str, digest: str, most: int) -> tuple[str, bool]:
        """A thing a message names: its text, as far as so many letters, and whether there is more of it."""
        if self._inbox is None:
            raise Unread(f"the thing in {field!r} cannot be read: this actor was not told where its things are")
        try:
            with (self._inbox / digest).open("rb") as file:
                # A letter is at most four bytes: this is enough to know whether there is more.
                raw = file.read(4 * most + 4)
        except OSError as error:
            raise Unread(f"the thing in {field!r} could not be read: {error.strerror or error}") from error
        text = raw.decode("utf-8", errors="replace")
        return text[:most], len(text) > most

    def _write_out(self, body: dict[str, Any]) -> None:
        """Have what was written in a reply leave the run as a file, if the description says so."""
        out = self._config.get("writes_out")
        if out is None or not body.get(out["field"]):
            return
        name = out["name"].replace("{n}", str(self._sent))
        try:
            if self._outbox is None:
                raise OSError("this actor was not told where its things are")
            written = self._outbox / name
            written.write_bytes(body[out["field"]].encode("utf-8"))
        except OSError:
            # Not written where the kernel takes it from: the kernel is not asked.
            self.not_written_out += 1
            return
        try:
            kept = self._ask("put", name=name, type=out["type"])
            if not isinstance(kept, dict) or not isinstance(kept.get("digest"), str):
                raise Ended("put: the kernel's answer does not name what it kept")
            left = self._ask("file_out", name=name, digest=kept["digest"])
            held = isinstance(left, dict) and type(left.get("held")) is int
            if not held and (not isinstance(left, dict) or not isinstance(left.get("as"), str)):
                raise Ended("file_out: the kernel's answer does not name what it wrote")
        except PermissionError:
            # Refused, and on the record as refused.
            self.not_written_out += 1
            return
        except Ended:
            self.not_written_out += 1
            raise
        finally:
            # What the kernel took is no longer there; what it did not take is not left lying.
            with contextlib.suppress(OSError):
                written.unlink()
        # Held for a person to let out or not: asked for, and not written yet.
        self.held_out += held
        self.written_out += not held

    def to(self) -> str:
        """Who the reply being written is for: the actors it sends to, in turn."""
        return self._to[self._replies % len(self._to)]

    def turn(self, message: dict[str, Any] | None) -> bool:
        """Answer a message, or speak first. Nothing of it is held when it is done.

        What was said before, what was given and what was written are this reply's: they
        are let go of whatever becomes of it, so that the next reply has of an earlier one
        only what the kernel gives it.
        """
        try:
            return self._turn(message)
        finally:
            self._before, self._given, self._shown_before = None, "", ""

    def _turn(self, message: dict[str, Any] | None) -> bool:
        """Write one reply and send it. Whether the kernel took it.

        A message that is more than the model holds, or that the model has
        no token to answer with, gets no reply: nothing is sent, and it is
        counted, so that the actor ends as one that failed. So is a reply
        the kernel refused to send.
        """
        to = self.to()
        most = self._config["read_at_most"]
        try:
            # Asked once for a message, however often the model is then given it.
            self._found = self._search(message)
        except Unread as error:
            self._found = None
            self._replies += 1
            self.unanswered += 1
            self.last_unanswered = f"{type(error).__name__}: {error}"
            return False
        self._before = self._recall()
        # How many of the latest exchanges the model is given: all that are kept, and one fewer
        # each time it holds no more.
        latest = len(self._before or [])
        while True:
            asked = ""
            try:
                self._writer.reset()
                before = recall.shown(self._before or [], latest)
                self._shown_before = before
                asked = self.prompt(message, most)
                self._writer.give(asked)
                if latest > 0 and self._writer.room() < self._config["max_tokens"]:
                    # With so much of what was said before there is no room left to write in:
                    # without the earliest exchange of it. Found before any pass over the model.
                    latest -= 1
                    continue
                text = self._writer.write(self._grammar, self._config["max_tokens"])
                break
            except ContextFull as error:
                # More than the model holds: without the earliest exchange it was given of what
                # was said before, one at a time, and then with none of it, before less of the
                # things is read.
                if asked and latest > 0:
                    latest -= 1
                    continue
                # With less of the things read, if any of them was.
                # Half of what was read of them, and not less than a little: then it is given up.
                if asked and self._read > LEAST_READ:
                    most = max(LEAST_READ, min(most, self._read) // 2)
                    # With less of the things read there may be room for what was said before.
                    latest = len(self._before or [])
                    continue
                failed: Exception = error
            except (CannotWrite, Unread) as error:
                failed = error
            # The next reply is for the next of them, whatever became of this one.
            self._replies += 1
            self.unanswered += 1
            self.last_unanswered = f"{type(failed).__name__}: {failed}"
            return False
        self._replies += 1
        self.not_shown += self._unshown
        if self._before:
            # What the model was given of it for the reply it wrote.
            self.recalled += latest > 0
            self.given_before += latest
            self.given_less += latest < len(self._before)
        body = json.loads(text)
        try:
            held = self._ask("send", to=to, schema=self._config["schema"], body=body)
        except PermissionError:
            # Refused, and on the record as refused: nothing will come in answer to it.
            self.refused += 1
            self.last_unanswered = f"the kernel refused what was written to {to}"
            return False
        if held is not None:
            # Held for a person to let through or not: it has not been sent, and is not written out.
            return True
        self._sent += 1
        # Written out before it is kept: a reply that was sent is not left unwritten because
        # the board would not take it.
        self._write_out(body)
        self._keep(body)
        return True

    def run(self) -> None:
        """Speak first if told to, answer for as many turns as told, then only hear."""
        turns = told = self._config["turns"]
        # One that answers only some of what comes answers each by itself: what it could not
        # answer is counted, and the next is still its to answer.
        each = bool(self._config["answers"])
        heard = 0
        if turns and self._config["opens_with"] is not None:
            self.turn(None)
            turns -= 1
        while turns > 0:
            # Nothing is waited for in answer to what was not sent.
            if (self.unanswered or self.refused) and not each:
                return
            message = self.receive()
            # What is not its to answer is heard, and is not a turn.
            if each and message["schema"] not in self._config["answers"]:
                heard += not str(message["from"]).startswith("@")
                continue
            self.turn(message)
            turns -= 1
        if (self.unanswered or self.refused) and not each:
            return
        # The last word may be someone else's: taken, and not answered. What comes from
        # outside the run meanwhile is taken too, and is nobody's word. What was heard
        # between two turns is of these; and no word is waited for in answer to what was not sent.
        hears = self._config["then_hears"]
        if each and told:
            hears = hears * self._sent // told
        while heard < hears:
            heard += not str(self.receive()["from"]).startswith("@")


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
    # What the model is shown of things, and what of its own leaves the run.
    if config["things"]:
        facts["reads_things"] = {"in": config["things"], "at_most": config["read_at_most"]}
    if "writes_out" in config:
        facts["writes_out"] = config["writes_out"]
    if "searches" in config:
        facts["searches"] = {**config["searches"], "at_most": config["read_at_most"]}
    if "remembers" in config:
        facts["remembers"] = config["remembers"]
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
    for did not come; 4 when it had a message it could write no reply to,
    or the kernel refused to send one; 5 when a reply that was to leave the run as a file did not;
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
        # Where its things are, as the kernel told this process; nowhere, in a run that keeps none.
        boxes = [os.environ.get(name) for name in ("PSCRIPT_INBOX", "PSCRIPT_OUTBOX")]
        inbox, outbox = (Path(box) if box else None for box in boxes)
        if (config["things"] and inbox is None) or ("writes_out" in config and outbox is None):
            raise ConfigError("it is to read or write things, and the run keeps none for it")
        actor = LanguageActor(Pipe(sys.stdin.buffer, output), backend, config, inbox=inbox, outbox=outbox)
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
        code = 4 if actor.unanswered or actor.refused else 5 if actor.not_written_out else 0
        why = actor.last_unanswered
        if code == 5:
            why = f"{actor.not_written_out} of its replies did not leave the run as a file"
    except Gone as error:
        why = str(error)
    except GaveUp as error:
        code, why = 3, str(error)
        if actor.not_written_out:
            why = f"{why}; {actor.not_written_out} of its replies did not leave the run as a file"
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
        "refused": actor.refused,
        "written_out": actor.written_out,
        "not_written_out": actor.not_written_out,
        "held_out": actor.held_out,
        "searched": actor.searched,
        "not_shown": actor.not_shown,
        "recalled": actor.recalled,
        "given_before": actor.given_before,
        "given_less": actor.given_less,
        "not_recalled": actor.not_recalled,
        "kept": actor.kept,
        "not_kept": actor.not_kept,
        "model_loaded_s": loaded,
        "read_at_once": config["read_at_once"],
        "passes": timings(actor),
    }
    # Said before the model is let go of: letting go can fail too, and changes nothing by then.
    _write_report(report, facts)
    with contextlib.suppress(Exception):
        backend.close()
    return code
