"""What looks at a picture: a model with weights, or a stand-in with none.

A sight is given a picture's bytes, what the actor was told to be and
what it is asked about the picture, and writes its answer a piece at a
time. Between two pieces the actor asks the kernel whether it may go
on, so a stop is heard within a piece.

- `{"kind": "toy"}`: no model. It reads the pixels of a PPM picture and
  says how large it is and what colour most of it is. It is there so
  that a run can be tried, and tested, with nothing but Python.
- `{"kind": "llamacpp", "model": "model.gguf", "mmproj": "mmproj.gguf",
  "n_ctx": 4096, "gpu": false, "seed": 0}`: a model that takes pictures,
  in two files, through the `llama-cpp-python` library and llama.cpp's
  own way of giving a picture to a model (`mtmd`). The prompt is written
  by the template the model's file carries. Which models it takes is
  what that library takes. `gpu` puts the model and the picture's
  encoder on a graphics card, where the library was built for one and
  the actor's confinement lets it be reached.

The picture is given to the model's library as bytes, not as a file's
name: the actor read them from the thing it was handed. What reads them
there is the library's own reader, which tries bytes it does not know
as other kinds of picture, as sound and as film, and starts another
program for some. So it is given nothing but a PPM picture that is
whole: the size it says, three bytes a pixel, and not a byte more.
"""

from __future__ import annotations

import base64
from collections.abc import Iterator
from typing import Any, Protocol

from ..adapter import ConfigError


class Sight(Protocol):
    def describe(self, image: bytes, system: str, asks: str, max_tokens: int) -> Iterator[str]: ...

    def close(self) -> None: ...


def ppm_pixels(image: bytes) -> tuple[int, int, bytes]:
    """A PPM picture's width, height and pixels. `ValueError` if it is not one as a converter here writes it."""
    parts = image.split(b"\n", 3)
    if len(parts) != 4 or parts[0] != b"P6" or parts[2] != b"255":
        raise ValueError("not a PPM picture of three bytes a pixel")
    size = parts[1].split(b" ")
    if len(size) != 2 or not all(n.isdigit() and len(n) <= 6 for n in size):
        raise ValueError("a PPM picture that does not say its size")
    wide, high = int(size[0]), int(size[1])
    if wide < 1 or high < 1 or len(parts[3]) != wide * high * 3:
        raise ValueError("a PPM picture whose pixels are not as many as it says")
    if parts[1] != b"%d %d" % (wide, high):
        # Written as the converter writes it, and no other way.
        raise ValueError("a PPM picture that does not say its size as it is written here")
    return wide, high, parts[3]


_COLOURS = (
    ("black", (0, 0, 0)),
    ("white", (255, 255, 255)),
    ("grey", (128, 128, 128)),
    ("red", (255, 0, 0)),
    ("green", (0, 160, 0)),
    ("blue", (0, 0, 255)),
    ("yellow", (255, 255, 0)),
    ("orange", (255, 140, 0)),
    ("purple", (140, 0, 180)),
    ("brown", (120, 70, 20)),
)


class Toy:
    """No model: it says of a PPM picture how large it is and what colour it is on the whole."""

    def describe(self, image: bytes, system: str, asks: str, max_tokens: int) -> Iterator[str]:
        try:
            wide, high, body = ppm_pixels(image)
        except ValueError:
            said = f"Something of {len(image)} bytes that the toy model cannot look at: it looks at PPM pictures."
        else:
            # Every pixel of a small picture, and evenly some of a large one.
            step = max(1, (wide * high) // 4096)
            some = range(0, wide * high, step)
            mean = [sum(body[3 * n + c] for n in some) // len(some) for c in range(3)]
            name = min(_COLOURS, key=lambda colour: sum((a - b) ** 2 for a, b in zip(colour[1], mean, strict=True)))[0]
            said = (
                f"A picture {wide} pixels wide and {high} high. On the whole it is {name} "
                f"(red {mean[0]}, green {mean[1]}, blue {mean[2]}). "
                "This was said by the toy model, which sees colour and nothing else."
            )
        for n, word in enumerate(said.split(" ")):
            if n >= max_tokens:
                return
            yield word if n == 0 else " " + word

    def close(self) -> None:
        return None


class LlamaCpp:
    """A model that takes pictures, through `llama-cpp-python`."""

    def __init__(self, model: str, mmproj: str, n_ctx: int, gpu: bool, seed: int) -> None:
        try:
            from llama_cpp import Llama
            from llama_cpp.llama_chat_format import MTMDChatHandler
        except ImportError as error:
            raise ConfigError(
                "a model that takes pictures needs the llama-cpp-python library, 0.3.38 or later: "
                'pip install "palimpsests-script[vision]"'
            ) from error
        handler = MTMDChatHandler(clip_model_path=mmproj, verbose=False, use_gpu=gpu)
        self._model: Any = Llama(
            model_path=model,
            chat_handler=handler,
            n_ctx=n_ctx,
            n_gpu_layers=-1 if gpu else 0,
            seed=seed,
            verbose=False,
        )

    def describe(self, image: bytes, system: str, asks: str, max_tokens: int) -> Iterator[str]:
        # Not given to the library unless it is a PPM picture and whole: whoever calls has looked, and so does this.
        ppm_pixels(image)
        url = "data:image/x-portable-pixmap;base64," + base64.b64encode(image).decode("ascii")
        seen = [{"type": "image_url", "image_url": {"url": url}}, {"type": "text", "text": asks}]
        messages = [{"role": "system", "content": system}, {"role": "user", "content": seen}]
        # The same answer for the same picture, as far as the library and the machine give one.
        chunks = self._model.create_chat_completion(
            messages=messages, max_tokens=max_tokens, temperature=0.0, stream=True
        )
        for chunk in chunks:
            choices = chunk.get("choices") if isinstance(chunk, dict) else None
            piece = (choices[0].get("delta") or {}).get("content") if choices else None
            if isinstance(piece, str) and piece:
                yield piece

    def close(self) -> None:
        close = getattr(self._model, "close", None)
        if callable(close):
            close()


def make_sight(backend: dict[str, Any]) -> Sight:
    """The sight a description names. The description was checked by `read_config`."""
    if backend["kind"] == "toy":
        return Toy()
    return LlamaCpp(backend["model"], backend["mmproj"], backend["n_ctx"], backend["gpu"], backend["seed"])
