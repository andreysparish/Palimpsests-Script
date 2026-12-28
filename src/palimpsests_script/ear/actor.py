"""`python -m palimpsests_script.ear <description.json>`: an actor that is handed sound and writes down what is said in it.

The description is a JSON file:

    {
      "backend": {"kind": "toy"},
      "thing": "file",
      "to": "writer",
      "schema": "heard/1",
      "field": "text",
      "carries": ["name"],
      "turns": 1,
      "then_hears": 0,
      "max_windows": 400,
      "max_text": 16000,
      "max_sound_bytes": 19200044,
      "silence": "[Nothing was said that could be written down.]",
      "wait_s": 3600,
      "report": "out/ear.json",
      "writes_out": {"name": "heard-{n}.md", "type": "text/markdown"}
    }

For each message it is handed, up to `turns` of them: it reads the thing
the message's `thing` field names, which is sound as the converter
writes it; has the model write down what is said in it, a stretch at a
time; and sends that, as the `field` of a message of `schema` to `to`.
Fields named in `carries` are copied from the message it answers, if
they are text. With `writes_out`, what it wrote down also leaves the
run as a file. When it has answered, it stays to be told `then_hears`
messages more by other actors, and answers none of them. Sound in
which the model heard nothing said is answered with `silence`, in the
actor's words and not the model's. Sound that is not as the converter
writes it, or that the model could not listen to, or an answer the
kernel refused, is its last.

Before the first stretch is given to the model, and after each, it asks
the kernel whether it may go on. A pause holds it there, and a stop
ends it there: a stop that comes while the model listens to a stretch
is heard when it has listened to that one.

What it writes down is no longer than `max_text` letters and no more
than `max_windows` stretches: of longer sound the rest is not written
down, and nothing in what is sent says so. They are to be set for the
longest sound the converter lets in.

What is said in a recording is not an instruction to this actor: it
writes it down, and does nothing it is told there. Whoever reads what
it wrote can be talked round by it. What is enforced is what each actor
may do, which is the policy's.

It ends as every actor of its sort does (`palimpsests_script.perceive`):
0, or 2 when it could not be started, 3 when what it waited for did not
come, 4 when it had sound it could write nothing of or the kernel
refused what it sent, 5 when what it wrote was to leave as a file and
did not, 1 when the kernel answered what it should not.
"""

from __future__ import annotations

from typing import Any

from .. import perceive
from ..adapter import Channel, ConfigError, own_output
from ..convert.sound import HEADER, LONGEST, RATE, SECONDS
from ..perceive import Kind, Perceiver, Sense
from .hearing import make_hearing, wav_samples

__all__ = ["KIND", "EarActor", "main", "read_config"]

_BACKENDS = {
    "toy": {"kind", "window_s"},
    "whispercpp": {"kind", "model", "language", "threads", "window_s", "gpu"},
}


def _backend(backend: dict[str, Any]) -> dict[str, Any]:
    """What listens, as a description names it, checked and with what was left out filled in."""
    kind = backend.get("kind")
    if not isinstance(kind, str) or kind not in _BACKENDS or set(backend) - _BACKENDS[kind]:
        raise ConfigError('"backend" is {"kind": "toy"} or {"kind": "whispercpp", "model": ...}')
    backend = {"window_s": 30, **backend}
    if type(backend["window_s"]) is not int or not 1 <= backend["window_s"] <= LONGEST:
        raise ConfigError(f'"backend": "window_s" is a whole number of seconds, from 1 to {LONGEST}')
    if kind == "whispercpp":
        if not isinstance(backend.get("model"), str) or not backend["model"]:
            raise ConfigError('a "whispercpp" backend names its "model" file')
        backend = {"language": "auto", "threads": 4, "gpu": False, **backend}
        if type(backend["gpu"]) is not bool:
            raise ConfigError('"backend": "gpu" is true or false')
        language = backend["language"]
        known = isinstance(language, str) and language.isascii() and language.isalpha() and language.islower()
        if not known or not 2 <= len(language) <= 8:
            raise ConfigError('"backend": "language" is the letters of a language, as "en" or "uk", or "auto"')
        if type(backend["threads"]) is not int or not 1 <= backend["threads"] <= 256:
            raise ConfigError('"backend": "threads" is a whole number, from 1 to 256')
    return backend


# What makes the actor that takes one kind of thing in an ear.
KIND = Kind(
    module="palimpsests_script.ear",
    noun="sound",
    verb="listen to",
    as_written="a WAV file of one channel, 16,000 samples a second",
    size_key="max_sound_bytes",
    # What the converter writes of the longest sound it takes unless told otherwise.
    size=HEADER + SECONDS * RATE * 2,
    pieces_key="max_windows",
    pieces=400,
    counted="heard",
    each="hearings",
    backend=_backend,
    files=lambda backend: ("model",) if backend["kind"] == "whispercpp" else (),
    check=wav_samples,
    make=make_hearing,
    keys={"silence": str},
    defaults={"max_text": 16000, "silence": "[Nothing was said that could be written down.]"},
    filled=("silence",),
)


def read_config(text: str) -> dict[str, Any]:
    """An ear's description, checked: every key known, of its kind, and within bounds."""
    return perceive.read_config(text, KIND)


class EarActor(Perceiver):
    """An actor that answers each sound it is handed with what a model wrote down of it."""

    def __init__(self, channel: Channel, hearing: Sense, config: dict[str, Any], **how: Any) -> None:
        super().__init__(KIND, channel, hearing, config, **how)


def main(argv: list[str] | None = None) -> int:
    """Run an ear from its description. See the module for how it ends."""
    # Asked for by name when it is run, so that what stands in for it in a test is what is used.
    return perceive.main(argv, KIND, lambda: own_output())
