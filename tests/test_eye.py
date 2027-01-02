"""The actor that looks, and what any actor does with the kernel."""

from __future__ import annotations

import io
import json
import sys
from pathlib import Path

import pytest

from palimpsests_script.adapter import Actor, ConfigError, Ended, GaveUp, Gone, Unread
from palimpsests_script.eye import sight as sights
from palimpsests_script.eye.actor import EyeActor, clean, main, read_config
from palimpsests_script.eye.sight import Toy, make_sight, ppm_pixels
from test_language_files import Kernel, digest_of

RED = b"P6\n2 1\n255\n" + bytes([250, 5, 5]) * 2


def described(**changes) -> dict:
    config = {
        "backend": {"kind": "toy"},
        "system": "You are the eye.",
        "to": "writer",
        "schema": "seen/1",
        "max_tokens": 40,
        "max_text": 300,
        "wait_s": 0,
    }
    config.update(changes)
    return read_config(json.dumps({key: value for key, value in config.items() if value is not None}))


def box(tmp_path: Path, *things: bytes) -> list[str]:
    """A place for an actor's things, with these in it. Their digests."""
    (tmp_path / "in").mkdir(exist_ok=True)
    (tmp_path / "out").mkdir(exist_ok=True)
    for thing in things:
        (tmp_path / "in" / digest_of(thing)).write_bytes(thing)
    return [digest_of(thing) for thing in things]


def handed(digest: object, **more) -> dict:
    return {"from": "@in", "schema": "picture/1", "body": {"file": digest, **more}}


def eye(tmp_path: Path, kernel, config: dict, sight=None) -> EyeActor:
    inbox, outbox = tmp_path / "in", tmp_path / "out"
    return EyeActor(kernel, sight or Toy(), config, inbox=inbox, outbox=outbox, sleep=lambda _: None)


class Says:
    """A sight that says what it was told to, and keeps what it was shown."""

    def __init__(self, *pieces: str, fails: BaseException | None = None) -> None:
        self.pieces, self.fails, self.shown = pieces, fails, []

    def describe(self, image, system, asks, max_tokens):
        self.shown.append((image, system, asks, max_tokens))
        yield from self.pieces
        if self.fails is not None:
            raise self.fails

    def close(self) -> None:
        return None


# ---- the description ------------------------------------------------------------------


def test_a_description_is_checked_and_what_it_leaves_out_is_filled_in() -> None:
    config = described()
    assert (config["asks"], config["thing"], config["field"]) == ("What is in this picture?", "file", "text")
    assert (config["turns"], config["then_hears"], config["carries"]) == (1, 0, [])
    assert config["max_image_bytes"] == 4 << 20
    model = described(backend={"kind": "llamacpp", "model": "m.gguf", "mmproj": "p.gguf"})["backend"]
    assert model == {"kind": "llamacpp", "model": "m.gguf", "mmproj": "p.gguf", "n_ctx": 4096, "gpu": False, "seed": 0}


@pytest.mark.parametrize(
    ("change", "why"),
    [
        ({"odd": 1}, "unknown key 'odd'"),
        ({"turns": "1"}, "'turns' is not of the kind"),
        ({"turns": True}, "'turns' is not of the kind"),
        ({"to": None}, "'to' is missing"),
        ({"to": ""}, "'to' is empty"),
        ({"asks": ""}, "'asks' is empty"),
        ({"backend": {"kind": "toy", "seed": 1}}, '"backend" is'),
        ({"backend": {"kind": "other"}}, '"backend" is'),
        ({"backend": {"kind": "llamacpp", "model": "m.gguf"}}, "'mmproj' file"),
        ({"backend": {"kind": "llamacpp", "model": "", "mmproj": "p"}}, "'model' file"),
        ({"backend": {"kind": "llamacpp", "model": "m", "mmproj": "p", "n_ctx": 0}}, '"n_ctx"'),
        ({"backend": {"kind": "llamacpp", "model": "m", "mmproj": "p", "seed": -1}}, '"seed"'),
        ({"backend": {"kind": "llamacpp", "model": "m", "mmproj": "p", "gpu": 1}}, '"gpu"'),
        ({"carries": ["a", "a"]}, '"carries"'),
        ({"carries": ["text"]}, '"carries"'),
        ({"carries": [1]}, '"carries"'),
        ({"carries": [str(n) for n in range(17)]}, '"carries"'),
        ({"turns": -1}, '"turns"'),
        ({"max_tokens": 0}, '"max_tokens"'),
        ({"then_hears": -1}, '"then_hears"'),
        ({"max_text": 0}, '"max_text"'),
        ({"wait_s": 86_401}, '"wait_s"'),
        ({"max_image_bytes": 63}, '"max_image_bytes"'),
        ({"max_image_bytes": (1 << 28) + 1}, '"max_image_bytes"'),
        ({"report": ""}, '"report"'),
        ({"report": "a\x00b"}, '"report"'),
        ({"writes_out": {"name": "a.md"}}, '"writes_out" is'),
        ({"writes_out": {"name": "a.md", "type": "markdown"}}, '"writes_out" is'),
        ({"writes_out": {"name": "../a.md", "type": "text/markdown"}}, '"writes_out": "name"'),
        ({"max_text": 1_000_000}, "longer than the kernel takes"),
    ],
)
def test_a_description_that_is_not_one_is_refused(change: dict, why: str) -> None:
    with pytest.raises(ConfigError, match=why):
        described(**change)


def test_a_description_is_json_a_table_and_says_nothing_twice() -> None:
    for text, why in [("{", "not JSON"), ("[]", "is a table"), ('{"to": "a", "to": "b"}', "there twice")]:
        with pytest.raises(ConfigError, match=why):
            read_config(text)
    # What it is told to be can be nothing; what it asks cannot, and is the first thing said to be empty.
    assert described(system="")["system"] == ""
    with pytest.raises(ConfigError, match="'asks' is empty"):
        described(asks="", to="")
    with pytest.raises(ConfigError, match="unknown key 'silence'"):
        described(silence="x")
    # The bounds themselves are taken.
    described(
        max_image_bytes=64,
        turns=0,
        max_tokens=100_000,
        wait_s=86_400,
        carries=[str(n) for n in range(16)],
        max_text=1000,
    )


# ---- what looks -----------------------------------------------------------------------


def test_the_toy_model_says_how_large_a_picture_is_and_what_colour() -> None:
    said = "".join(Toy().describe(RED, "", "", 100))
    assert said.startswith("A picture 2 pixels wide and 1 high. On the whole it is red (red 250, green 5, blue 5).")
    assert "toy model" in said
    # No more pieces than it was let say, and the pieces are the text.
    assert len(list(Toy().describe(RED, "", "", 3))) == 3
    assert "cannot look at" in "".join(Toy().describe(b"\x89PNG\r\n\x1a\nxx", "", "", 100))
    # A large picture is looked at evenly, not only at where it begins.
    half = b"P6\n100 100\n255\n" + bytes([0, 0, 0]) * 5000 + bytes([255, 255, 255]) * 5000
    assert "On the whole it is grey" in "".join(Toy().describe(half, "", "", 100))


@pytest.mark.parametrize(
    "spoilt",
    [
        b"P5\n2 1\n255\n" + bytes(6),
        b"P6\n2 1\n65535\n" + bytes(6),
        b"P6\n2 1\n255\n" + bytes(5),
        b"P6\n2 1\n255\n" + bytes(7),
        b"P6\n0 1\n255\n",
        b"P6\n2\n255\n" + bytes(6),
        b"P6\n-2 1\n255\n" + bytes(6),
        b"P6\n2 1 1\n255\n" + bytes(6),
        b"P6\n1234567 1\n255\n",
        b"P6 2 1 255 " + bytes(6),
        b"P6\n02 1\n255\n" + bytes(6),
        b"P6\n2  1\n255\n" + bytes(6),
        b"P6\n# said\n2 1\n255\n" + bytes(6),
        b"P6\r\n2 1\n255\n" + bytes(6),
        b"",
    ],
)
def test_a_ppm_picture_that_is_not_as_one_is_written_here_is_not_read(spoilt: bytes) -> None:
    with pytest.raises(ValueError, match="PPM"):
        ppm_pixels(spoilt)


def test_a_model_that_takes_pictures_is_given_the_picture_as_bytes(monkeypatch) -> None:
    made: dict = {}

    class Handler:
        def __init__(self, **how) -> None:
            made["handler"] = how

    class Llama:
        def __init__(self, **how) -> None:
            made["model"] = how

        def create_chat_completion(self, **asked):
            made["asked"] = asked
            yield {"choices": [{"delta": {"role": "assistant"}}]}
            yield {"choices": [{"delta": {"content": "A red "}}]}
            yield {"choices": [{"delta": {"content": ""}}]}
            yield {"choices": []}
            yield {"choices": [{"delta": {"content": "square."}, "finish_reason": "stop"}]}

        def close(self) -> None:
            made["closed"] = True

    module = type(sys)("llama_cpp")
    module.Llama = Llama
    formats = type(sys)("llama_cpp.llama_chat_format")
    formats.MTMDChatHandler = Handler
    monkeypatch.setitem(sys.modules, "llama_cpp", module)
    monkeypatch.setitem(sys.modules, "llama_cpp.llama_chat_format", formats)
    backend = described(backend={"kind": "llamacpp", "model": "/m.gguf", "mmproj": "/p.gguf", "seed": 7})["backend"]
    sight = make_sight(backend)
    assert made["handler"] == {"clip_model_path": "/p.gguf", "verbose": False, "use_gpu": False}
    assert made["model"]["model_path"] == "/m.gguf" and made["model"]["chat_handler"].__class__ is Handler
    assert (made["model"]["n_ctx"], made["model"]["n_gpu_layers"], made["model"]["seed"]) == (4096, 0, 7)
    assert list(sight.describe(RED, "be an eye", "what is it?", 9)) == ["A red ", "square."]
    asked = made["asked"]
    assert (asked["max_tokens"], asked["temperature"], asked["stream"]) == (9, 0.0, True)
    system, user = asked["messages"]
    assert system == {"role": "system", "content": "be an eye"}
    picture, question = user["content"]
    assert question == {"type": "text", "text": "what is it?"}
    import base64

    kind, _, data = picture["image_url"]["url"].partition(";base64,")
    assert kind == "data:image/x-portable-pixmap" and base64.b64decode(data) == RED
    # What is not a PPM picture, whole, is not given to the model's library at all: not another
    # kind of picture, not one cut short, not one with more after it.
    del made["asked"]
    for other in (b"\x89PNG\r\n\x1a\nrest", b"GIF89a", RED[:-1], RED + b"x", b"P6 garbage"):
        with pytest.raises(ValueError, match="PPM"):
            list(sight.describe(other, "s", "a", 1))
    assert "asked" not in made
    sight.close()
    assert made["closed"]
    # On a graphics card, all of it is.
    make_sight({**backend, "gpu": True})
    assert made["handler"]["use_gpu"] is True and made["model"]["n_gpu_layers"] == -1


def test_without_the_models_library_it_says_what_is_missing(monkeypatch) -> None:
    monkeypatch.setitem(sys.modules, "llama_cpp", None)
    with pytest.raises(ConfigError, match="llama-cpp-python"):
        sights.LlamaCpp("m", "p", 1, False, 0)


# ---- the actor ------------------------------------------------------------------------


def test_it_says_what_is_in_the_picture_it_is_handed(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    kernel = Kernel(tmp_path, [handed(digest, name="red.png")])
    sight = Says("A red", " square.")
    actor = eye(tmp_path, kernel, described(system="Be the eye.", asks="What?", carries=["name", "absent"]), sight)
    actor.run()
    assert kernel.asked == [
        ("recv", {}),
        ("send", {"to": "writer", "schema": "seen/1", "body": {"text": "A red square.", "name": "red.png"}}),
    ]
    assert sight.shown == [(RED, "Be the eye.", "What?", 40)]
    # Asked before it looked, and after each piece whether it may go on to the next.
    assert (actor.steps, actor.looked, actor.unanswered, actor.refused) == (3, 1, 0, 0)
    assert actor.looks[0]["pieces"] == 2 and len(actor.between) == 3


def test_what_it_said_can_leave_the_run_as_a_file(tmp_path: Path) -> None:
    first, second = box(tmp_path, RED, RED + b"")
    out = {"name": "seen-{n}.md", "type": "text/markdown"}
    kernel = Kernel(tmp_path, [handed(first), handed(second)])
    actor = eye(tmp_path, kernel, described(turns=2, writes_out=out), Says("Red."))
    actor.run()
    assert kernel.ops() == ["recv", "send", "put", "file_out", "recv", "send", "put", "file_out"]
    assert [fields["name"] for op, fields in kernel.asked if op == "put"] == ["seen-1.md", "seen-2.md"]
    assert kernel.asked[2] == ("put", {"name": "seen-1.md", "type": "text/markdown"})
    assert kernel.asked[3] == ("file_out", {"name": "seen-1.md", "digest": digest_of(b"Red.")})
    assert (actor.written_out, actor.held_out, actor.not_written_out) == (2, 0, 0)
    assert list((tmp_path / "out").iterdir()) == []
    # Held for a person to let out, and refused, are counted as what they are.
    held = Kernel(tmp_path, [handed(first)], answers={"file_out": {"r": "ok", "v": {"held": 4}}})
    actor = eye(tmp_path, held, described(writes_out=out), Says("Red."))
    actor.run()
    assert (actor.written_out, actor.held_out, actor.not_written_out) == (0, 1, 0)
    refused = Kernel(tmp_path, [handed(first)], refuse=["file_out"])
    actor = eye(tmp_path, refused, described(writes_out=out), Says("Red."))
    actor.run()
    assert (actor.written_out, actor.held_out, actor.not_written_out) == (0, 0, 1)
    # A file is numbered by what was sent, not by what was handed over.
    kernel = Kernel(tmp_path, [handed(first)])
    actor = eye(tmp_path, kernel, described(turns=1, writes_out=out), Says("Red."))
    actor.run()
    assert [fields["name"] for op, fields in kernel.asked if op == "put"] == ["seen-1.md"]
    # What the kernel would not send is not written out either.
    unsent = Kernel(tmp_path, [handed(first)], refuse=["send"])
    actor = eye(tmp_path, unsent, described(writes_out=out), Says("Red."))
    actor.run()
    assert actor.refused == 1 and unsent.ops() == ["recv", "send"]


@pytest.mark.parametrize(
    ("body", "why"),
    [
        ({"file": None}, "does not name a thing"),
        ({"file": "abc"}, "does not name a thing"),
        ({"other": "x"}, "does not name a thing"),
        ({"file": "0" * 64}, "could not be read"),
    ],
)
def test_a_message_that_names_no_picture_is_not_answered_and_the_model_is_not_asked(tmp_path, body, why) -> None:
    box(tmp_path)
    kernel = Kernel(tmp_path, [{"from": "@in", "schema": "picture/1", "body": body}])
    sight = Says("never")
    actor = eye(tmp_path, kernel, described(), sight)
    actor.run()
    assert kernel.ops() == ["recv"] and not sight.shown and actor.steps == 0
    assert actor.unanswered == 1 and why in actor.last_unanswered


def test_what_is_not_a_picture_as_the_converter_writes_one_is_not_shown_to_the_model(tmp_path: Path) -> None:
    # Another kind of picture, a PPM cut short, one with more after it, one of sixteen bits, and one too large.
    others = [b"\xff\xd8\xff as it came", b"\x89PNG\r\n\x1a\n", RED[:-1], RED + b"x"]
    others += [b"P6\n1 1\n65535\n" + bytes(6), b"P6 garbage"]
    for other in others:
        (digest,) = box(tmp_path, other)
        sight = Says("never")
        kernel = Kernel(tmp_path, [handed(digest)])
        actor = eye(tmp_path, kernel, described(), sight)
        actor.run()
        assert not sight.shown and kernel.ops() == ["recv"] and actor.unanswered == 1 and actor.steps == 0, other
        assert "a PPM file" in actor.last_unanswered
    large = b"P6\n7 5\n255\n" + bytes(105)
    (digest,) = box(tmp_path, large)
    actor = eye(tmp_path, Kernel(tmp_path, [handed(digest)]), described(max_image_bytes=len(large) - 1), Says("x"))
    actor.run()
    assert f"more than {len(large) - 1} bytes" in actor.last_unanswered
    # As many bytes as it may read are read.
    actor = eye(tmp_path, Kernel(tmp_path, [handed(digest)]), described(max_image_bytes=len(large)), Says("x"))
    actor.run()
    assert actor.unanswered == 0 and actor.looked == 1


def test_a_model_that_fails_or_says_nothing_leaves_the_picture_unanswered(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    caption = {"from": "writer", "schema": "caption/1", "body": {"text": "x"}}
    for sight, why in [
        # Why, in the library's words, written as text is: the report is where a person finds it.
        (Says("half", fails=RuntimeError("its own\x1b words")), "(RuntimeError: its own\\u001b words)"),
        (Says("half", fails=ValueError("x" * 900)), "(ValueError: " + "x" * 500 + ")"),
        (Says(), "said nothing"),
        (Says(" \n", "\x00"), "said nothing"),
    ]:
        kernel = Kernel(tmp_path, [handed(digest), handed(digest), caption])
        actor = eye(tmp_path, kernel, described(turns=2, then_hears=1, wait_s=3600), sight)
        actor.run()
        # Nothing is waited for in answer to what was not sent: no second picture, and no last word.
        assert kernel.ops() == ["recv"] and actor.unanswered == 1 and actor.looked == 1
        assert why in actor.last_unanswered


def test_what_the_model_was_saying_is_let_go_of_when_no_more_is_taken(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    closed = []

    class Long:
        def describe(self, image, system, asks, max_tokens):
            try:
                while True:
                    yield "word "
            finally:
                closed.append(True)

    kernel = Kernel(tmp_path, [handed(digest)])
    actor = eye(tmp_path, kernel, described(max_tokens=3), Long())
    actor.run()
    assert closed == [True] and kernel.asked[1][1]["body"] == {"text": "word word word"}


def test_what_letting_go_of_the_model_comes_to_changes_nothing(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)

    class Ill:
        """What is said, piece by piece, by something that fails when it is let go of."""

        def __init__(self) -> None:
            self.pieces = iter(["Red", "."])

        def __iter__(self):
            return self

        def __next__(self) -> str:
            return next(self.pieces)

        def close(self) -> None:
            raise RuntimeError("could not be let go of")

    class Sight:
        def describe(self, image, system, asks, max_tokens):
            return Ill()

    kernel = Kernel(tmp_path, [handed(digest)])
    actor = eye(tmp_path, kernel, described(), Sight())
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "Red."} and actor.unanswered == 0

    # Nor does it hide a stop.
    class Stopped(Kernel):
        def call(self, op, **fields):
            return {"r": "latched"} if op == "step" and self.asked else super().call(op, **fields)

    with pytest.raises(Gone):
        eye(tmp_path, Stopped(tmp_path, [handed(digest)]), described(), Sight()).run()

    # What only gives its pieces and has nothing to be let go of is taken as it is.
    class Bare:
        def describe(self, image, system, asks, max_tokens):
            return iter(["Blue."])

    kernel = Kernel(tmp_path, [handed(digest)])
    eye(tmp_path, kernel, described(), Bare()).run()
    assert kernel.asked[1][1]["body"] == {"text": "Blue."}


def test_a_picture_it_could_say_nothing_of_is_its_last(tmp_path: Path) -> None:
    good, bad = box(tmp_path, RED, b"not a picture")
    kernel = Kernel(tmp_path, [handed(good), handed(bad), handed(good)])
    actor = eye(tmp_path, kernel, described(turns=3, then_hears=1), Says("Red."))
    actor.run()
    assert kernel.ops() == ["recv", "send", "recv"] and actor.unanswered == 1


def test_what_is_held_for_a_person_is_not_sent_and_not_written_out(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    out = {"name": "seen-{n}.md", "type": "text/markdown"}
    kernel = Kernel(tmp_path, [handed(digest), handed(digest)], answers={"send": {"r": "ok", "v": {"held": 3}}})
    actor = eye(tmp_path, kernel, described(turns=2, writes_out=out), Says("Red."))
    actor.run()
    assert kernel.ops() == ["recv", "send", "recv", "send"]
    assert (actor.held, actor.refused, actor.written_out) == (2, 0, 0)


def test_it_says_no_more_than_it_may(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    kernel = Kernel(tmp_path, [handed(digest)])
    actor = eye(tmp_path, kernel, described(max_tokens=3), Says("a", "b", "c", "d", "e"))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "abc"} and actor.steps == 3
    kernel = Kernel(tmp_path, [handed(digest)])
    actor = eye(tmp_path, kernel, described(max_text=5), Says("abc", "def", "ghi"))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "abcde"} and actor.steps == 2
    # What is carried is text, and no longer than what it may write.
    kernel = Kernel(tmp_path, [handed(digest, name="n" * 6, size=3)])
    actor = eye(tmp_path, kernel, described(max_text=5, carries=["name", "size"]), Says("ok"))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "ok"}
    # And is sent as text is sent here: what is not seen as itself is a blank.
    kernel = Kernel(tmp_path, [handed(digest, name="a\x00b\u202ec")])
    actor = eye(tmp_path, kernel, described(carries=["name"]), Says("ok"))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "ok", "name": "a bc"}


def test_what_a_model_said_is_sent_as_text() -> None:
    assert clean("  a\x00b\x1b[0m\nc\td \ud800 ", 100) == "a b [0m\nc\td"
    # A letter printed as a blank is one; what turns a line round or chooses what is not seen is taken out.
    assert clean("a\u3164b\u202ec\ufe0fd\u200be\U000e0041f", 100) == "a bcdef"
    # Any script, with its own marks and signs, and what a model writes of its own.
    for kept in [
        "`code` and a \\ and é, я, 字",
        "你好，世界！",
        "هل هذا؟ نعم،",
        "यह है।",
        "שלום־עולם",
        "™ ✓ ℃ 🙂",
        "e\u0301",
    ]:
        assert clean(kept, 100) == kept
    # No letter there is fails it.
    assert clean("".join(map(chr, range(0x3000))) + "\udfff", 10**6)
    assert clean("abcdef", 3) == "abc" and clean("ab   cd", 3) == "ab"


def test_a_stop_is_heard_between_two_pieces(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)

    class Stops(Kernel):
        steps = 0

        def call(self, op, **fields):
            if op == "step":
                self.steps += 1
                if self.steps == 3:
                    return {"r": "latched"}
            return super().call(op, **fields)

    kernel = Stops(tmp_path, [handed(digest)])
    actor = eye(tmp_path, kernel, described(), Says("one", " two", " three", " four"))
    with pytest.raises(Gone):
        actor.run()
    # It said nothing of what it had begun.
    assert kernel.ops() == ["recv"] and actor.steps == 2


def test_it_stays_to_hear_what_is_said_to_it_and_answers_none_of_it(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    caption = {"from": "writer", "schema": "caption/1", "body": {"text": "x"}}
    outside = {"from": "@in", "schema": "picture/1", "body": {"file": digest}}
    kernel = Kernel(tmp_path, [handed(digest), outside, caption])
    sight = Says("Red.")
    actor = eye(tmp_path, kernel, described(then_hears=1), sight)
    actor.run()
    # What came from outside meanwhile is taken, is nobody's word, and is not looked at.
    assert kernel.ops() == ["recv", "send", "recv", "recv"] and len(sight.shown) == 1
    with pytest.raises(GaveUp):
        eye(tmp_path, Kernel(tmp_path, [handed(digest)]), described(then_hears=1), Says("Red.")).run()


# ---- what any actor does with the kernel ----------------------------------------------


class Answers:
    """A kernel that answers each call with the next of what it was given."""

    def __init__(self, *answers: dict) -> None:
        self.answers, self.asked = list(answers), []

    def call(self, op: str, **fields):
        self.asked.append(op)
        return self.answers.pop(0)


class Clock:
    def __init__(self) -> None:
        self.now, self.slept = 0.0, 0

    def __call__(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.slept += 1
        self.now += seconds


def actor_with(kernel, wait_s: float = 1.0) -> tuple[Actor, Clock]:
    clock = Clock()
    return Actor(kernel, wait_s, clock=clock, sleep=clock.sleep), clock


def test_a_pause_is_waited_out_and_not_for_ever() -> None:
    paused, ok = {"r": "not_running"}, {"r": "ok", "v": 5}
    actor, clock = actor_with(Answers(paused, paused, ok))
    assert actor.ask("step") == 5 and clock.slept == 2
    actor, clock = actor_with(Answers(*[paused] * 100), wait_s=1.0)
    with pytest.raises(GaveUp, match="step: paused"):
        actor.ask("step")
    assert clock.now >= 1.0 and len(actor._channel.answers) > 0


def test_what_the_kernel_answers_is_what_the_actor_is_told() -> None:
    for op in ("send", "put", "file_out", "search"):
        with pytest.raises(PermissionError):
            actor_with(Answers({"r": "denied"}))[0].ask(op)
    # What cannot be refused by the policy and is refused is the kernel answering what it should not.
    with pytest.raises(Ended, match="recv: denied"):
        actor_with(Answers({"r": "denied"}))[0].ask("recv")
    with pytest.raises(Gone, match="everything has been stopped"):
        actor_with(Answers({"r": "latched"}))[0].ask("step")
    with pytest.raises(Ended, match="step: error"):
        actor_with(Answers({"r": "error"}))[0].ask("step")
    actor, _ = actor_with(Answers({"r": "ok", "v": None}, {"r": "denied"}, {"r": "ok", "v": {"held": 2}}))
    assert [actor.send("a", "s/1", {}) for _ in range(3)] == ["sent", "refused", "held"]


def test_how_long_a_stop_would_have_waited_is_kept() -> None:
    ok = {"r": "ok", "v": None}
    actor, clock = actor_with(Answers(ok, ok, ok))
    actor.may_go_on()
    clock.now += 2.5
    actor.may_go_on()
    clock.now += 0.5
    actor.ask("recv")
    assert actor.steps == 2 and actor.between == [2.5, 0.5]


def test_a_message_is_waited_for_and_is_a_message() -> None:
    nothing, message = {"r": "ok", "v": None}, {"from": "a", "schema": "s/1", "body": {}}
    actor, clock = actor_with(Answers(nothing, nothing, {"r": "ok", "v": message}))
    assert actor.receive() == message and clock.slept == 2
    with pytest.raises(GaveUp, match="no message came"):
        actor_with(Answers(*[nothing] * 100))[0].receive()
    for odd in ("text", {"from": "a", "body": {}}):
        with pytest.raises(Ended, match="not a message"):
            actor_with(Answers({"r": "ok", "v": odd}))[0].receive()


def test_a_thing_is_read_whole_or_not_at_all(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, b"12345")
    actor = Actor(Answers(), 0, inbox=tmp_path / "in")
    assert actor.thing(digest, 5) == b"12345"
    with pytest.raises(Unread, match="more than 4 bytes"):
        actor.thing(digest, 4)
    with pytest.raises(Unread, match="does not name a thing"):
        actor.thing("../" + digest, 5)
    with pytest.raises(Unread, match="not told where"):
        Actor(Answers(), 0).thing(digest, 5)


def test_bytes_leave_the_run_as_a_file_or_it_is_said_why_not(tmp_path: Path) -> None:
    box(tmp_path)
    kept, left = {"r": "ok", "v": {"digest": "d" * 64}}, {"r": "ok", "v": {"as": "a.md"}}
    out = tmp_path / "out"
    assert Actor(Answers(kept, left), 0, outbox=out).leave("a.md", "text/markdown", b"x") == "written"
    assert Actor(Answers(kept, {"r": "ok", "v": {"held": 1}}), 0, outbox=out).leave("a.md", "t/m", b"x") == "held"
    assert Actor(Answers({"r": "denied"}), 0, outbox=out).leave("a.md", "t/m", b"x") == "refused"
    assert Actor(Answers(kept, {"r": "denied"}), 0, outbox=out).leave("a.md", "t/m", b"x") == "refused"
    # Nothing is left lying where the kernel takes files from.
    assert list(out.iterdir()) == []
    # Nowhere to put it, or it cannot be put there: the kernel is not asked.
    nobody = Answers()
    assert Actor(nobody, 0).leave("a.md", "t/m", b"x") == "refused"
    assert Actor(nobody, 0, outbox=tmp_path / "none").leave("a.md", "t/m", b"x") == "refused" and not nobody.asked
    for odd in ({"r": "ok", "v": {}}, {"r": "ok", "v": None}):
        with pytest.raises(Ended, match="put: the kernel's answer"):
            Actor(Answers(odd), 0, outbox=out).leave("a.md", "t/m", b"x")
    for odd in ({"r": "ok", "v": {"held": True}}, {"r": "ok", "v": {"as": 1}}, {"r": "ok", "v": None}):
        with pytest.raises(Ended, match="file_out: the kernel's answer"):
            Actor(Answers(kept, odd), 0, outbox=out).leave("a.md", "t/m", b"x")
    assert list(out.iterdir()) == []


# ---- as a program ---------------------------------------------------------------------


def frames(*answers: dict) -> io.BytesIO:
    """What the kernel writes in answer to an actor's calls, in the order of them."""
    data = b""
    for number, answer in enumerate(answers, 1):
        body = json.dumps({"id": number, **answer}).encode()
        data += len(body).to_bytes(4, "little") + body
    return io.BytesIO(data)


class Wire:
    """Standard input and output as a program has them."""

    def __init__(self, reader: io.BytesIO) -> None:
        self.buffer = reader


def program(tmp_path: Path, monkeypatch, answers: list[dict], **changes) -> tuple[int, dict]:
    box(tmp_path, RED)
    config = {"backend": {"kind": "toy"}, "system": "s", "to": "writer", "schema": "seen/1", "wait_s": 0}
    config.update({"report": "report.json", **changes})
    (tmp_path / "eye.json").write_text(json.dumps(config), encoding="utf-8")
    monkeypatch.setenv("PSCRIPT_INBOX", str(tmp_path / "in"))
    monkeypatch.setenv("PSCRIPT_OUTBOX", str(tmp_path / "out"))
    monkeypatch.setattr(sys, "stdin", Wire(frames(*answers)))
    monkeypatch.setattr("palimpsests_script.eye.actor.own_output", io.BytesIO)
    code = main([str(tmp_path / "eye.json")])
    report = tmp_path / "report.json"
    return code, json.loads(report.read_text(encoding="utf-8")) if report.exists() else {}


def test_as_a_program_it_ends_with_what_became_of_it(tmp_path: Path, monkeypatch, capsys) -> None:
    ok = {"r": "ok", "v": None}
    message = {"r": "ok", "v": handed(digest_of(RED))}
    code, report = program(tmp_path, monkeypatch, [message, *[ok] * 60])
    assert code == 0 and report["ended"] == 0 and report["looked"] == 1 and report["steps"] > 1
    assert report["longest_between_asks_s"] is not None and report["looks"][0]["pieces"] > 1
    # The run ended around it.
    code, report = program(tmp_path, monkeypatch, [])
    assert code == 0 and report["why"] == "the kernel is gone"
    # Nothing came.
    code, report = program(tmp_path, monkeypatch, [ok])
    assert code == 3 and report["why"] == "no message came"
    # A picture it could say nothing of.
    code, report = program(tmp_path, monkeypatch, [{"r": "ok", "v": handed("0" * 64)}])
    assert code == 4 and "could not be read" in report["why"]
    # What it said was refused.
    asks = 1 + len(list(Toy().describe(RED, "", "", 200)))
    code, report = program(tmp_path, monkeypatch, [message, *[ok] * asks, {"r": "denied"}])
    assert code == 4 and report["refused"] == 1 and "refused 1" in report["why"]
    # It was to leave as a file and did not.
    out = {"name": "seen-{n}.md", "type": "text/markdown"}
    code, report = program(tmp_path, monkeypatch, [message, *[ok] * (asks + 1), {"r": "denied"}], writes_out=out)
    assert code == 5 and report["not_written_out"] == 1
    # The kernel answered what it should not.
    code, report = program(tmp_path, monkeypatch, [{"r": "odd"}])
    assert code == 1 and report["why"] == "recv: odd"
    capsys.readouterr()


def test_as_a_program_it_is_not_started_from_what_is_not_a_description(tmp_path: Path, monkeypatch, capsys) -> None:
    assert main([]) == 2 and main(["a", "b"]) == 2
    assert "usage: python -m palimpsests_script.eye" in capsys.readouterr().err
    assert main([str(tmp_path / "none.json")]) == 2
    code, report = program(tmp_path, monkeypatch, [], turns=-1)
    assert code == 2 and not report
    # A report that would be written over the description, or the model, is not written.
    code, _ = program(tmp_path, monkeypatch, [], report="eye.json")
    assert code == 2 and "written over" in capsys.readouterr().err
    assert json.loads((tmp_path / "eye.json").read_text(encoding="utf-8"))["report"] == "eye.json"
    model = {"kind": "llamacpp", "model": "m.gguf", "mmproj": "p.gguf"}
    code, _ = program(tmp_path, monkeypatch, [], backend=model, report="p.gguf")
    assert code == 2 and "written over" in capsys.readouterr().err
    # A model whose library is not there: said in the report, since nothing printed is seen.
    monkeypatch.setitem(sys.modules, "llama_cpp", None)
    code, report = program(tmp_path, monkeypatch, [], backend=model)
    assert code == 2 and report["ended"] == 2 and "llama-cpp-python" in report["why"]
    # A run that keeps no things has nothing for it to look at.
    monkeypatch.delenv("PSCRIPT_INBOX")
    (tmp_path / "eye.json").write_text(
        json.dumps({"backend": {"kind": "toy"}, "system": "s", "to": "w", "schema": "s/1", "report": "r.json"}),
        encoding="utf-8",
    )
    monkeypatch.setattr(sys, "stdin", Wire(frames()))
    assert main([str(tmp_path / "eye.json")]) == 2
    assert "keeps none for it" in json.loads((tmp_path / "r.json").read_text(encoding="utf-8"))["why"]
    capsys.readouterr()
