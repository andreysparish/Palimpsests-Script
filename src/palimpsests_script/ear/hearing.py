"""What listens to sound: a model with weights, or a stand-in with none.

A hearing is given sound as the converter writes it (`wav_samples`
says what that is) and writes down what it hears a piece at a time: a
piece is a stretch of the sound, `window_s` seconds long (30 unless
said). Between two pieces the actor asks the kernel whether it may go
on, so a stop is heard within one stretch.

- `{"kind": "toy"}`: no model. Of each stretch it says how long it is
  and how loud. It is there so that a run can be tried, and tested,
  with nothing but Python.
- `{"kind": "whispercpp", "model": "ggml-base.bin", "language": "auto",
  "threads": 4, "window_s": 30, "gpu": false}`: a model that writes
  down speech, in one file in whisper.cpp's own form, through the
  `pywhispercpp` library. `language` is a language as the library
  names it (`en`, `uk`), or `auto` for the model to tell which it is,
  stretch by stretch: it can tell differently from one to the next.

The sound is given to the model's library as numbers, not as a file or
its name: the actor read the samples from the thing it was handed and
checked them to the byte, and the library is given nothing to take
apart. Given a file's name instead, the library starts another program
on what it does not know; it is never given one.

A stretch ends where its seconds end, not where a word does: a word
that lies across two stretches can be written down wrongly or twice.
"""

from __future__ import annotations

import array
import os
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

from ..adapter import ConfigError
from ..convert.sound import HEADER, RATE, header
from ..perceive import Sense

__all__ = ["Toy", "WhisperCpp", "make_hearing", "stretches", "wav_samples"]


def wav_samples(sound: bytes) -> bytes:
    """A sound's samples, as bytes. `ValueError` if it is not sound as the converter here writes it, to the byte."""
    body = len(sound) - HEADER
    if body < 2 or body % 2 or sound[:HEADER] != header(body):
        raise ValueError("not a WAV file of one channel, 16,000 samples a second, sixteen bits each")
    return sound[HEADER:]


def stretches(samples: bytes, window_s: int) -> Iterator[tuple[int, bytes]]:
    """The sound in stretches of so many seconds: where each begins, in samples, and its bytes.

    What is left at the end, if it is less than a second, goes with the stretch before it.
    """
    step = window_s * RATE * 2
    at = 0
    while at < len(samples):
        end = at + step
        if len(samples) - end < RATE * 2:
            end = len(samples)
        yield at // 2, samples[at:end]
        at = end


def clock(samples: int) -> str:
    """Where in the sound so many samples in is, as minutes and seconds."""
    seconds = samples // RATE
    return f"{seconds // 60}:{seconds % 60:02d}"


class Toy:
    """No model: of each stretch of the sound it says how long it is and how loud."""

    def __init__(self, window_s: int = 30) -> None:
        self._window_s = window_s

    def describe(self, data: bytes, system: str, asks: str, most: int) -> Iterator[str]:
        try:
            samples = wav_samples(data)
        except ValueError:
            yield f"Something of {len(data)} bytes that the toy model cannot listen to."
            return
        for n, (at, stretch) in enumerate(stretches(samples, self._window_s)):
            if n >= most:
                return
            heard = array.array("h", stretch)
            if sys.byteorder != "little":
                heard.byteswap()
            # Every sixteenth sample: how loud it is on the whole, and not to the last of them.
            some = heard[::16]
            level = round((sum(value * value for value in some) / len(some)) ** 0.5)
            loud = "silent" if level < 50 else "quiet" if level < 2000 else "loud"
            said = f"From {clock(at)} to {clock(at + len(heard))}: {loud} (level {level}). "
            if at * 2 + len(stretch) == len(samples):
                # With the last stretch, so that it is said however many stretches it may say.
                said += "This was said by the toy model, which hears how loud a sound is and nothing else."
            yield said

    def close(self) -> None:
        return None


class WhisperCpp:
    """A model that writes down speech, through `pywhispercpp`."""

    def __init__(self, model: str, language: str, threads: int, window_s: int, gpu: bool = False) -> None:
        # A run gives an actor no home directory, and the library works out, when it is first read,
        # where under one it would keep models it fetched. It fetches none here and keeps none: it is
        # told of a place that is there, the model's own, so that it can be read at all.
        for name in ("HOME", "XDG_DATA_HOME"):
            os.environ.setdefault(name, str(Path(model).resolve().parent))
        try:
            import _pywhispercpp
            import numpy
            from pywhispercpp.model import Model
        except ImportError as error:
            raise ConfigError(
                "a model that writes down speech needs the pywhispercpp library: "
                'pip install "palimpsests-script[speech]"'
            ) from error
        if not Path(model).is_file():
            # The library fetches a model it is not given the file of: it is given a file or nothing.
            raise ConfigError(f"{model}: no such file: a model that writes down speech is named by its file")
        # A language the library does not know it takes, without a word, as leave to tell which it is.
        if language != "auto" and language not in Model.available_languages():
            raise ConfigError(f'"backend": "language": the library knows no language {language!r}')
        self._library: Any = _pywhispercpp
        self._numpy = numpy
        self._window_s = window_s
        self._model: Any = Model(
            model,
            context_params={"use_gpu": gpu},
            n_threads=threads,
            # No language named is the library's way of being told to tell which it is.
            language="" if language == "auto" else language,
            print_progress=False,
            print_realtime=False,
            print_timestamps=False,
            # Each stretch by what is heard in it, not by what was written of the one before.
            no_context=True,
        )

    def describe(self, data: bytes, system: str, asks: str, most: int) -> Iterator[str]:
        # Not given to the library unless it is sound as the converter writes it: whoever calls has checked, and so does this.
        samples = wav_samples(data)
        numpy, library, model = self._numpy, self._library, self._model
        for n, (at, stretch) in enumerate(stretches(samples, self._window_s)):
            if n >= most:
                return
            # As the library takes it: numbers from -1 to 1, one a sample.
            heard = numpy.frombuffer(stretch, dtype="<i2").astype(numpy.float32) / 32768.0
            # Asked of whisper.cpp itself: the library's own way of asking does not say when it failed,
            # and a model that could not listen would be taken for one that heard nothing said.
            failed = library.whisper_full(model._ctx, model._params, heard, heard.size)
            if failed:
                raise RuntimeError(
                    f"the model could not listen to the stretch from {clock(at)} (whisper.cpp said {failed})"
                )
            texts = []
            for at_segment in range(library.whisper_full_n_segments(model._ctx)):
                text = library.whisper_full_get_segment_text(model._ctx, at_segment)
                text = text.decode("utf-8", errors="replace") if isinstance(text, bytes) else str(text)
                if text.strip():
                    texts.append(text.strip())
            # A stretch in which nothing was said is a piece too: the actor asks after each whether it may go on.
            yield " ".join(texts) + " " if texts else ""

    def close(self) -> None:
        self._model = None


def make_hearing(backend: dict[str, Any]) -> Sense:
    """The hearing a description names. The description was checked by `read_config`."""
    if backend["kind"] == "toy":
        return Toy(backend["window_s"])
    return WhisperCpp(backend["model"], backend["language"], backend["threads"], backend["window_s"], backend["gpu"])
