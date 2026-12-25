"""The language actor: what its passes took, what it does before its first step, and the report it leaves."""

from __future__ import annotations

import ctypes
import json

import pytest

from palimpsests_script.language import actor as actors
from palimpsests_script.language.actor import ConfigError, LanguageActor
from palimpsests_script.language.backend import PlainText
from palimpsests_script.language.grammar import Grammar
from palimpsests_script.language.toy import VOCABULARY, ToyBackend
from palimpsests_script.language.writer import Writer
from test_language import PIECES, WORKER, Inside, Lib, Told, described, run_program, started, whole


def test_every_pass_is_timed_and_fewer_tokens_at_once_are_more_passes() -> None:
    ticks = iter(range(10_000))
    backend = ToyBackend(2)
    writer = Writer(backend, lambda: None, clock=lambda: float(next(ticks)), read_at_once=8)
    said = "hello " * 20
    writer.give(said)
    writer.write(Grammar({"ok": "bool"}), max_tokens=5)
    waiting = len(backend.tokenize(said)) + len(backend.tokenize('{"ok":'))
    # Every token the model was given is in one pass or another, and every pass is in one list.
    assert len(writer.single) + len(writer.several) == backend.passes
    assert len(writer.single) + sum(count for count, _ in writer.several) == writer._held >= waiting
    assert all(1 < count <= 8 for count, _ in writer.several) and len(writer.several) == -(-waiting // 8)
    # Each pass took one tick of this clock.
    assert {took for _, took in writer.several} | set(writer.single) == {1.0}
    # None at once is still one at once.
    assert Writer(backend, lambda: None, read_at_once=0)._at_once == 1
    assert actors._spread([]) == {"count": 0}
    assert actors._spread([0.001, 0.003, 0.002]) == {
        "count": 3,
        "mean_ms": 2.0,
        "p50_ms": 2.0,
        "p95_ms": 3.0,
        "max_ms": 3.0,
    }
    for bad in (0, 4097, "8"):
        with pytest.raises(ConfigError):
            described(read_at_once=bad)
    assert described(read_at_once=4096)["read_at_once"] == 4096


def test_an_actor_reads_as_many_at_once_as_it_was_told_and_says_what_its_passes_took() -> None:
    kernel = started()
    backend = ToyBackend(5)
    ticks = iter(range(100_000))
    planner = LanguageActor(
        Inside(kernel, "planner"), backend, described(read_at_once=4, wait_s=10**4), clock=lambda: float(next(ticks))
    )
    assert planner.turn(None)
    several = planner.passes.several
    assert several and all(count <= 4 for count, _ in several)
    facts = actors.timings(planner)
    assert facts["over_several_tokens"]["tokens"] == sum(count for count, _ in several)
    assert facts["over_several_tokens"]["count"] == len(several)
    assert facts["over_one_token"]["count"] == len(planner.passes.single)
    # From each step let through to the next thing asked: one for every step, the send after the last included.
    assert facts["from_a_step_to_the_next_ask"]["count"] == planner.steps == len(planner.between)
    assert all(took >= 1.0 for took in planner.between)
    # The longest pass is the longest of either kind.
    planner.passes.single.append(50.0)
    assert actors.timings(planner)["longest_pass_ms"] == 50_000.0
    planner.passes.several.append((2, 70.0))
    assert actors.timings(planner)["longest_pass_ms"] == 70_000.0


def test_what_can_be_done_before_the_first_step_is() -> None:
    backend = ToyBackend(5)
    writer = Writer(backend, lambda: None)
    grammar = Grammar({"text": "str", "n": "int", "more": "str"}, 20)
    writer.learn(grammar)
    assert len(writer._pieces) == len(VOCABULARY) and backend.passes == 0
    assert {part for held, part in writer._texts if held is grammar} == {1, 5}
    known = dict(writer._texts)
    writer.give("x")
    assert whole(grammar, writer.write(grammar, max_tokens=6))
    assert writer._texts == known
    # A backend that does not say how many tokens it has is learnt at the first pass, as before.
    quiet = Told(PIECES, ["Done"])
    late = Writer(quiet, lambda: None)
    late.learn(Grammar({"text": "str"}))
    assert not late._pieces
    late.give("x")
    assert late.write(Grammar({"text": "str"}, 40), 5) == '{"text":"Done"}'


def test_an_actor_leaves_a_report_of_how_it_ended(tmp_path, monkeypatch) -> None:
    path = tmp_path / "a.json"
    waiting = {**described(**WORKER), "wait_s": 0, "report": "said.json"}
    path.write_text(json.dumps(waiting), encoding="utf-8")
    report = tmp_path / "said.json"

    def said() -> dict:
        return json.loads(report.read_text(encoding="utf-8"))

    # It did what it was told: one task answered.
    message = {"from": "planner", "schema": "task/1", "body": {"text": "go"}}
    answers = [{"id": 1, "r": "ok", "v": message}, *({"id": n, "r": "ok", "v": None} for n in range(2, 60))]
    assert run_program(path, monkeypatch, *answers) == 0
    passes = said()["passes"]
    assert said()["ended"] == 0 and said()["why"] is None and said()["unanswered"] == 0
    assert said()["steps"] == passes["over_one_token"]["count"] + passes["over_several_tokens"]["count"] > 0
    assert passes["from_a_step_to_the_next_ask"]["count"] == said()["steps"]
    # What an actor reads at once unless told is its own, and not what a writer does unless told.
    assert said()["read_at_once"] == actors.READ_AT_ONCE == 8 and said()["model_loaded_s"] >= 0
    # What it waited for did not come, and the kernel answered what it should not.
    assert run_program(path, monkeypatch, {"id": 1, "r": "ok", "v": None}) == 3
    assert said()["why"] == "no message came"
    assert run_program(path, monkeypatch, {"id": 1, "r": "error"}) == 1
    assert said()["ended"] == 1
    # The run ended around it: that is said, and is no failure.
    assert run_program(path, monkeypatch, {"id": 1, "r": "latched"}) == 0
    assert "stopped" in said()["why"]
    # A message it could write no reply to: counted, and the reason kept.
    path.write_text(json.dumps({**waiting, "system": "hello " * 5000}), encoding="utf-8")
    assert run_program(path, monkeypatch, {"id": 1, "r": "ok", "v": message}) == 4
    assert said()["ended"] == 4 and said()["unanswered"] == 1 and said()["why"].startswith("ContextFull")
    path.write_text(json.dumps(waiting), encoding="utf-8")

    # Whatever the model's library raises in the middle is said too, and the model is still let go of.
    closed = []

    class Broken(ToyBackend):
        def decode(self, entries):
            raise MemoryError("no room")

        def close(self):
            closed.append(1)
            raise RuntimeError("and cannot be closed")

    monkeypatch.setattr(actors, "make_backend", lambda config: Broken())
    assert run_program(path, monkeypatch, {"id": 1, "r": "ok", "v": message}, {"id": 2, "r": "ok", "v": None}) == 1
    assert said()["why"] == "MemoryError: no room" and closed == [1]

    # A model that cannot be had, for whatever reason its library gives.
    for error in (RuntimeError("no such model"), ImportError("no llama_cpp"), AttributeError("another version")):

        def none(config, error=error):
            raise error

        monkeypatch.setattr(actors, "make_backend", none)
        assert run_program(path, monkeypatch) == 2
        assert said() == {"ended": 2, "why": f"{type(error).__name__}: {error}"}
    monkeypatch.undo()
    # A report that cannot be written is not a failure of the actor's.
    path.write_text(json.dumps({**waiting, "report": "none/said.json"}), encoding="utf-8")
    assert run_program(path, monkeypatch, {"id": 1, "r": "latched"}) == 0
    # One that would be written over what the actor is made from is refused, and nothing is written.
    before = json.dumps({**waiting, "report": "a.json"})
    path.write_text(before, encoding="utf-8")
    assert run_program(path, monkeypatch, {"id": 1, "r": "latched"}) == 2
    assert path.read_text(encoding="utf-8") == before
    for name in ("", "a\x00b", "\ud800"):
        with pytest.raises(ConfigError, match="report"):
            described(report=name)
    assert actors.describe(path)["read_at_once"] == 8


def test_how_many_tokens_a_model_has_is_asked_of_its_library_where_it_can_be() -> None:
    class Counting(Lib):
        def llama_n_vocab(self, vocab) -> int:
            assert vocab == "vocab"
            return len(self.pieces)

        def llama_vocab_get_attr(self, vocab, token) -> int:
            return 8 if token in self.marks else 4

    def inner(lib):
        return type("Inner", (), {"_lib": lib, "_vocab": "vocab"})()

    assert PlainText(inner(Counting())).n_tokens() == 6
    # One that says how many there are and not what each is, is not used by halves.
    with pytest.raises(RuntimeError, match="what a token is"):
        PlainText(inner(type("NoAttr", (Lib,), {"llama_n_vocab": lambda self, vocab: 6})()))
    # A library without the call is learnt at the first pass instead.
    assert not hasattr(PlainText(inner(Lib())), "n_tokens")
    writer = Writer(PlainText(inner(Counting())), lambda: None)
    writer.learn(Grammar({"text": "str"}))
    assert writer._pieces == ["", "hello", " world", "", "\ufffd", "x" * 100]


def test_an_actor_told_of_several_sends_to_them_in_turn() -> None:
    kernel = started()
    channel = Inside(kernel, "planner")
    sent: list[str] = []
    call = channel.call

    def noting(op: str, **fields):
        if op == "send":
            sent.append(fields["to"])
        return call(op, **fields)

    channel.call = noting
    # The planner may send to the worker and to nobody else: what goes to the other is refused.
    planner = LanguageActor(channel, ToyBackend(5), described(to=["worker", "planner"], turns=3))
    assert "[write to worker, task/1]" in planner.prompt(None)
    assert [planner.turn(None) for _ in range(3)] == [True, False, True]
    assert sent == ["worker", "planner", "worker"]
    assert "[write to planner, task/1]" in planner.prompt(None)
    # A reply that could not be written is still that one's turn gone.
    crowded = described(to=["worker", "planner"], system="hello " * 5000)
    small = LanguageActor(Inside(kernel, "planner"), ToyBackend(5), crowded)
    assert not small.turn(None) and small.unanswered == 1 and small.to() == "planner"
    # One alone is as before, a list of one is the same, and what a description sends is said as given.
    alone = LanguageActor(Inside(kernel, "planner"), ToyBackend(5), described(to=["worker"]))
    assert alone.to() == "worker" and "[reply to worker, task/1]" in alone.prompt(None)
    for bad in ([], [""], ["worker", 3], ["a"] * 65, ""):
        with pytest.raises(ConfigError):
            described(to=bad)
    assert described(to=["a"] * 64)["to"] == ["a"] * 64


class Added(Lib):
    """A vocabulary whose maker added tokens: llama.cpp reads their written forms as the tokens, whatever it is told."""

    pieces = (
        *Lib.pieces,
        b"<|turn|>",
        b"<|turn|>sys",
        b"|>",
        "ї".encode(),
        b"<",
        b"t",
        b"u",
        b"r",
        b"n",
        b"|",
        b">",
        b"s",
        b"y",
    )
    added = (6, 7, 8, 9)

    def llama_n_vocab(self, vocab) -> int:
        return len(self.pieces)

    def llama_vocab_get_attr(self, vocab, token) -> int:
        return 16 if token in self.added else 8 if token in self.marks else 4

    def llama_tokenize(self, vocab, raw, length, tokens, size, add_special, parse_special) -> int:
        assert parse_special is False
        found = [0] if add_special else []
        text = bytes(raw[:length])
        while text:
            # The longest added token first, as llama.cpp takes them; then the plain pieces.
            order = sorted(self.added, key=lambda t: -len(self.pieces[t])) + [
                t for t in range(len(self.pieces)) if t not in self.marks and t not in self.added
            ]
            token = next((t for t in order if text.startswith(self.pieces[t])), None)
            found.append(1 if token is None else token)
            text = text[len(self.pieces[token]) if token is not None else 1 :]
        if len(found) > size:
            return -len(found)
        for at, token in enumerate(found):
            tokens[at] = token
        return len(found)

    def llama_token_to_piece(self, vocab, token, piece, size, lstrip, special) -> int:
        text = b"" if token in self.marks and not special else self.pieces[token]
        if len(text) > size:
            return -len(text)
        piece[: len(text)] = text
        return len(text)


def test_a_token_a_models_maker_added_is_a_mark_and_its_written_form_is_letters() -> None:
    lib = Added()
    plain = PlainText(type("Inner", (), {"_lib": lib, "_vocab": "vocab"})())
    tokens = lambda text: plain.tokenize(text, add_special=False)  # noqa: E731
    # Read by the library as it stands, the written form is the token.
    raw = (ctypes.c_int32 * 8)()
    assert lib.llama_tokenize("vocab", b"<|turn|>", 8, raw, 8, False, False) == 1 and raw[0] == 6
    # Read here, it is its letters: no added token of more than one character comes out of any text.
    for text in ["<|turn|>", "hello<|turn|> world", "<|turn|>sys", "<|turn|><|turn|>", "<|turn|", "a|>b", "<|tur|>n|>"]:
        read = tokens(text)
        assert not {6, 7, 8} & set(read), text
        # And nothing of the text is lost in the cutting.
        assert plain.detokenize(read) == text.replace("a", "hello").replace("b", "hello") or "a" not in text, text
    assert plain.detokenize(tokens("<|turn|>sys")) == "<|turn|>sys"
    assert tokens("hello world") == [1, 2] and plain.tokenize("hello") == [0, 1]
    # Such a token has no text, so no grammar takes it; one of a single character is that character.
    assert [plain.detokenize([t]) for t in (6, 7, 8)] == ["", "", ""]
    assert plain.detokenize([9]) == "ї" and tokens("ї") == [9]
    # The first piece alone begins as the model's texts begin.
    assert plain.tokenize("<|turn|>")[0] == 0 and plain.tokenize("<|turn|>").count(0) == 1
    # A vocabulary with no such token is read in one piece, as before.
    none = type("None", (Added,), {"added": ()})()
    assert PlainText(type("Inner", (), {"_lib": none, "_vocab": "vocab"})())._inside is None
