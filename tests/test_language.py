"""The language actor: the grammar, the writer, and the actor against the reference kernel."""

from __future__ import annotations

import hashlib
import io
import json
import os
import struct

import pytest

from conftest import POLICY, build
from palimpsests_script.errors import ActorNotRunning, PolicyDenied, ScriptError, StopLatched
from palimpsests_script.language import actor as actors
from palimpsests_script.language.actor import ConfigError, Ended, GaveUp, Gone, LanguageActor, Pipe, read_config
from palimpsests_script.language.backend import Entry, PlainText
from palimpsests_script.language.grammar import MAX_DIGITS, Grammar, GrammarError
from palimpsests_script.language.toy import VOCABULARY, ToyBackend
from palimpsests_script.language.writer import READ_AT_ONCE, CannotWrite, ContextFull, Writer, best, top
from palimpsests_script.model import Message
from palimpsests_script.policy import StopLevel

FIELDS = {"text": "str", "count": "int", "done": "bool"}


def whole(grammar: Grammar, text: str) -> bool:
    at = grammar.advance(grammar.start(), text)
    return at is not None and grammar.complete(at)


# ---- the grammar ---------------------------------------------------------------


@pytest.mark.parametrize(
    "body",
    [
        {"text": "hi there", "count": 12, "done": True},
        {"text": "", "count": -7, "done": False},
        {"text": "кома, і {дужки}: усе це літери", "count": 0, "done": True},
        {"text": "x" * 50, "count": 10**MAX_DIGITS - 1, "done": False},
    ],
)
def test_a_body_written_the_one_way_is_taken_and_is_the_body(body: dict) -> None:
    grammar = Grammar(FIELDS, 50)
    text = json.dumps(body, ensure_ascii=False, separators=(",", ":"))
    assert whole(grammar, text)
    assert json.loads(text) == body
    # And letter by letter it is the same as all at once.
    at = grammar.start()
    for letter in text:
        at = grammar.advance(at, letter)
    assert grammar.complete(at) and grammar.kind(at) == "end"


@pytest.mark.parametrize(
    "text",
    [
        '{"text":"a\\"b","count":1,"done":true}',  # an escape
        '{"text":"a\\\\","count":1,"done":true}',
        '{"text":"a\nb","count":1,"done":true}',  # a control character
        '{"text":"a\x7fb","count":1,"done":true}',
        '{"text":"a\ufffdb","count":1,"done":true}',  # what stands for unreadable text
        '{"text":"a","count":01,"done":true}',  # a needless zero
        '{"text":"a","count":-0,"done":true}',
        '{"text":"a","count":-,"done":true}',
        '{"text":"a","count":,"done":true}',
        '{"text":"a","count":1.5,"done":true}',
        '{"text":"a","count":١,"done":true}',  # a digit, but not one of the ten
        '{"text":"a","count":' + "1" * (MAX_DIGITS + 1) + ',"done":true}',
        '{"text":"a","count":1,"done":tru}',
        '{"text":"a","count":1,"done":True}',
        '{"text":"a","count":1,"done":truefalse}',
        '{"text":"a","count":1,"done":true} ',  # anything after the end
        '{"text":"a", "count":1,"done":true}',  # a space the one way does not have
        '{"count":1,"text":"a","done":true}',  # another order
        '{"text":"a","count":1}',
        '{"text":"' + "x" * 51 + '","count":1,"done":true}',  # too long
        "",
    ],
)
def test_anything_else_is_not_taken(text: str) -> None:
    assert not whole(Grammar(FIELDS, 50), text)


def test_what_is_fixed_is_told_and_a_value_can_be_ended_from_anywhere() -> None:
    grammar = Grammar(FIELDS, 5)
    at = grammar.start()
    assert (grammar.kind(at), grammar.fixed(at), grammar.finish(at), grammar.room(at)) == ("fixed", '{"text":"', "", 0)
    at = grammar.advance(at, '{"te')
    assert grammar.fixed(at) == 'xt":"'
    at = grammar.advance(at, 'xt":"')
    assert (grammar.kind(at), grammar.fixed(at), grammar.room(at)) == ("str", "", 5)
    at = grammar.advance(at, "abc")
    assert grammar.room(at) == 2 and grammar.advance(at, "def") is None
    # Every place a value can be left at has an ending, and the ending is one the grammar takes.
    places = [at, grammar.advance(at, "de")]
    number = grammar.advance(at, '","count":')
    assert grammar.kind(number) == "int"
    places += [number, grammar.advance(number, "-"), grammar.advance(number, "0"), grammar.advance(number, "-41")]
    flag = grammar.advance(number, '7,"done":')
    assert grammar.kind(flag) == "bool"
    places += [flag, grammar.advance(flag, "t"), grammar.advance(flag, "fals")]
    for place in places:
        ended = grammar.advance(place, grammar.finish(place))
        assert ended is not None and grammar.kind(ended) in ("fixed", "end"), place
    assert grammar.finish(grammar.advance(number, "-")) == "1,"
    assert grammar.finish(number) == "0," and grammar.finish(flag) == "false"
    assert grammar.finish(grammar.advance(flag, "t")) == "rue"
    # Followed to the end, the endings give a body.
    at, text = grammar.start(), ""
    while not grammar.complete(at):
        more = grammar.fixed(at) or grammar.finish(at)
        at, text = grammar.advance(at, more), text + more
    assert json.loads(text) == {"text": "", "count": 0, "done": False}


def test_a_schema_with_nothing_in_it_and_one_that_cannot_be_written() -> None:
    empty = Grammar({})
    assert empty.fixed(empty.start()) == "{}" and whole(empty, "{}")
    # A name is written as JSON writes it, whatever is in it.
    odd = Grammar({'a"b': "bool"})
    assert whole(odd, '{"a\\"b":true}')
    for fields in [{"a": "list"}, {"a": "dict"}, {"a": "float"}, {"a": 1}, {1: "str"}, ["a"], None]:
        with pytest.raises(GrammarError):
            Grammar(fields)  # type: ignore[arg-type]
    for bad in (-1, 1.5, True, None):
        with pytest.raises(GrammarError):
            Grammar(FIELDS, bad)  # type: ignore[arg-type]


# ---- the model without weights --------------------------------------------------


def test_the_toy_model_is_the_same_every_time_and_keeps_to_its_surface() -> None:
    assert len(set(VOCABULARY)) == len(VOCABULARY) and VOCABULARY[0] == ""
    one, other = ToyBackend(seed=3), ToyBackend(seed=3)
    tokens = one.tokenize('hello you: {"task":"go", ~}')
    assert one.detokenize(tokens) == 'hello you: {"task":"go", }'  # a letter in no piece is passed over
    first = one.decode([Entry(0, tokens)])[0]
    assert first == other.decode([Entry(0, tokens)])[0] and len(first) == len(VOCABULARY)
    assert first != ToyBackend(seed=4).decode([Entry(0, tokens)])[0]
    # Scores wanted or not, the tokens are taken; and a sequence goes on from where it is.
    assert one.decode([Entry(0, [1], start_pos=len(tokens), wants_logits=False)]) == {}
    with pytest.raises(ValueError, match="tokens long"):
        one.decode([Entry(0, [1], start_pos=0)])
    assert one.passes == 2
    one.seq_remove(0, 2, 4)
    one.decode([Entry(0, [1], start_pos=len(tokens) - 1)])
    one.seq_remove(0)
    one.decode([Entry(0, [1], start_pos=0)])
    one.close()
    one.decode([Entry(0, [1], start_pos=0)])


# ---- the writer -------------------------------------------------------------------


def test_what_is_written_is_always_a_body_of_the_schema() -> None:
    for seed in range(40):
        for fields, longest in [
            (FIELDS, 30),
            ({"text": "str"}, 8),
            ({"a": "int", "b": "int"}, 0),
            ({"ok": "bool"}, 5),
            ({}, 5),
        ]:
            backend = ToyBackend(seed)
            steps = []
            writer = Writer(backend, lambda steps=steps: steps.append(1))
            writer.give("Say something.\n")
            grammar = Grammar(fields, longest)
            text = writer.write(grammar, max_tokens=12)
            assert whole(grammar, text), text
            body = json.loads(text)
            assert list(body) == list(fields)
            for name, kind in fields.items():
                assert type(body[name]) is {"str": str, "int": int, "bool": bool}[kind]
                assert kind != "str" or len(body[name]) <= longest
            # One step asked for each pass made. Text takes at most its tokens and one pass
            # more to find it is over; a number or a word is short by its nature.
            texts = sum(kind == "str" for kind in fields.values())
            others = len(fields) - texts
            assert len(steps) == backend.passes <= 12 + texts + others * 17
            # The same again is the same.
            again = Writer(ToyBackend(seed), lambda: None)
            again.give("Say something.\n")
            assert again.write(grammar, max_tokens=12) == text


def test_with_no_tokens_for_text_a_text_is_empty_and_the_rest_is_still_the_models() -> None:
    backend = ToyBackend(1)
    writer = Writer(backend, lambda: None)
    writer.give("x")
    body = json.loads(writer.write(Grammar(FIELDS), max_tokens=0))
    assert body["text"] == "" and type(body["count"]) is int and type(body["done"]) is bool
    assert backend.passes > 0
    # With only text to write, the model is not asked at all.
    alone = ToyBackend(1)
    writer = Writer(alone, lambda: None)
    writer.give("x")
    assert writer.write(Grammar({"text": "str"}), max_tokens=0) == '{"text":""}' and alone.passes == 0


class Told:
    """A model that says what it is told to: the scores are highest for the next piece of a script."""

    def __init__(self, pieces: list[str], script: list[str]) -> None:
        self.pieces = pieces
        self.script = list(script)
        self.passes = 0

    def tokenize(self, text: str, *, add_special: bool = True) -> list[int]:
        return [self.pieces.index("·")] * max(1, len(text))

    def detokenize(self, tokens) -> str:
        return "".join(self.pieces[token] for token in tokens)

    def decode(self, entries) -> dict:
        self.passes += 1
        if not entries[0].wants_logits:
            return {}
        wanted = self.script.pop(0) if self.script else ""
        return {0: [1.0 if piece == wanted else 0.0 for piece in self.pieces]}

    def seq_remove(self, seq_id: int, p0: int = -1, p1: int = -1) -> None:
        pass

    def close(self) -> None:
        pass


PIECES = ["", "·", "<|end|>", "Done", " now", '"', '",', "7", "-", ",", "}", "true", "fal", "se"]


def told(script: list[str], fields: dict, max_tokens: int = 20, pieces: list[str] = PIECES) -> tuple[str, Told]:
    backend = Told(pieces, script)
    writer = Writer(backend, lambda: None)
    writer.give("x")
    return writer.write(Grammar(fields, 40), max_tokens), backend


def test_a_model_that_would_say_no_more_ends_its_text_there() -> None:
    # A token with no text is the model's mark for "no more". It is not written; the text ends.
    text, backend = told(["Done", " now", "", "Done"], {"text": "str"})
    assert text == '{"text":"Done now"}' and backend.passes == 3
    # It is the same when the mark is all the model wants from the start.
    assert told([""], {"text": "str"})[0] == '{"text":""}'
    # A model that closes the text itself is taken at its word, and what it says next is the next value.
    text, _ = told(["Done", '",', "7", "}"], {"text": "str", "count": "int"})
    assert text == '{"text":"Done","count":7}'
    # Out of tokens, a text is cut where it is; the number after it is still asked for.
    text, _ = told(["Done", " now", "7", "7", "}"], {"text": "str", "count": "int"}, max_tokens=2)
    assert text == '{"text":"Done now","count":77}'


def test_a_number_or_a_word_is_never_made_up_for_the_model() -> None:
    # A number begun is ended as it stands when nothing more can follow it.
    without_closers = [piece for piece in PIECES if piece not in (",", "}", '",')]
    text, _ = told(["7", "7"], {"count": "int"}, pieces=without_closers)
    assert json.loads(text) == {"count": int("7" * 15)}
    # A word begun is the model's from its first letter.
    assert told(["fal"], {"done": "bool"}, pieces=[p for p in PIECES if p != "se"])[0] == '{"done":false}'
    # With nothing to begin one with, nothing is written at all.
    no_digits = ["", "·", "Done", '"', ","]
    for fields in ({"count": "int"}, {"done": "bool"}, {"text": "str", "count": "int"}):
        with pytest.raises(CannotWrite):
            told(["Done"], fields, pieces=no_digits)
    # A minus alone is not a number begun.
    with pytest.raises(CannotWrite):
        told(["-"], {"count": "int"}, pieces=["", "·", "-", ","])


def test_what_is_to_be_read_goes_to_the_model_a_stretch_at_a_time_with_a_step_for_each() -> None:
    backend = ToyBackend(2)
    steps: list[int] = []
    writer = Writer(backend, lambda: steps.append(backend.passes))
    said = "hello " * 100
    writer.give(said)
    writer.write(Grammar({"ok": "bool"}), max_tokens=5)
    waiting = len(backend.tokenize(said)) + len(backend.tokenize('{"ok":'))
    reading = -(-waiting // READ_AT_ONCE)
    # A step before each stretch, and no stretch read before its step was given.
    assert reading == 4 and steps[:reading] == list(range(reading))
    assert len(steps) == backend.passes


def test_one_writer_keeps_many_grammars_apart() -> None:
    backend = ToyBackend(3)
    writer = Writer(backend, lambda: None)
    for round_ in range(120):
        # Made and dropped each time: one may come to be where another was.
        grammar = Grammar({"a": "int"} if round_ % 2 else {"a": "bool", "b": "str"}, 10)
        writer.reset()
        writer.give("x")
        assert whole(grammar, writer.write(grammar, max_tokens=4))


def test_a_step_that_is_not_given_stops_the_writing_before_the_pass() -> None:
    class No(Exception):
        pass

    backend = ToyBackend(1)
    allowed = iter([None, None, No()])

    def step() -> None:
        outcome = next(allowed)
        if outcome is not None:
            raise outcome

    writer = Writer(backend, step)
    writer.give("x")
    with pytest.raises(No):
        writer.write(Grammar({"text": "str"}, 100), max_tokens=50)
    assert backend.passes == 2


def test_more_than_the_model_holds_is_not_given_to_it_and_nothing_cannot_be_gone_on_from() -> None:
    backend = ToyBackend(1)
    writer = Writer(backend, lambda: None, limit=6)
    writer.give("hello " * 10)
    with pytest.raises(ContextFull):
        writer.write(Grammar({"text": "str"}), max_tokens=5)
    assert backend.passes == 0
    writer.reset()
    with pytest.raises(ValueError, match="nothing to go on"):
        writer._scores()


def test_the_best_of_equals_is_the_lowest_token_whatever_holds_the_scores() -> None:
    class Array(list):
        def take(self, allowed):
            return Array(self[i] for i in allowed)

        def argmax(self):
            return self.index(max(self))

    scores = [0.1, 0.9, 0.9, 0.5, 0.95]
    for held in (scores, Array(scores)):
        assert best(held, [0, 1, 2, 3]) == 1
        assert best(held, [2, 3]) == 2
        assert best(held, [0, 3, 4]) == 4


# ---- the actor against the reference kernel ------------------------------------------


class Inside:
    """The reference kernel, reached the way the pipe reaches the real one."""

    def __init__(self, kernel, actor_id: str) -> None:
        self.kernel = kernel
        self.actor_id = actor_id
        self.calls: list[str] = []

    def call(self, op: str, **fields):
        self.calls.append(op)
        try:
            if op == "step":
                value = self.kernel.step(self.actor_id)
            elif op == "recv":
                message = self.kernel.recv(self.actor_id)
                value = message and {"from": message.sender, "schema": message.schema, "body": message.body}
            else:
                value = self.kernel.send(
                    Message(self.actor_id, fields["to"], fields["schema"], fields["body"], frozenset())
                )
        except PolicyDenied:
            return {"r": "denied"}
        except ActorNotRunning:
            return {"r": "not_running"}
        except StopLatched:
            return {"r": "latched"}
        except ScriptError:
            return {"r": "error"}
        return {"r": "ok", "v": value}


def started(policy: dict | None = None):
    kernel, _ = build(policy)
    kernel.start()
    return kernel


def described(**changes) -> dict:
    config = {
        "backend": {"kind": "toy", "seed": 5},
        "system": "You are the planner.",
        "opens_with": "Hand out a task.",
        "to": "worker",
        "schema": "task/1",
        "fields": {"text": "str"},
        "max_tokens": 10,
        "max_text": 80,
        "wait_s": 0,
    }
    return read_config(json.dumps({**config, **changes}))


WORKER = {"system": "You are the worker.", "opens_with": None, "to": "planner", "schema": "report/1"}


def events(kernel, kind: str) -> list[dict]:
    return [event.fields for event in kernel._journal.events if event.kind == kind]


def test_two_actors_on_one_kind_of_model_talk_through_the_kernel() -> None:
    kernel = started()
    planner = LanguageActor(Inside(kernel, "planner"), ToyBackend(5), described(turns=2))
    worker = LanguageActor(Inside(kernel, "worker"), ToyBackend(5), described(**WORKER))
    assert planner.turn(None)
    worker.run()
    assert planner.turn(planner.receive())
    sent = events(kernel, "message")
    assert [(m["from"], m["to"], m["schema"]) for m in sent] == [
        ("planner", "worker", "task/1"),
        ("worker", "planner", "report/1"),
        ("planner", "worker", "task/1"),
    ]
    assert len(events(kernel, "delivered")) == 2
    # Steps were asked for and left nothing on the record.
    assert planner.steps > 0 and worker.steps > 0
    assert not events(kernel, "denied") and not events(kernel, "stop_effect")


def test_a_budget_on_steps_stops_an_actor_between_two_tokens() -> None:
    stop = {"when": {"budget": "steps", "over": 4, "window_ms": 60000}, "target": "planner", "level": "pause"}
    kernel = started({**POLICY, "stop": [stop, *POLICY["stop"]]})
    backend = ToyBackend(5)
    waits: list[int] = []

    def sleep(_: float) -> None:
        # The actor is paused and waiting. Every third time it asks, an operator lets it go on.
        waits.append(backend.passes)
        if len(waits) % 3 == 0:
            kernel.operator_resume("op", "planner")

    planner = LanguageActor(Inside(kernel, "planner"), backend, described(wait_s=60), sleep=sleep)
    assert planner.turn(None)
    # It was paused after every fourth pass, and made no pass while it waited.
    pauses = len(waits) // 3
    assert pauses >= 1 and waits == [4 * (n // 3 + 1) for n in range(len(waits))]
    assert backend.passes == planner.steps > 4 * pauses
    assert [e["cause"] for e in events(kernel, "stop_effect")] == ["budget:steps"] * pauses
    assert len(events(kernel, "message")) == 1


def test_an_actor_that_is_stopped_for_good_or_latched_ends_without_another_pass() -> None:
    kernel = started()
    backend = ToyBackend(5)
    channel = Inside(kernel, "planner")
    planner = LanguageActor(channel, backend, described(wait_s=60), sleep=lambda _: kernel.full_stop("op"))
    kernel.operator_stop("op", "planner", StopLevel.STOP)
    with pytest.raises(Gone, match="everything has been stopped"):
        planner.run()
    assert backend.passes == 0 and not events(kernel, "message")
    assert channel.calls == ["step", "step"]


def test_an_actor_that_is_paused_and_not_let_go_on_gives_up_in_the_end() -> None:
    kernel = started()
    kernel.operator_stop("op", "planner", StopLevel.PAUSE)
    ticks = iter(range(100))
    slept: list[float] = []
    backend = ToyBackend(5)
    planner = LanguageActor(
        Inside(kernel, "planner"), backend, described(wait_s=4), sleep=slept.append, clock=lambda: next(ticks)
    )
    with pytest.raises(GaveUp, match="paused, and not let go on"):
        planner.run()
    assert len(slept) == 3 and backend.passes == 0


def test_a_refused_message_and_one_too_long_for_the_model_are_not_sent() -> None:
    kernel = started()
    # The worker may not send tasks.
    wrong = LanguageActor(Inside(kernel, "worker"), ToyBackend(5), described(to="planner"))
    assert not wrong.turn(None)
    assert len(events(kernel, "denied")) == 1 and not events(kernel, "message")
    crowded = LanguageActor(Inside(kernel, "planner"), ToyBackend(5), described(system="hello " * 5000))
    assert not crowded.turn(None) and crowded.unanswered == 1
    assert not events(kernel, "message")
    # And one the model has no token to answer with.
    mute = LanguageActor(Inside(kernel, "planner"), Told(["", "·"], []), described(fields={"n": "int"}))
    assert not mute.turn(None) and mute.unanswered == 1
    assert not events(kernel, "message")


def test_an_actor_waits_for_a_message_only_as_long_as_it_was_told() -> None:
    kernel = started()
    ticks = iter(range(100))
    slept: list[float] = []
    worker = LanguageActor(
        Inside(kernel, "worker"),
        ToyBackend(5),
        described(**WORKER, wait_s=3),
        sleep=slept.append,
        clock=lambda: next(ticks),
    )
    with pytest.raises(GaveUp, match="no message came"):
        worker.run()
    assert len(slept) == 2
    # After its turns it may hear more without answering.
    kernel = started()
    planner = LanguageActor(Inside(kernel, "planner"), ToyBackend(5), described(then_hears=1))
    listener = Inside(kernel, "worker")
    worker = LanguageActor(listener, ToyBackend(5), described(**WORKER, turns=0, then_hears=1))
    planner.turn(None)
    worker.run()
    assert listener.calls == ["recv"] and len(events(kernel, "delivered")) == 1
    with pytest.raises(ConfigError, match="then_hears"):
        described(then_hears=-1)
    # With no turns it does nothing at all.
    idle = Inside(kernel, "worker")
    LanguageActor(idle, ToyBackend(5), described(**WORKER, turns=0)).run()
    assert idle.calls == []


def test_the_prompt_is_what_the_actor_is_what_came_and_what_is_asked() -> None:
    planner = LanguageActor(Inside(started(), "planner"), ToyBackend(5), described())
    assert planner.prompt(None) == "You are the planner.\n\nHand out a task.\n\n[reply to worker, task/1]\n"
    message = {"from": "worker", "schema": "report/1", "body": {"text": "готово", "n": 1}}
    assert planner.prompt(message) == (
        'You are the planner.\n\n[message from worker, report/1]\n{"n":1,"text":"готово"}\n\n[reply to worker, task/1]\n'
    )


# ---- the description ----------------------------------------------------------------


def test_a_description_is_checked_key_by_key() -> None:
    good = described()
    assert good["turns"] == 1 and good["max_tokens"] == 10
    assert (
        read_config(json.dumps({k: good[k] for k in ("backend", "system", "to", "schema", "fields")}))["max_tokens"]
        == 64
    )
    bad = [
        "not json",
        "[]",
        {"more": 1},
        {"turns": "1"},
        {"turns": True},
        {"turns": -1},
        {"max_tokens": 0},
        {"max_text": -1},
        {"wait_s": 10**6},
        {"system": None},
        {"backend": {"kind": "other"}},
        {"backend": {"kind": "toy", "model": "x"}},
        {"backend": {"kind": "toy", "seed": "1"}},
        {"backend": {"kind": "llamacpp"}},
        {"backend": {"kind": "llamacpp", "model": "m.gguf", "n_ctx": "big"}},
        {"backend": {"kind": "llamacpp", "model": "m.gguf", "n_ctx": 0}},
        {"backend": {"kind": ["toy"]}},
        {"max_text": 70_000},  # a body of that much text is more than the kernel takes
        '{"turns": 1, "turns": 2}',
        "[" * 100_000,
        {"fields": {"a": "list"}},
    ]
    for change in bad:
        text = change if isinstance(change, str) else json.dumps({**good, **change})
        with pytest.raises(ConfigError):
            read_config(text)
    for missing in ("backend", "system", "to", "schema", "fields"):
        with pytest.raises(ConfigError, match="missing"):
            read_config(json.dumps({k: v for k, v in good.items() if k != missing}))
    assert read_config(json.dumps({**good, "backend": {"kind": "llamacpp", "model": "m.gguf", "n_ctx": 512}}))


# ---- the pipe and the program --------------------------------------------------------


def framed(*answers: dict) -> io.BytesIO:
    data = b""
    for answer in answers:
        text = json.dumps(answer).encode()
        data += struct.pack("<I", len(text)) + text
    return io.BytesIO(data)


def test_the_pipe_speaks_frames_and_knows_when_the_kernel_is_gone() -> None:
    out = io.BytesIO()
    pipe = Pipe(framed({"id": 1, "r": "ok", "v": None}, {"id": 2, "r": "denied"}), out)
    assert pipe.call("step") == {"id": 1, "r": "ok", "v": None}
    assert pipe.call("send", to="b", schema="s", body={}) == {"id": 2, "r": "denied"}
    sent = out.getvalue()
    (length,) = struct.unpack("<I", sent[:4])
    assert json.loads(sent[4 : 4 + length]) == {"id": 1, "op": "step"}
    with pytest.raises(Ended, match="gone"):
        pipe.call("step")
    # An answer to another request, or cut short, or nowhere to write.
    with pytest.raises(Ended, match="not to this request"):
        Pipe(framed({"id": 9, "r": "ok"}), io.BytesIO()).call("step")
    with pytest.raises(Ended):
        Pipe(io.BytesIO(b"\x10\x00\x00\x00{"), io.BytesIO()).call("step")

    class Shut(io.BytesIO):
        def write(self, _):
            raise BrokenPipeError

    with pytest.raises(Gone, match="gone"):
        Pipe(io.BytesIO(), Shut()).call("step")
    # An answer that is not JSON, and a request larger than the kernel takes.
    with pytest.raises(Ended, match="cannot be read"):
        Pipe(io.BytesIO(struct.pack("<I", 3) + b"\xff{]"), io.BytesIO()).call("step")
    with pytest.raises(Ended, match="more than the kernel takes"):
        Pipe(io.BytesIO(), io.BytesIO()).call("send", body={"text": "x" * 300_000})
    # Letters go as themselves.
    out = io.BytesIO()
    with pytest.raises(Gone):
        Pipe(io.BytesIO(), out).call("send", body={"text": "так"})
    assert "так".encode() in out.getvalue()


class Std:
    """Standard input and output with bytes under them."""

    def __init__(self, data: bytes = b"") -> None:
        self.buffer = io.BytesIO(data)


def test_the_program_runs_an_actor_from_its_description(tmp_path, monkeypatch, capsys) -> None:
    path = tmp_path / "planner.json"
    path.write_text(json.dumps(described()), encoding="utf-8")
    # The kernel lets every step through and takes the message; then it is gone.
    answers = [{"id": n, "r": "ok", "v": None} for n in range(1, 40)]
    monkeypatch.setattr("sys.stdin", Std(framed(*answers).getvalue()))
    out = Std()
    monkeypatch.setattr("sys.stdout", out)
    assert actors.main([str(path)]) == 0
    frames, data = [], out.buffer.getvalue()
    while data:
        (length,) = struct.unpack("<I", data[:4])
        frames.append(json.loads(data[4 : 4 + length]))
        data = data[4 + length :]
    assert frames[-1]["op"] == "send" and frames[-1]["to"] == "worker"
    assert list(frames[-1]["body"]) == ["text"] and {f["op"] for f in frames[:-1]} == {"step"}
    # With the kernel gone from the start it ends quietly: that is not the actor's failure.
    monkeypatch.setattr("sys.stdin", Std())
    assert actors.main([str(path)]) == 0


def run_program(path, monkeypatch, *answers: dict) -> int:
    monkeypatch.setattr("sys.stdin", Std(framed(*answers).getvalue()))
    monkeypatch.setattr("sys.stdout", Std())
    return actors.main([str(path)])


def test_how_the_program_ends_says_what_happened(tmp_path, monkeypatch) -> None:
    path = tmp_path / "a.json"
    waiting = {**described(**WORKER), "wait_s": 0}
    path.write_text(json.dumps(waiting), encoding="utf-8")
    # The message it waited for did not come.
    assert run_program(path, monkeypatch, {"id": 1, "r": "ok", "v": None}) == 3
    # Paused, and not let go on.
    assert run_program(path, monkeypatch, {"id": 1, "r": "not_running"}) == 3
    # Everything was stopped: that is the run's end, not the actor's failure.
    assert run_program(path, monkeypatch, {"id": 1, "r": "latched"}) == 0
    # The kernel answered what it should not.
    assert run_program(path, monkeypatch, {"id": 1, "r": "error"}) == 1
    assert run_program(path, monkeypatch, {"id": 1, "r": "denied"}) == 1
    assert run_program(path, monkeypatch, {"id": 5, "r": "ok"}) == 1
    # A message it could write no reply to.
    message = {"from": "planner", "schema": "task/1", "body": {"text": "go"}}
    path.write_text(json.dumps({**waiting, "system": "hello " * 5000}), encoding="utf-8")
    assert run_program(path, monkeypatch, {"id": 1, "r": "ok", "v": message}) == 4
    # A model that cannot be had is said before anything is asked of the kernel.
    path.write_text(json.dumps({**waiting, "backend": {"kind": "llamacpp", "model": "none.gguf"}}), encoding="utf-8")

    def none(model: str, n_ctx: int):
        raise RuntimeError("no such model")

    monkeypatch.setattr(actors.backends, "llamacpp", none)
    assert run_program(path, monkeypatch) == 2
    path.write_bytes(b"\xff\xfe")
    assert run_program(path, monkeypatch) == 2


def test_the_kernels_pipe_is_kept_from_anything_else_that_writes(tmp_path, monkeypatch) -> None:
    out, err = (tmp_path / "out").open("w"), (tmp_path / "err").open("w")
    monkeypatch.setattr("sys.stdout", out)
    monkeypatch.setattr("sys.stderr", err)
    pipe = actors._own_output()
    pipe.write(b"frame")
    pipe.close()
    # What something else in the process prints goes where the kernel does not listen.
    os.write(out.fileno(), b"stray")
    out.close()
    err.close()
    assert (tmp_path / "out").read_bytes() == b"frame" and (tmp_path / "err").read_bytes() == b"stray"


class Lib:
    """The two calls of llama.cpp the plain-text backend makes, over a vocabulary of a few pieces."""

    pieces = (b"<s>", b"hello", b" world", b"<|end|>", "ї".encode()[:1], b"x" * 100)
    marks = (0, 3)

    def llama_tokenize(self, vocab, raw, length, tokens, size, add_special, parse_special) -> int:
        assert vocab == "vocab" and parse_special is False
        found = [0] if add_special else []
        text = bytes(raw[:length])
        while text:
            # Marks are not read out of text: only the plain pieces are looked for.
            token = next((t for t, p in enumerate(self.pieces) if t not in self.marks and text.startswith(p)), None)
            found.append(1 if token is None else token)
            text = text[len(self.pieces[token]) if token is not None else 1 :]
        if len(found) > size:
            return -len(found)
        for at, token in enumerate(found):
            tokens[at] = token
        return len(found)

    def llama_token_to_piece(self, vocab, token, piece, size, lstrip, special) -> int:
        assert vocab == "vocab" and special is False and lstrip == 0
        text = b"" if token in self.marks else self.pieces[token]
        if len(text) > size:
            return -len(text)
        piece[: len(text)] = text
        return len(text)


def test_with_a_model_in_a_file_text_is_only_ever_text() -> None:
    class Inner:
        _lib, _vocab = Lib(), "vocab"
        calls: list = []  # noqa: RUF012

        def decode(self, entries):
            self.calls.append(("decode", entries))
            return {0: [0.0]}

        def seq_remove(self, seq_id, p0=-1, p1=-1):
            self.calls.append(("remove", seq_id, p0, p1))

        def close(self):
            self.calls.append("close")

    plain = PlainText(Inner())
    # A mark has no text, so no grammar takes it; a piece of a letter is not a letter.
    assert [plain.detokenize([t]) for t in range(6)] == ["", "hello", " world", "", "\ufffd", "x" * 100]
    assert plain.detokenize([1, 2, 3]) == "hello world"
    # A mark written out in text is read as letters, not as the mark.
    assert 3 not in plain.tokenize("hello<|end|> world", add_special=False)
    assert plain.tokenize("hello world") == [0, 1, 2] and plain.tokenize("hello", add_special=False) == [1]
    assert len(plain.tokenize("?" * 500, add_special=False)) == 500  # more than was first made room for
    plain.decode(["e"])
    plain.seq_remove(0)
    plain.close()
    assert Inner.calls == [("decode", ["e"]), ("remove", 0, -1, -1), "close"]
    # A library that is not as this expects is refused, not used by halves.
    for broken in (object(), type("NoVocab", (), {"_lib": Lib(), "_vocab": None})()):
        with pytest.raises(RuntimeError, match="only text"):
            PlainText(broken)


def test_the_best_of_all_is_found_whatever_holds_the_scores() -> None:
    class Array(list):
        def argmax(self):
            return self.index(max(self))

    assert top([0.1, 0.9, 0.9]) == 1 and top(Array([0.1, 0.9, 0.9])) == 1


def test_the_program_says_what_is_wrong_with_how_it_was_started(tmp_path, capsys) -> None:
    assert actors.main([]) == 2 and actors.main(["a", "b"]) == 2 and actors.main(["--describe"]) == 2
    assert "usage" in capsys.readouterr().err
    assert actors.main([str(tmp_path / "none.json")]) == 2
    bad = tmp_path / "bad.json"
    bad.write_text("{}", encoding="utf-8")
    assert actors.main([str(bad)]) == 2 and actors.main(["--describe", str(bad)]) == 2
    assert "missing" in capsys.readouterr().err


def test_an_actor_can_be_described_for_keeping_beside_its_journal(tmp_path, capsys) -> None:
    path = tmp_path / "planner.json"
    text = json.dumps(described())
    path.write_text(text, encoding="utf-8")
    assert actors.main(["--describe", str(path)]) == 0
    facts = json.loads(capsys.readouterr().out)
    assert facts["backend"] == "toy" and facts["seed"] == 5 and "highest score" in facts["choice"]
    assert facts["sends"] == {"to": "worker", "schema": "task/1", "fields": {"text": "str"}}
    # A model in a file is known by what is in the file.
    (tmp_path / "m.gguf").write_bytes(b"weights")
    path.write_text(json.dumps({**described(), "backend": {"kind": "llamacpp", "model": "m.gguf"}}), encoding="utf-8")
    facts = actors.describe(path)
    assert facts["model_sha256"] == hashlib.sha256(b"weights").hexdigest() and facts["n_ctx"] == 4096


def test_a_model_in_a_file_is_asked_of_the_library(tmp_path, monkeypatch) -> None:
    made = {}
    monkeypatch.setattr(
        actors.backends, "llamacpp", lambda model, n_ctx: made.update(model=model, n_ctx=n_ctx) or ToyBackend()
    )
    path = tmp_path / "a.json"
    path.write_text(
        json.dumps({**described(turns=0), "backend": {"kind": "llamacpp", "model": "m.gguf", "n_ctx": 256}}),
        encoding="utf-8",
    )
    monkeypatch.setattr("sys.stdin", Std())
    monkeypatch.setattr("sys.stdout", Std())
    assert actors.main([str(path)]) == 0
    assert made == {"model": str((tmp_path / "m.gguf").resolve()), "n_ctx": 256}
