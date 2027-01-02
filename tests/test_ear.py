"""The actor that listens, and what listens for it."""

from __future__ import annotations

import io
import json
import struct
import sys
from pathlib import Path

import pytest

from palimpsests_script.adapter import ConfigError, Gone
from palimpsests_script.convert.sound import header
from palimpsests_script.ear import hearing as hearings
from palimpsests_script.ear.actor import KIND, EarActor, main, read_config
from palimpsests_script.ear.hearing import Toy, make_hearing, stretches, wav_samples
from test_language_files import Kernel, digest_of

SILENCE = "[Nothing was said that could be written down.]"


def sound(seconds: float, level: int = 8000) -> bytes:
    """Sound as the converter writes it: a square tone of so many seconds."""
    frames = round(seconds * 16000)
    body = b"".join(struct.pack("<h", level if (n // 20) % 2 else -level) for n in range(frames))
    return header(len(body)) + body


def joined(*sounds: bytes) -> bytes:
    """Several sounds one after another, as one."""
    body = b"".join(each[44:] for each in sounds)
    return header(len(body)) + body


TONE = sound(0.5)


def described(**changes) -> dict:
    config = {"backend": {"kind": "toy"}, "to": "writer", "schema": "heard/1", "wait_s": 0}
    config.update(changes)
    return read_config(json.dumps({key: value for key, value in config.items() if value is not None}))


def box(tmp_path: Path, *things: bytes) -> list[str]:
    (tmp_path / "in").mkdir(exist_ok=True)
    (tmp_path / "out").mkdir(exist_ok=True)
    for thing in things:
        (tmp_path / "in" / digest_of(thing)).write_bytes(thing)
    return [digest_of(thing) for thing in things]


def handed(digest: object, **more) -> dict:
    return {"from": "@in", "schema": "sound/1", "body": {"file": digest, **more}}


def ear(tmp_path: Path, kernel, config: dict, hearing=None) -> EarActor:
    inbox, outbox = tmp_path / "in", tmp_path / "out"
    return EarActor(kernel, hearing or Toy(), config, inbox=inbox, outbox=outbox, sleep=lambda _: None)


class Says:
    """A hearing that says what it was told to, and keeps what it was given."""

    def __init__(self, *pieces: str) -> None:
        self.pieces, self.given = pieces, []

    def describe(self, data, system, asks, most):
        self.given.append((data, system, asks, most))
        yield from self.pieces

    def close(self) -> None:
        return None


# ---- the description ------------------------------------------------------------------


def test_a_description_is_checked_and_what_it_leaves_out_is_filled_in() -> None:
    config = described()
    assert config["backend"] == {"kind": "toy", "window_s": 30}
    assert (config["max_windows"], config["max_text"], config["silence"]) == (400, 16000, SILENCE)
    # All the converter writes of the longest sound it takes unless told otherwise.
    assert config["max_sound_bytes"] == 44 + 600 * 32000
    model = described(backend={"kind": "whispercpp", "model": "m.bin"})["backend"]
    assert model == {
        "kind": "whispercpp",
        "model": "m.bin",
        "language": "auto",
        "threads": 4,
        "gpu": False,
        "window_s": 30,
    }
    assert KIND.files(model) == ("model",) and KIND.files(config["backend"]) == ()


@pytest.mark.parametrize(
    ("change", "why"),
    [
        ({"system": "x"}, "unknown key 'system'"),
        ({"asks": "x"}, "unknown key 'asks'"),
        ({"max_tokens": 5}, "unknown key 'max_tokens'"),
        ({"to": None}, "'to' is missing"),
        ({"silence": ""}, "'silence' is empty"),
        ({"silence": 5}, "'silence' is not of the kind"),
        ({"backend": {"kind": "llamacpp"}}, '"backend" is'),
        ({"backend": {"kind": "toy", "model": "m"}}, '"backend" is'),
        ({"backend": {"kind": "toy", "window_s": 0}}, '"window_s"'),
        ({"backend": {"kind": "toy", "window_s": 8193}}, '"window_s"'),
        ({"backend": {"kind": "toy", "window_s": 1.5}}, '"window_s"'),
        ({"backend": {"kind": "whispercpp"}}, 'names its "model" file'),
        ({"backend": {"kind": "whispercpp", "model": ""}}, 'names its "model" file'),
        ({"backend": {"kind": "whispercpp", "model": "m", "language": "EN"}}, '"language"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "language": "e"}}, '"language"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "language": "en-US"}}, '"language"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "language": 5}}, '"language"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "threads": 0}}, '"threads"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "threads": 257}}, '"threads"'),
        ({"backend": {"kind": "whispercpp", "model": "m", "gpu": 1}}, '"gpu"'),
        ({"backend": {"kind": "toy", "gpu": True}}, '"backend" is'),
        ({"silence": "x" * 16001}, '"silence" is longer'),
        ({"silence": "four", "max_text": 3}, '"silence" is longer'),
        ({"max_windows": 0}, '"max_windows"'),
        ({"max_windows": 100_001}, '"max_windows"'),
        ({"max_sound_bytes": 63}, '"max_sound_bytes"'),
        ({"max_sound_bytes": (1 << 28) + 1}, '"max_sound_bytes"'),
        ({"max_text": 70_000}, "longer than the kernel takes"),
    ],
)
def test_a_description_that_is_not_one_is_refused(change: dict, why: str) -> None:
    with pytest.raises(ConfigError, match=why):
        described(**change)


def test_the_bounds_of_a_description_are_taken() -> None:
    whole = {"kind": "whispercpp", "model": "m", "language": "uk", "threads": 256, "window_s": 8192}
    described(backend=whole, max_windows=100_000, max_sound_bytes=1 << 28)
    described(backend={"kind": "whispercpp", "model": "m", "language": "auto", "threads": 1, "window_s": 1})
    described(max_windows=1, max_sound_bytes=64)
    described(silence="x" * 16000)
    described(silence="four", max_text=4)


# ---- sound as the converter writes it -------------------------------------------------


def test_sound_is_taken_only_as_the_converter_writes_it() -> None:
    assert wav_samples(TONE) == TONE[44:] and len(wav_samples(sound(1 / 16000))) == 2
    spoilt = [
        b"",
        TONE[:44],
        TONE[:-1],
        TONE + b"x",
        TONE + b"xx",
        b"RIFX" + TONE[4:],
        TONE[:22] + struct.pack("<H", 2) + TONE[24:],  # two channels
        TONE[:24] + struct.pack("<I", 44100) + TONE[28:],  # another rate
        TONE[:34] + struct.pack("<H", 8) + TONE[36:],  # eight bits
        TONE[:20] + struct.pack("<H", 3) + TONE[22:],  # not whole numbers
        TONE[:4] + struct.pack("<I", 0) + TONE[8:],  # a length that is not its length
        TONE[:40] + struct.pack("<I", 2) + TONE[44:],
        b"ID3" + TONE,
        b"\xff\xfb\x90\x00" * 100,
    ]
    for other in spoilt:
        with pytest.raises(ValueError, match="WAV"):
            wav_samples(other)


def test_sound_is_listened_to_in_stretches() -> None:
    second = 32000
    cut = [(at, len(part)) for at, part in stretches(bytes(70 * second), 30)]
    assert cut == [(0, 30 * second), (30 * 16000, 30 * second), (60 * 16000, 10 * second)]
    # What is left at the end, if it is less than a second, goes with the stretch before it.
    assert [len(part) for _, part in stretches(bytes(60 * second + second - 2), 30)] == [30 * second, 31 * second - 2]
    assert [len(part) for _, part in stretches(bytes(61 * second), 30)] == [30 * second, 30 * second, second]
    assert [len(part) for _, part in stretches(bytes(100), 30)] == [100]
    assert [len(part) for _, part in stretches(bytes(3 * second), 1)] == [second] * 3
    assert list(stretches(b"", 30)) == []
    # Every sample is in one stretch, once.
    whole = bytes(range(256)) * 1000
    assert b"".join(part for _, part in stretches(whole, 1)) == whole


def test_the_toy_model_says_how_loud_each_stretch_is() -> None:
    said = "".join(Toy(1).describe(joined(sound(1.0), sound(1.0, 100), sound(1.5, 0)), "", "", 100))
    assert said.startswith("From 0:00 to 0:01: loud (level 8000). From 0:01 to 0:02: quiet (level 100). ")
    assert "From 0:02 to 0:03: silent (level 0). This was said by the toy" in said and said.endswith("else.")
    # No more stretches than it was let say; who said it is said with the last, however many it may say.
    assert list(Toy(1).describe(sound(3.0), "", "", 2)) == [
        "From 0:00 to 0:01: loud (level 8000). ",
        "From 0:01 to 0:02: loud (level 8000). ",
    ]
    assert len(list(Toy(1).describe(sound(3.0), "", "", 3))) == 3
    assert list(Toy(1).describe(sound(3.0), "", "", 3))[2].endswith("and nothing else.")
    assert "From 1:00 to 1:10" in "".join(Toy().describe(sound(70.0, 3000), "", "", 100))
    assert "cannot listen to" in "".join(Toy().describe(b"ID3 something", "", "", 100))


def library(monkeypatch, made: dict, texts: list[list], fails: int = 0) -> None:
    """What stands in for the speech library: it keeps what it is given, and writes down what it was told to."""

    class Model:
        def __init__(self, model, **how) -> None:
            made["model"], made["how"] = model, how
            self._ctx, self._params = "ctx", "params"

        @staticmethod
        def available_languages() -> list[str]:
            return ["en", "uk"]

    class Numbers(list):
        size = property(len)

        def astype(self, kind):
            return self

        def __truediv__(self, by):
            return Numbers(value / by for value in self)

    def whisper_full(ctx, params, heard, size) -> int:
        assert (ctx, params, size) == ("ctx", "params", len(heard))
        made["heard"].append(heard)
        return fails if len(made["heard"]) == 2 else 0

    numpy = type(sys)("numpy")
    numpy.float32 = "float32"
    numpy.frombuffer = lambda data, dtype: Numbers(struct.unpack(f"<{len(data) // 2}h", data))
    low = type(sys)("_pywhispercpp")
    low.whisper_full = whisper_full
    low.whisper_full_n_segments = lambda ctx: len(texts[len(made["heard"]) - 1])
    low.whisper_full_get_segment_text = lambda ctx, at: texts[len(made["heard"]) - 1][at]
    high = type(sys)("pywhispercpp")
    high.model = type(sys)("pywhispercpp.model")
    high.model.Model = Model
    modules = [("numpy", numpy), ("_pywhispercpp", low), ("pywhispercpp", high), ("pywhispercpp.model", high.model)]
    for name, module in modules:
        monkeypatch.setitem(sys.modules, name, module)


def test_a_model_that_writes_down_speech_is_given_numbers_and_never_a_file(monkeypatch, tmp_path) -> None:
    made: dict = {"heard": []}
    library(monkeypatch, made, [[b" Hello", " there. ", b"", b" "], [], [b"Bye."]])
    monkeypatch.delenv("HOME", raising=False)
    monkeypatch.setenv("XDG_DATA_HOME", "/already/said")
    file = tmp_path / "models" / "m.bin"
    file.parent.mkdir()
    file.write_bytes(b"ggml")
    backend = described(
        backend={"kind": "whispercpp", "model": str(file), "language": "uk", "threads": 2, "window_s": 1}
    )
    hearing = make_hearing(backend["backend"])
    assert made["model"] == str(file)
    assert made["how"] == {
        "context_params": {"use_gpu": False},
        "n_threads": 2,
        "language": "uk",
        "print_progress": False,
        "print_realtime": False,
        "print_timestamps": False,
        "no_context": True,
    }
    # The library is told of a home where it has none, and is not told otherwise where it has one.
    import os

    assert os.environ["HOME"] == str(file.parent) and os.environ["XDG_DATA_HOME"] == "/already/said"
    three = joined(sound(1.0, 16384), sound(1.0, 0), sound(1.0, 32767))
    assert list(hearing.describe(three, "", "", 100)) == ["Hello there. ", "", "Bye. "]
    # Numbers from -1 to 1, one a sample, a stretch at a time: nothing the library has to take apart.
    assert [len(heard) for heard in made["heard"]] == [16000] * 3
    assert set(made["heard"][0]) == {0.5, -0.5} and set(made["heard"][1]) == {0.0}
    assert set(made["heard"][2]) == {-32767 / 32768, 32767 / 32768}
    # No more stretches than it may, and nothing that is not sound as the converter writes it.
    made["heard"].clear()
    assert list(hearing.describe(three, "", "", 1)) == ["Hello there. "] and len(made["heard"]) == 1
    for other in (b"ID3 a file as it came", TONE[:-1], TONE + b"x"):
        with pytest.raises(ValueError, match="WAV"):
            list(hearing.describe(other, "", "", 1))
    assert len(made["heard"]) == 1
    hearing.close()
    # A model is a file that is there: the library would fetch one it is only given the name of.
    with pytest.raises(ConfigError, match="no such file"):
        hearings.WhisperCpp(str(tmp_path / "base"), "auto", 1, 30)
    assert made["model"] == str(file)
    # Left to the model, the language is not named to the library; on a graphics card only if told to be.
    hearings.WhisperCpp(str(file), "auto", 1, 30, True)
    assert made["how"]["language"] == "" and made["how"]["context_params"] == {"use_gpu": True}
    # A language the library does not know is not taken for leave to tell which it is.
    for unknown in ("ua", "zz"):
        with pytest.raises(ConfigError, match=f"knows no language '{unknown}'"):
            hearings.WhisperCpp(str(file), unknown, 1, 30)


def test_a_model_that_could_not_listen_is_not_taken_for_one_that_heard_nothing(monkeypatch, tmp_path) -> None:
    made: dict = {"heard": []}
    library(monkeypatch, made, [["One."], ["never read"], ["Three."]], fails=-7)
    (tmp_path / "m.bin").write_bytes(b"ggml")
    hearing = hearings.WhisperCpp(str(tmp_path / "m.bin"), "en", 1, 1)
    said = hearing.describe(sound(3.0), "", "", 100)
    assert next(said) == "One. "
    with pytest.raises(RuntimeError, match=r"from 0:01 \(whisper.cpp said -7\)"):
        next(said)
    # And the actor does not answer such sound with its line for silence.
    (digest,) = box(tmp_path, sound(3.0))
    made["heard"].clear()
    kernel = Kernel(tmp_path, [handed(digest)])
    actor = ear(tmp_path, kernel, described(), hearing)
    actor.run()
    assert kernel.ops() == ["recv"] and actor.unanswered == 1 and "whisper.cpp said -7" in actor.last_unanswered


def test_without_the_models_library_it_says_what_is_missing(monkeypatch, tmp_path) -> None:
    monkeypatch.setitem(sys.modules, "pywhispercpp", None)
    with pytest.raises(ConfigError, match=r"palimpsests-script\[speech\]"):
        hearings.WhisperCpp(str(tmp_path / "m.bin"), "auto", 1, 30)


# ---- the actor ------------------------------------------------------------------------


def test_it_writes_down_what_is_said_in_the_sound_it_is_handed(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, TONE)
    kernel = Kernel(tmp_path, [handed(digest, name="talk.mp3")])
    hearing = Says("Good morning. ", "", "It rains. ")
    out = {"name": "heard-{n}.md", "type": "text/markdown"}
    actor = ear(tmp_path, kernel, described(carries=["name"], writes_out=out, max_windows=7), hearing)
    actor.run()
    body = {"text": "Good morning. It rains.", "name": "talk.mp3"}
    assert kernel.asked[:2] == [("recv", {}), ("send", {"to": "writer", "schema": "heard/1", "body": body})]
    assert kernel.ops() == ["recv", "send", "put", "file_out"]
    # The model is given the sound whole, and is asked nothing: it writes down.
    assert hearing.given == [(TONE, "", "", 7)]
    # Asked before the first stretch and after each, a silent one too.
    assert (actor.steps, actor.taken, actor.unanswered, actor.written_out) == (4, 1, 0, 1)
    assert actor.held == 0 and actor.each[0]["pieces"] == 3


def test_sound_in_which_nothing_was_said_is_answered_so_in_the_actors_words(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, TONE)
    for pieces in [(), ("", "", ""), (" \n", "\x00")]:
        kernel = Kernel(tmp_path, [handed(digest)])
        actor = ear(tmp_path, kernel, described(), Says(*pieces))
        actor.run()
        assert kernel.asked[1][1]["body"] == {"text": SILENCE} and actor.unanswered == 0
    kernel = Kernel(tmp_path, [handed(digest)])
    ear(tmp_path, kernel, described(silence="(тиша)"), Says()).run()
    assert kernel.asked[1][1]["body"] == {"text": "(тиша)"}


def test_what_is_not_sound_as_the_converter_writes_it_is_not_given_to_the_model(tmp_path: Path) -> None:
    for other in [b"ID3 a file as it came", b"\xff\xfb\x90\x00" * 50, TONE[:-1], TONE + b"x", b"RIFF"]:
        (digest,) = box(tmp_path, other)
        hearing = Says("never")
        kernel = Kernel(tmp_path, [handed(digest)])
        actor = ear(tmp_path, kernel, described(), hearing)
        actor.run()
        assert not hearing.given and kernel.ops() == ["recv"] and actor.unanswered == 1 and actor.steps == 0
        assert "not a sound as the converter writes one (a WAV file of one channel" in actor.last_unanswered
    (digest,) = box(tmp_path, TONE)
    actor = ear(tmp_path, Kernel(tmp_path, [handed(digest)]), described(max_sound_bytes=len(TONE) - 1), Says("x"))
    actor.run()
    assert f"more than {len(TONE) - 1} bytes" in actor.last_unanswered
    actor = ear(tmp_path, Kernel(tmp_path, [handed(digest)]), described(max_sound_bytes=len(TONE)), Says("x"))
    actor.run()
    assert actor.unanswered == 0


def test_a_model_that_cannot_listen_leaves_the_sound_unanswered(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, TONE)

    class Deaf:
        def describe(self, data, system, asks, most):
            yield "half "
            raise RuntimeError("its own words")

    kernel = Kernel(tmp_path, [handed(digest)])
    actor = ear(tmp_path, kernel, described(then_hears=1, wait_s=3600), Deaf())
    actor.run()
    # Not answered with silence: that it could not listen is not that nothing was said.
    assert kernel.ops() == ["recv"] and actor.unanswered == 1
    assert actor.last_unanswered == "the model could not listen to the sound (RuntimeError: its own words)"


def test_no_more_is_written_down_than_it_may(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, TONE)
    kernel = Kernel(tmp_path, [handed(digest)])
    actor = ear(tmp_path, kernel, described(max_windows=2), Says("one ", "two ", "three "))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "one two"} and actor.steps == 2
    kernel = Kernel(tmp_path, [handed(digest)])
    actor = ear(tmp_path, kernel, described(max_text=6, silence="-"), Says("abcd ", "efgh ", "ijkl "))
    actor.run()
    assert kernel.asked[1][1]["body"] == {"text": "abcd e"}


def test_a_stop_is_heard_between_two_stretches(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, sound(3.0))

    class Stops(Kernel):
        steps = 0

        def call(self, op, **fields):
            if op == "step":
                self.steps += 1
                if self.steps == 3:
                    return {"r": "latched"}
            return super().call(op, **fields)

    kernel = Stops(tmp_path, [handed(digest)])
    actor = ear(tmp_path, kernel, described(backend={"kind": "toy", "window_s": 1}), Toy(1))
    with pytest.raises(Gone):
        actor.run()
    # It listened to two stretches of three, and sent nothing of what it had begun.
    assert kernel.ops() == ["recv"] and actor.steps == 2 and actor.each[0]["pieces"] == 2


# ---- as a program ---------------------------------------------------------------------


def frames(*answers: dict) -> io.BytesIO:
    data = b""
    for number, answer in enumerate(answers, 1):
        body = json.dumps({"id": number, **answer}).encode()
        data += len(body).to_bytes(4, "little") + body
    return io.BytesIO(data)


class Wire:
    def __init__(self, reader: io.BytesIO) -> None:
        self.buffer = reader


def program(tmp_path: Path, monkeypatch, answers: list[dict], **changes) -> tuple[int, dict]:
    box(tmp_path, TONE)
    config = {"backend": {"kind": "toy"}, "to": "writer", "schema": "heard/1", "wait_s": 0, "report": "report.json"}
    config.update(changes)
    (tmp_path / "ear.json").write_text(json.dumps(config), encoding="utf-8")
    monkeypatch.setenv("PSCRIPT_INBOX", str(tmp_path / "in"))
    monkeypatch.setenv("PSCRIPT_OUTBOX", str(tmp_path / "out"))
    monkeypatch.setattr(sys, "stdin", Wire(frames(*answers)))
    monkeypatch.setattr("palimpsests_script.ear.actor.own_output", io.BytesIO)
    code = main([str(tmp_path / "ear.json")])
    report = tmp_path / "report.json"
    return code, json.loads(report.read_text(encoding="utf-8")) if report.exists() else {}


def test_as_a_program_it_ends_with_what_became_of_it(tmp_path: Path, monkeypatch, capsys) -> None:
    ok = {"r": "ok", "v": None}
    message = {"r": "ok", "v": handed(digest_of(TONE))}
    code, report = program(tmp_path, monkeypatch, [message, *[ok] * 10])
    assert code == 0 and report["ended"] == 0 and report["heard"] == 1 and report["steps"] == 2
    assert report["hearings"] == [{"pieces": 1, "s": report["hearings"][0]["s"]}] and "looked" not in report
    code, report = program(tmp_path, monkeypatch, [ok])
    assert code == 3 and report["why"] == "no message came"
    code, report = program(tmp_path, monkeypatch, [{"r": "ok", "v": handed("0" * 64)}])
    assert code == 4 and "could not be read" in report["why"]
    assert main([]) == 2
    assert "usage: python -m palimpsests_script.ear <description.json>" in capsys.readouterr().err
    # A model whose file is the report's would be written over; one whose library is not there is said to be so.
    model = {"kind": "whispercpp", "model": "m.bin"}
    code, _ = program(tmp_path, monkeypatch, [], backend=model, report="m.bin")
    assert code == 2 and "written over" in capsys.readouterr().err
    monkeypatch.setitem(sys.modules, "pywhispercpp", None)
    code, report = program(tmp_path, monkeypatch, [], backend=model)
    assert code == 2 and report["ended"] == 2 and "pywhispercpp" in report["why"]
    capsys.readouterr()
