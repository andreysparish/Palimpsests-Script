"""`pscript-sound-samples [--at-most <bytes>] [--seconds <n>] <file> <made>`: sound as its samples.

A sound file, like a picture file, is a program for whatever takes it
apart: frames, tables and packed blocks that the reader must believe or
check. So sound is not handed to a model's process as it came. This
program takes it apart, in a process of its own that a run confines,
and writes out what is left when nothing is left to take apart: the
samples.

What it writes is a WAV file of one form only: a header of 44 bytes,
the same for every file but for two lengths, and then the samples, one
channel, 16,000 a second, sixteen bits each, the low byte first. What
reads it need believe nothing but its length. It is what models that
write down speech take.

Of the sound it keeps what is heard and nothing else. Two channels or
more are made one; any rate is made 16,000 a second. What the file
says about itself besides (a title, who made it, a picture of a cover,
words to be sung) is not written.

Sound longer than `--seconds` (600 if not said) is refused, not cut
short: half a recording written down as if it were the whole would be
taken for the whole. So is sound that would be more than `--at-most`
bytes. What comes out is counted, whatever the file says of its own
length. It is read and written a second at a time and never held whole.

That holds for sound that is there to be read. A file that ends before
its sound does is written as far as it goes; and of two recordings put
end to end in one file (which MP3 and Ogg allow) the first alone is
written. Neither is told from a recording that is whole.

It reads WAV, MP3, FLAC and Ogg Vorbis, with the miniaudio library, and
what else that library reads: among them AIFF, the larger forms of WAV,
MPEG layer 2, and FLAC inside Ogg. It knows a file by what it holds,
not by its name. It does not read Opus, AAC or what a film holds. miniaudio is not part of this package's own
needs: `pip install "palimpsests-script[sound]"`.

It ends with 0 when it wrote the samples, with 1 when it could not (and
says why on standard error, in a line), with 2 when it was not called
as it is to be. It writes a new file and never over one.
"""

from __future__ import annotations

import contextlib
import stat
import struct
import sys
from pathlib import Path
from typing import BinaryIO

PROGRAM = "pscript-sound-samples"
# What is written: one channel, so many samples a second, two bytes each.
RATE = 16_000
# The most seconds taken unless asked otherwise, and the bounds of what can be asked.
SECONDS = 600
LONGEST = 8_192
# The most written unless asked otherwise (what the most seconds come to), and the bounds.
HEADER = 44
LARGEST = HEADER + LONGEST * RATE * 2
LEAST = HEADER + 2


class CannotConvert(Exception):
    """The file cannot be made into samples; the message says why, in words that are not the file's."""


def header(samples: int) -> bytes:
    """The 44 bytes that stand before so many bytes of samples: the same for every file but for two lengths."""
    form = struct.pack("<4sIHHIIHH", b"fmt ", 16, 1, 1, RATE, RATE * 2, 2, 16)
    return b"RIFF" + struct.pack("<I", 36 + samples) + b"WAVE" + form + b"data" + struct.pack("<I", samples)


def write(source: Path, file: BinaryIO, seconds: int, at_most: int) -> int:
    """Write a sound's samples into a file that is open and empty, after their header. How many bytes of samples.

    One channel, 16,000 a second, sixteen bits each, the low byte first. A second at a time: the
    sound is never held whole, neither as it came nor as it is written.
    """
    try:
        import miniaudio
    except ImportError as error:
        raise CannotConvert(
            'the miniaudio library is not installed: pip install "palimpsests-script[sound]"'
        ) from error
    most = min(seconds * RATE * 2, at_most - HEADER)
    size = 0
    # The header is written when it is known how much it stands before.
    file.write(bytes(HEADER))
    try:
        # By the whole of its name, as it is: the library reads a `~` at the head of a name as someone's home.
        for chunk in miniaudio.stream_file(str(source.resolve()), miniaudio.SampleFormat.SIGNED16, 1, RATE, RATE):
            if sys.byteorder != "little":
                chunk.byteswap()
            part = chunk.tobytes()
            size += len(part)
            # What comes out is counted, whatever the file says of its own length.
            if size > most:
                if seconds * RATE * 2 <= at_most - HEADER:
                    raise CannotConvert(f"the sound is longer than {seconds} seconds")
                raise CannotConvert(f"the sound would be more than {at_most} bytes")
            file.write(part)
    except CannotConvert:
        raise
    except (MemoryError, RecursionError, OSError):
        raise
    except Exception as error:
        # Whatever taking it apart came to: not said in the file's own words.
        raise CannotConvert(f"the file is not sound that can be read ({type(error).__name__})") from error
    if size < 2:
        raise CannotConvert("there is no sound in the file")
    file.seek(0)
    file.write(header(size))
    return size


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
    at_most = _number(args, "--at-most", LARGEST, LEAST, LARGEST)
    seconds = _number(args, "--seconds", SECONDS, 1, LONGEST)
    if at_most is None or seconds is None or len(args) != 2:
        print(
            f"usage: {PROGRAM} [--at-most <{LEAST}..{LARGEST}>] [--seconds <1..{LONGEST}>] <file> <made>",
            file=sys.stderr,
        )
        return 2
    source, made = Path(args[0]), Path(args[1])
    try:
        # A file, and not a pipe or a device that would be waited on: looked at, not opened.
        if not stat.S_ISREG(source.stat().st_mode):
            print(f"{PROGRAM}: cannot read the file: it is not a file", file=sys.stderr)
            return 1
    except OSError as error:
        print(f"{PROGRAM}: cannot read the file: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    try:
        # A new file, and never over one.
        file = made.open("xb")
    except OSError as error:
        print(f"{PROGRAM}: cannot write the samples: {error.strerror or 'it failed'}", file=sys.stderr)
        return 1
    why = None
    try:
        with file:
            write(source, file, seconds, at_most)
    except CannotConvert as error:
        why = str(error)
    except OSError as error:
        why = f"cannot read the file or write the samples: {error.strerror or 'it failed'}"
    except (MemoryError, RecursionError):
        why = "the file asks for more than there is"
    if why is not None:
        # Not the half of it: the file this made is taken away again.
        with contextlib.suppress(OSError):
            made.unlink()
        print(f"{PROGRAM}: {why}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
