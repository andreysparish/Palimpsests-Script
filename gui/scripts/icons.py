"""Write the window's icons: `python scripts/icons.py` from `gui/`.

A build of the window needs icon files, and files that are not text are not
kept in this repository: they are made when the window is built. What is
drawn is a plain mark, a light square with a dark rule across it on the
window's own dark ground, until there is a drawn one.

It needs nothing but Python.
"""

import struct
import zlib
from pathlib import Path

GROUND = (15, 19, 25, 255)
PAGE = (231, 226, 214, 255)
RULE = (92, 184, 158, 255)


def pixels(side: int) -> bytes:
    """The mark at one size: rows of red, green, blue and how much it is seen through."""
    rows = []
    edge, top, thick = side // 5, side * 9 // 20, max(1, side // 10)
    for y in range(side):
        row = bytearray([0])  # each row of a PNG begins with how it is filtered: not at all
        for x in range(side):
            inside = edge <= x < side - edge and edge <= y < side - edge
            ruled = inside and top <= y < top + thick
            row += bytes(RULE if ruled else PAGE if inside else GROUND)
        rows.append(bytes(row))
    return b"".join(rows)


def png(side: int) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", head)
        + chunk(b"IDAT", zlib.compress(pixels(side), 9))
        + chunk(b"IEND", b"")
    )


def ico(sides: tuple[int, ...]) -> bytes:
    """An icon file of several sizes, each kept in it as a PNG."""
    pictures = [png(side) for side in sides]
    at = 6 + 16 * len(pictures)
    table = b""
    for side, picture in zip(sides, pictures, strict=True):
        table += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(picture), at)
        at += len(picture)
    return struct.pack("<HHH", 0, 1, len(pictures)) + table + b"".join(pictures)


def main() -> None:
    icons = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
    icons.mkdir(parents=True, exist_ok=True)
    for name, side in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon.png", 512)):
        (icons / name).write_bytes(png(side))
    (icons / "icon.ico").write_bytes(ico((16, 32, 48, 256)))
    print(f"wrote the icons into {icons}")


if __name__ == "__main__":
    main()
