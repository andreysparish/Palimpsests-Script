"""`pscript-image-pixels [--at-most <bytes>] [--side <pixels>] [--as ppm|png] <file> <made>`: a picture as its pixels.

A picture file is a program for whatever takes it apart: lengths, tables
and blocks that the reader must believe or check. The code that takes
pictures apart is where such files do their harm. So a picture is not
handed to a model's process as it came. This program takes it apart, in
a process of its own that a run confines, and writes out what is left
when nothing is left to take apart: the pixels.

What it writes is a PPM file (`P6`): one line that says how wide and how
high, and then three bytes a pixel, red, green and blue, row after row.
Nothing in it is believed; there is nothing in it to believe. With
`--as png` it writes the same pixels as a PNG that this program made
itself, for a program that does not read PPM: a file with structure
again, but none of the file's own.

Of the picture it keeps what is seen and nothing else: the first picture
of a file that holds several, turned the way the file says it is to be
looked at, on white where it is seen through. What the file says about
itself besides (where and when it was taken, by what, comments, a small
copy of itself) is not written. A picture larger than `--side` on its
longer side (1024 if not said) is made smaller to that, and smaller
again until what is written is no more than `--at-most` bytes.

It reads PNG, JPEG, WebP, GIF and BMP, with the Pillow library, and
knows a file by what it holds, not by its name. Pillow is not part of
this package's own needs: `pip install "palimpsests-script[image]"`.

It ends with 0 when it wrote the pixels, with 1 when it could not (and
says why on standard error, in a line), with 2 when it was not called as
it is to be. It writes a new file and never over one.
"""

from __future__ import annotations

import contextlib
import sys
import warnings
from pathlib import Path

PROGRAM = "pscript-image-pixels"
# The most written unless asked otherwise, the most that can be asked for, and the least.
AT_MOST = 4 << 20
LARGEST = 1 << 28
LEAST = 64
# The longer side of what is written unless asked otherwise, and the bounds of what can be asked.
SIDE = 1024
SIDES = range(8, 8193)
# No picture that says it has more pixels than this is opened further, and none is taken apart
# into more than the second: a JPEG can be read smaller than it is, and is; the others cannot.
# The first is what holds a JPEG kept in more than one run through it and not said to be: such
# a file is held whole in memory however small it is read.
PIXELS_AT_MOST = 100_000_000
APART_AT_MOST = 32_000_000
# What a file is known for by Pillow, and taken here.
TAKEN = ("PNG", "JPEG", "WEBP", "GIF", "BMP")


class CannotConvert(Exception):
    """The file cannot be made into pixels; the message says why, in words that are not the file's."""


def pixels(source: Path, side: int) -> tuple[int, int, bytes]:
    """A picture's pixels: how wide, how high, and three bytes for each, row after row."""
    try:
        from PIL import Image, ImageOps, UnidentifiedImageError
    except ImportError as error:
        raise CannotConvert('the Pillow library is not installed: pip install "palimpsests-script[image]"') from error
    # Pillow warns of a picture of very many pixels and refuses one of twice as many: here it is
    # refused at the first, before any of it is taken apart.
    Image.MAX_IMAGE_PIXELS = PIXELS_AT_MOST
    try:
        with warnings.catch_warnings():
            # What Pillow has to say of a file is said in the file's words: none of it is printed.
            warnings.simplefilter("ignore")
            warnings.simplefilter("error", Image.DecompressionBombWarning)
            with Image.open(source, formats=TAKEN) as picture:
                wide, high = picture.size
                if wide < 1 or high < 1 or wide * high > PIXELS_AT_MOST:
                    raise CannotConvert(f"a picture of {wide} by {high} pixels is not taken apart")
                # The first picture of several, and all of it or nothing.
                picture.seek(0)
                # A JPEG can be read smaller than it is, which a large one is: not so small that it shows.
                # One written in passes is held whole in memory however small it is read, and is
                # held to the lesser bound as it stands.
                if not (picture.info.get("progressive") or picture.info.get("progression")):
                    picture.draft("RGB", (side * 2, side * 2))
                if picture.size[0] * picture.size[1] > APART_AT_MOST:
                    raise CannotConvert(f"a picture of {wide} by {high} pixels is not taken apart")
                picture.load()
                # Turned as the file says it is to be looked at; what else it says of itself is left.
                turned = ImageOps.exif_transpose(picture) or picture
                if turned.mode.startswith(("I", "F")):
                    # Sixteen bits of grey a pixel: brought to eight, not cut off at them. What such
                    # a picture says is seen through is a number of sixteen bits, and is let be.
                    turned = turned.convert("I").point(lambda value: value * (1 / 257) + 0.5).convert("L")
                    turned.info.pop("transparency", None)
                through = turned.mode in ("RGBA", "LA", "PA") or "transparency" in turned.info
                if through:
                    # Seen on white where it is seen through.
                    seen = turned.convert("RGBA")
                    ground = Image.new("RGB", seen.size, (255, 255, 255))
                    ground.paste(seen, mask=seen.getchannel("A"))
                    turned = ground
                # As red, green and blue, whatever it was.
                plain = turned.convert("RGB")
                if max(plain.size) > side:
                    plain.thumbnail((side, side), Image.Resampling.LANCZOS)
                return plain.size[0], plain.size[1], plain.tobytes()
    except CannotConvert:
        raise
    except (Image.DecompressionBombError, Image.DecompressionBombWarning) as error:
        raise CannotConvert("the picture has more pixels than are taken apart") from error
    except (MemoryError, RecursionError):
        raise
    except OSError as error:
        # The file could not be read at all: that is the system's word, and is said as such.
        if error.errno is not None and not isinstance(error, UnidentifiedImageError):
            raise
        raise CannotConvert(f"the file is not a picture that can be read ({type(error).__name__})") from error
    except Exception as error:
        # Whatever taking it apart came to: not said in the file's own words.
        raise CannotConvert(f"the file is not a picture that can be read ({type(error).__name__})") from error


def ppm(wide: int, high: int, body: bytes) -> bytes:
    """The pixels as a PPM file."""
    if len(body) != wide * high * 3:
        raise CannotConvert("the picture's pixels are not as many as its size says")
    return b"P6\n%d %d\n255\n" % (wide, high) + body


def png(wide: int, high: int, body: bytes) -> bytes:
    """The pixels as a PNG file this program made: nothing in it but them."""
    import io

    from PIL import Image

    made = io.BytesIO()
    Image.frombytes("RGB", (wide, high), body).save(made, format="PNG", optimize=False)
    return made.getvalue()


def convert(source: Path, at_most: int, side: int = SIDE, form: str = "ppm") -> bytes:
    """What is written for a picture: its pixels, no larger than asked and no more bytes than asked."""
    while True:
        wide, high, body = pixels(source, side)
        made = ppm(wide, high, body) if form == "ppm" else png(wide, high, body)
        if len(made) <= at_most:
            return made
        # Smaller, by half a side, until it is no more than was asked for.
        if max(wide, high) <= 1:
            raise CannotConvert(f"no picture is as small as {at_most} bytes")
        side = max(1, max(wide, high) // 2)


def _number(args: list[str], flag: str, default: int, least: int, most: int) -> int | None:
    """A number given after a flag, taken out of the arguments: `None` if it is not one that may be given."""
    if flag not in args:
        return default
    at = args.index(flag)
    given = args[at + 1] if at + 1 < len(args) else ""
    del args[at : at + 2]
    short = given.isascii() and given.isdigit() and len(given) <= 12
    return int(given) if short and least <= int(given) <= most else None


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    at_most = _number(args, "--at-most", AT_MOST, LEAST, LARGEST)
    side = _number(args, "--side", SIDE, SIDES.start, SIDES.stop - 1)
    form: str | None = "ppm"
    if "--as" in args:
        at = args.index("--as")
        form = args[at + 1] if at + 1 < len(args) and args[at + 1] in ("ppm", "png") else None
        del args[at : at + 2]
    if at_most is None or side is None or form is None or len(args) != 2:
        print(
            f"usage: {PROGRAM} [--at-most <{LEAST}..{LARGEST}>] [--side <{SIDES.start}..{SIDES.stop - 1}>] "
            "[--as ppm|png] <file> <made>",
            file=sys.stderr,
        )
        return 2
    source, made = Path(args[0]), Path(args[1])
    try:
        written = convert(source, at_most, side, form)
    except CannotConvert as error:
        print(f"{PROGRAM}: {error}", file=sys.stderr)
        return 1
    except OSError as error:
        print(f"{PROGRAM}: cannot read the file: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    except (MemoryError, RecursionError):
        print(f"{PROGRAM}: the file asks for more than there is", file=sys.stderr)
        return 1
    try:
        # A new file, and never over one.
        file = made.open("xb")
    except OSError as error:
        print(f"{PROGRAM}: cannot write the pixels: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    try:
        with file:
            file.write(written)
    except OSError as error:
        # Not the half of it: the file this made is taken away again.
        with contextlib.suppress(OSError):
            made.unlink()
        print(f"{PROGRAM}: cannot write the pixels: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
