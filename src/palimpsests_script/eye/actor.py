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

from typing import Any

from .. import perceive
from ..adapter import Channel, ConfigError, own_output
from ..perceive import Kind, Perceiver, clean
from .sight import Sight, make_sight, ppm_pixels

__all__ = ["KIND", "EyeActor", "clean", "main", "read_config"]

_BACKENDS = {"toy": {"kind"}, "llamacpp": {"kind", "model", "mmproj", "n_ctx", "gpu", "seed"}}


def _backend(backend: dict[str, Any]) -> dict[str, Any]:
    """What looks, as a description names it, checked and with what was left out filled in."""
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
    return backend


# What makes the actor that takes one kind of thing in an eye.
KIND = Kind(
    module="palimpsests_script.eye",
    noun="picture",
    verb="look at",
    as_written="a PPM file",
    size_key="max_image_bytes",
    size=4 << 20,
    pieces_key="max_tokens",
    pieces=200,
    counted="looked",
    each="looks",
    backend=_backend,
    files=lambda backend: ("model", "mmproj") if backend["kind"] == "llamacpp" else (),
    check=ppm_pixels,
    make=make_sight,
    keys={"system": str, "asks": str},
    required=("backend", "system", "to", "schema"),
    defaults={"asks": "What is in this picture?"},
    filled=("asks",),
)


def read_config(text: str) -> dict[str, Any]:
    """An eye's description, checked: every key known, of its kind, and within bounds."""
    return perceive.read_config(text, KIND)


class EyeActor(Perceiver):
    """An actor that answers each picture it is handed with what a model says of it."""

    def __init__(self, channel: Channel, sight: Sight, config: dict[str, Any], **how: Any) -> None:
        super().__init__(KIND, channel, sight, config, **how)

    @property
    def looked(self) -> int:
        return self.taken

    @property
    def looks(self) -> list[dict[str, Any]]:
        return self.each


def main(argv: list[str] | None = None) -> int:
    """Run an eye from its description. See the module for how it ends."""
    # Asked for by name when it is run, so that what stands in for it in a test is what is used.
    return perceive.main(argv, KIND, lambda: own_output())
