"""`pscript-image-pixels`: a picture as its pixels, and nothing else the file held."""

from __future__ import annotations

import io
from pathlib import Path

import pytest

Image = pytest.importorskip("PIL.Image")

from palimpsests_script.convert import image  # noqa: E402
from palimpsests_script.eye.sight import ppm_pixels  # noqa: E402


def saved(path: Path, picture, **how) -> Path:
    picture.save(path, **how)
    return path


def made(tmp_path: Path, source: Path, *args: str) -> bytes:
    out = tmp_path / f"made-{len(list(tmp_path.iterdir()))}"
    assert image.main([*args, str(source), str(out)]) == 0
    return out.read_bytes()


@pytest.mark.parametrize(("name", "form"), [("a.png", "PNG"), ("a.jpg", "JPEG"), ("a.webp", "WEBP"), ("a.gif", "GIF")])
def test_a_picture_is_written_as_its_pixels(tmp_path: Path, name: str, form: str) -> None:
    source = saved(tmp_path / name, Image.new("RGB", (7, 5), (250, 10, 10)), format=form)
    wide, high, body = ppm_pixels(made(tmp_path, source))
    assert (wide, high, len(body)) == (7, 5, 105)
    # What it is, to within what a format that loses loses.
    assert body[0] > 200 and body[1] < 60 and body[2] < 60


def test_it_is_known_by_what_it_holds_and_not_by_its_name(tmp_path: Path, capsys) -> None:
    source = saved(tmp_path / "called.txt", Image.new("RGB", (2, 2), (0, 0, 255)), format="PNG")
    assert ppm_pixels(made(tmp_path, source)) == (2, 2, bytes([0, 0, 255]) * 4)
    (tmp_path / "not.png").write_bytes(b"\x89PNG\r\n\x1a\n and then nothing that is a picture")
    assert image.main([str(tmp_path / "not.png"), str(tmp_path / "x")]) == 1
    said = capsys.readouterr().err
    # Why, in a line, and not in the file's own words.
    assert said.startswith("pscript-image-pixels: the file is not a picture") and said.count("\n") == 1
    assert not (tmp_path / "x").exists()


def test_a_large_picture_is_made_smaller_and_keeps_its_shape(tmp_path: Path) -> None:
    source = saved(tmp_path / "wide.png", Image.new("RGB", (3000, 1000), (0, 200, 0)))
    assert ppm_pixels(made(tmp_path, source))[:2] == (1024, 341)
    assert ppm_pixels(made(tmp_path, source, "--side", "100"))[:2] == (100, 33)
    # And smaller again until it is no more bytes than was asked for.
    small = made(tmp_path, source, "--at-most", "2000")
    wide, high, _ = ppm_pixels(small)
    assert len(small) <= 2000 and wide > high >= 1
    # A small one is left as large as it is.
    little = saved(tmp_path / "little.png", Image.new("RGB", (3, 2), (1, 2, 3)))
    assert ppm_pixels(made(tmp_path, little)) == (3, 2, bytes([1, 2, 3]) * 6)


def test_what_is_seen_through_is_seen_on_white(tmp_path: Path) -> None:
    clear = saved(tmp_path / "clear.png", Image.new("RGBA", (2, 1), (0, 0, 0, 0)))
    assert ppm_pixels(made(tmp_path, clear))[2] == b"\xff" * 6
    half = saved(tmp_path / "half.png", Image.new("RGBA", (1, 1), (0, 0, 255, 128)))
    red, green, blue = ppm_pixels(made(tmp_path, half))[2]
    assert 120 <= red <= 135 and 120 <= green <= 135 and blue == 255
    # A palette with one colour seen through, as a GIF has.
    palette = Image.new("P", (2, 1))
    palette.putpalette([255, 0, 0, 0, 255, 0])
    palette.putpixel((1, 0), 1)
    gif = saved(tmp_path / "p.gif", palette, transparency=1)
    assert ppm_pixels(made(tmp_path, gif))[2] == bytes([255, 0, 0, 255, 255, 255])


def test_it_is_turned_as_the_file_says_and_nothing_else_the_file_says_is_kept(tmp_path: Path) -> None:
    picture = Image.new("RGB", (4, 2), (9, 9, 9))
    picture.putpixel((0, 0), (255, 0, 0))
    told = Image.Exif()
    told[0x0112] = 6  # to be looked at turned a quarter, clockwise
    told[0x010F] = "a camera's maker"
    source = saved(tmp_path / "turned.png", picture, exif=told)
    written = made(tmp_path, source)
    wide, high, body = ppm_pixels(written)
    assert (wide, high) == (2, 4)
    # The corner that was first is now the last of the first row.
    assert body[3:6] == bytes([255, 0, 0])
    assert b"camera" not in written and len(written) == len(b"P6\n2 4\n255\n") + 24
    # As a PNG of this program's own making, it is the same pixels and says nothing else either.
    again = made(tmp_path, source, "--as", "png")
    assert again.startswith(b"\x89PNG\r\n\x1a\n") and b"camera" not in again and b"eXIf" not in again
    with Image.open(io.BytesIO(again)) as read:
        assert read.size == (2, 4) and read.tobytes() == body and not read.getexif()


def test_of_several_pictures_in_a_file_the_first_is_written(tmp_path: Path) -> None:
    first, second = Image.new("RGB", (2, 2), (255, 0, 0)), Image.new("RGB", (2, 2), (0, 0, 255))
    source = tmp_path / "two.gif"
    first.save(source, save_all=True, append_images=[second])
    assert ppm_pixels(made(tmp_path, source))[2] == bytes([255, 0, 0]) * 4


def test_a_picture_of_too_many_pixels_is_refused_before_it_is_taken_apart(tmp_path, capsys, monkeypatch) -> None:
    source = saved(tmp_path / "big.png", Image.new("L", (300, 300)))
    monkeypatch.setattr(image, "PIXELS_AT_MOST", 300 * 300 - 1)
    assert image.main([str(source), str(tmp_path / "x")]) == 1
    assert "pixels" in capsys.readouterr().err and not (tmp_path / "x").exists()
    monkeypatch.setattr(image, "PIXELS_AT_MOST", 300 * 300)
    assert image.main([str(source), str(tmp_path / "x")]) == 0
    # What cannot be read smaller than it is, is not taken apart into more than the lesser bound.
    monkeypatch.setattr(image, "APART_AT_MOST", 300 * 300 - 1)
    assert image.main([str(source), str(tmp_path / "y")]) == 1
    assert "300 by 300 pixels is not taken apart" in capsys.readouterr().err
    # A JPEG can be, and is: to no less than twice the side that is to be written.
    large = saved(tmp_path / "large.jpg", Image.new("RGB", (1600, 800), (0, 0, 250)))
    monkeypatch.setattr(image, "PIXELS_AT_MOST", 1600 * 800)
    monkeypatch.setattr(image, "APART_AT_MOST", 400 * 200)
    assert ppm_pixels(made(tmp_path, large, "--side", "100"))[:2] == (100, 50)
    assert image.main(["--side", "400", str(large), str(tmp_path / "z")]) == 1


def test_it_writes_a_new_file_and_never_over_one(tmp_path: Path, capsys) -> None:
    source = saved(tmp_path / "a.png", Image.new("RGB", (1, 1)))
    (tmp_path / "there").write_bytes(b"kept")
    assert image.main([str(source), str(tmp_path / "there")]) == 1
    assert (tmp_path / "there").read_bytes() == b"kept" and "cannot write" in capsys.readouterr().err
    assert image.main([str(tmp_path / "none.png"), str(tmp_path / "y")]) == 1
    assert "cannot read the file" in capsys.readouterr().err and not (tmp_path / "y").exists()


@pytest.mark.parametrize(
    "args",
    [
        [],
        ["a"],
        ["a", "b", "c"],
        ["--at-most", "63", "a", "b"],
        ["--at-most", "x", "a", "b"],
        ["--at-most", str((1 << 28) + 1), "a", "b"],
        ["--side", "7", "a", "b"],
        ["--side", "8193", "a", "b"],
        ["--as", "jpeg", "a", "b"],
        ["a", "b", "--as"],
    ],
)
def test_called_as_it_is_not_to_be_it_says_how_it_is(args: list[str], capsys) -> None:
    assert image.main(args) == 2
    assert capsys.readouterr().err.startswith("usage: pscript-image-pixels ")


def test_the_bounds_that_can_be_asked_for_are_taken(tmp_path: Path) -> None:
    source = saved(tmp_path / "a.png", Image.new("RGB", (9, 9), (5, 5, 5)))
    assert ppm_pixels(made(tmp_path, source, "--side", "8"))[:2] == (8, 8)
    assert ppm_pixels(made(tmp_path, source, "--side", "8192", "--at-most", str(1 << 28)))[:2] == (9, 9)
    # The least that can be asked for holds a picture, if a small one.
    assert len(made(tmp_path, source, "--at-most", "64")) <= 64


def test_no_picture_is_smaller_than_one_pixel(tmp_path: Path) -> None:
    source = saved(tmp_path / "a.png", Image.new("RGB", (4, 4)))
    with pytest.raises(image.CannotConvert, match="as small as 5 bytes"):
        image.convert(source, 5)
    assert image.ppm(1, 1, b"abc") == b"P6\n1 1\n255\nabc"
    with pytest.raises(image.CannotConvert, match="not as many"):
        image.ppm(2, 1, b"abc")


def test_a_jpeg_written_in_passes_is_held_to_the_lesser_bound_as_it_stands(tmp_path, capsys, monkeypatch) -> None:
    picture = Image.new("RGB", (1600, 800), (0, 0, 250))
    passes = saved(tmp_path / "passes.jpg", picture, progressive=True)
    plain = saved(tmp_path / "plain.jpg", picture)
    monkeypatch.setattr(image, "APART_AT_MOST", 400 * 200)
    # Read smaller, the one is under the bound; the other is held whole whatever it is read as.
    assert ppm_pixels(made(tmp_path, plain, "--side", "100"))[:2] == (100, 50)
    assert image.main(["--side", "100", str(passes), str(tmp_path / "x")]) == 1
    assert "1600 by 800 pixels is not taken apart" in capsys.readouterr().err
    monkeypatch.setattr(image, "APART_AT_MOST", 1600 * 800)
    assert ppm_pixels(made(tmp_path, passes, "--side", "100"))[:2] == (100, 50)


def test_sixteen_bits_of_grey_are_brought_to_eight_and_not_cut_off(tmp_path: Path) -> None:
    grey = Image.new("I;16", (3, 1))
    for at, value in enumerate((0, 32896, 65535)):
        grey.putpixel((at, 0), value)
    source = saved(tmp_path / "grey.png", grey)
    assert ppm_pixels(made(tmp_path, source))[2] == bytes([0, 0, 0, 128, 128, 128, 255, 255, 255])
    # To the nearest, not always down.
    near = Image.new("I;16", (2, 1))
    near.putpixel((0, 0), 128)
    near.putpixel((1, 0), 129)
    assert ppm_pixels(made(tmp_path, saved(tmp_path / "near.png", near)))[2] == bytes([0, 0, 0, 1, 1, 1])
    # What such a picture says is seen through is let be: it is not all made white.
    clear = saved(tmp_path / "clear.png", grey, transparency=0)
    assert ppm_pixels(made(tmp_path, clear))[2][3:] == bytes([128, 128, 128, 255, 255, 255])


def test_what_the_library_says_of_a_file_is_not_printed(tmp_path: Path, capsys) -> None:
    import warnings

    source = saved(tmp_path / "a.png", Image.new("RGB", (2, 2)))
    real = Image.open

    def warned(*args, **how):
        warnings.warn("Tag data larger than file. Skipping tag 271", UserWarning, stacklevel=1)
        return real(*args, **how)

    with pytest.MonkeyPatch.context() as patch, warnings.catch_warnings():
        warnings.simplefilter("always")
        patch.setattr(Image, "open", warned)
        assert image.main([str(source), str(tmp_path / "x")]) == 0
    said = capsys.readouterr()
    assert said.err == "" and said.out == ""


@pytest.mark.parametrize("mode", ["CMYK", "L", "LA", "1", "P"])
def test_whatever_a_picture_is_kept_as_it_is_written_as_red_green_and_blue(tmp_path: Path, mode: str) -> None:
    form = "JPEG" if mode == "CMYK" else "PNG"
    source = saved(tmp_path / "a", Image.new(mode, (3, 2)), format=form)
    wide, high, body = ppm_pixels(made(tmp_path, source))
    assert (wide, high, len(body)) == (3, 2, 18)
