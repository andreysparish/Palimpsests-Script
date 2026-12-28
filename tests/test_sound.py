"""`pscript-sound-samples`: sound as its samples, and nothing else the file held."""

from __future__ import annotations

import struct
import wave
from pathlib import Path

import pytest

pytest.importorskip("miniaudio")

from palimpsests_script.convert import sound
from palimpsests_script.ear.hearing import wav_samples
from sound_samples import MP3, OGG


def tone(path: Path, seconds: float, rate: int = 16000, channels: int = 1, width: int = 2, level: int = 8000) -> Path:
    """A WAV file of a square tone, written by the standard library."""
    frames = int(seconds * rate)
    with wave.open(str(path), "wb") as file:
        file.setnchannels(channels)
        file.setsampwidth(width)
        file.setframerate(rate)
        if width == 2:
            one = [struct.pack("<h", level if (n // 20) % 2 else -level) * channels for n in range(frames)]
        else:
            one = [bytes([200 if (n // 20) % 2 else 56]) * channels for n in range(frames)]
        file.writeframes(b"".join(one))
    return path


def made(tmp_path: Path, source: Path, *args: str) -> bytes:
    out = tmp_path / f"made-{len(list(tmp_path.iterdir()))}"
    assert sound.main([*args, str(source), str(out)]) == 0
    return out.read_bytes()


def test_what_is_written_is_one_form_of_wav_and_read_by_anything(tmp_path: Path) -> None:
    written = made(tmp_path, tone(tmp_path / "a.wav", 0.5))
    assert len(written) == 44 + 16000 and written[:44] == sound.header(16000)
    (tmp_path / "back.wav").write_bytes(written)
    with wave.open(str(tmp_path / "back.wav"), "rb") as back:
        assert (back.getnchannels(), back.getsampwidth(), back.getframerate(), back.getnframes()) == (1, 2, 16000, 8000)
    # The samples are the ones that were there.
    first = struct.unpack("<8000h", wav_samples(written))
    assert set(first) == {8000, -8000} and first[0] == -8000 and first[20] == 8000
    # The header is the same for every file but for two lengths.
    assert sound.header(2)[:4] == b"RIFF" and sound.header(2)[4:8] == struct.pack("<I", 38)
    assert sound.header(2)[8:40] == sound.header(4000)[8:40] and sound.header(2)[40:] == struct.pack("<I", 2)


@pytest.mark.parametrize(("rate", "channels", "width"), [(8000, 1, 2), (44100, 2, 2), (48000, 1, 1), (22050, 6, 2)])
def test_any_rate_and_any_channels_are_made_one_channel_at_one_rate(tmp_path, rate, channels, width) -> None:
    written = made(tmp_path, tone(tmp_path / "a.wav", 1.0, rate, channels, width))
    samples = wav_samples(written)
    # A second of it, to within what making the rate another loses at the ends.
    assert abs(len(samples) // 2 - 16000) <= 64
    heard = struct.unpack(f"<{len(samples) // 2}h", samples)
    assert max(heard) > 4000 and min(heard) < -4000


@pytest.mark.parametrize(("name", "data"), [("a.mp3", MP3), ("a.ogg", OGG)])
def test_packed_sound_is_taken_apart(tmp_path: Path, name: str, data: bytes) -> None:
    (tmp_path / name).write_bytes(data)
    samples = wav_samples(made(tmp_path, tmp_path / name))
    assert 1500 <= len(samples) // 2 <= 2500
    heard = struct.unpack(f"<{len(samples) // 2}h", samples)
    assert max(heard) > 1000 and min(heard) < -1000
    # What the file says of itself besides is not written: what made it put its name in.
    assert b"Lavf" in data and b"Lav" not in made(tmp_path, tmp_path / name)


def test_it_is_known_by_what_it_holds_and_not_by_its_name(tmp_path: Path, capsys) -> None:
    (tmp_path / "called.txt").write_bytes(MP3)
    assert len(made(tmp_path, tmp_path / "called.txt")) > 3000
    (tmp_path / "not.mp3").write_bytes(b"ID3 and then nothing that is sound " * 20)
    assert sound.main([str(tmp_path / "not.mp3"), str(tmp_path / "x")]) == 1
    said = capsys.readouterr().err
    # Why, in a line, and not in the file's own words.
    assert said == "pscript-sound-samples: the file is not sound that can be read (DecodeError)\n"
    assert not (tmp_path / "x").exists()
    # Sound cut short is written as far as it goes, or refused: never more than is there.
    (tmp_path / "cut.mp3").write_bytes(MP3[: len(MP3) // 2])
    code = sound.main([str(tmp_path / "cut.mp3"), str(tmp_path / "cut")])
    assert code in (0, 1) and (code == 1 or len((tmp_path / "cut").read_bytes()) < 4044)
    capsys.readouterr()


def test_sound_that_is_too_long_is_refused_and_not_cut_short(tmp_path: Path, capsys) -> None:
    source = tone(tmp_path / "three.wav", 3.0)
    assert len(made(tmp_path, source, "--seconds", "3")) == 44 + 3 * 32000
    assert sound.main(["--seconds", "2", str(source), str(tmp_path / "x")]) == 1
    assert capsys.readouterr().err == "pscript-sound-samples: the sound is longer than 2 seconds\n"
    assert sound.main(["--at-most", str(44 + 3 * 32000 - 1), str(source), str(tmp_path / "x")]) == 1
    assert "would be more than 96043 bytes" in capsys.readouterr().err
    assert len(made(tmp_path, source, "--at-most", str(44 + 3 * 32000))) == 44 + 3 * 32000
    assert not (tmp_path / "x").exists()


def test_a_file_with_no_sound_in_it_is_refused(tmp_path: Path, capsys) -> None:
    source = tone(tmp_path / "none.wav", 0.0)
    assert sound.main([str(source), str(tmp_path / "x")]) == 1
    assert capsys.readouterr().err == "pscript-sound-samples: there is no sound in the file\n"
    assert not (tmp_path / "x").exists()


def test_it_writes_a_new_file_and_never_over_one(tmp_path: Path, capsys) -> None:
    source = tone(tmp_path / "a.wav", 0.1)
    (tmp_path / "there").write_bytes(b"kept")
    assert sound.main([str(source), str(tmp_path / "there")]) == 1
    assert (tmp_path / "there").read_bytes() == b"kept" and "cannot write" in capsys.readouterr().err
    assert sound.main([str(tmp_path / "none.wav"), str(tmp_path / "y")]) == 1
    assert "cannot read the file" in capsys.readouterr().err and not (tmp_path / "y").exists()
    assert sound.main([str(tmp_path), str(tmp_path / "y")]) == 1
    assert capsys.readouterr().err == "pscript-sound-samples: cannot read the file: it is not a file\n"
    assert not (tmp_path / "y").exists()


@pytest.mark.skipif(not hasattr(__import__("os"), "mkfifo"), reason="no pipes with names here")
def test_a_pipe_is_not_waited_on(tmp_path: Path, capsys) -> None:
    import os

    os.mkfifo(tmp_path / "pipe.wav")
    assert sound.main([str(tmp_path / "pipe.wav"), str(tmp_path / "y")]) == 1
    assert "it is not a file" in capsys.readouterr().err and not (tmp_path / "y").exists()


def test_what_failed_leaves_no_file_behind(tmp_path: Path, capsys) -> None:
    # Too long, found out when most of it was written; and not sound at all.
    source = tone(tmp_path / "three.wav", 3.0)
    assert sound.main(["--seconds", "2", str(source), str(tmp_path / "x")]) == 1
    (tmp_path / "not.wav").write_bytes(b"RIFF and no more")
    assert sound.main([str(tmp_path / "not.wav"), str(tmp_path / "x")]) == 1
    assert not (tmp_path / "x").exists()
    capsys.readouterr()


def test_a_name_that_begins_as_a_home_does_is_the_file_of_that_name(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.chdir(tmp_path)
    (tmp_path / "~nobody").mkdir()
    tone(tmp_path / "~nobody" / "a.wav", 0.1)
    assert sound.main(["~nobody/a.wav", "made.wav"]) == 0
    assert len((tmp_path / "made.wav").read_bytes()) == 44 + 3200


@pytest.mark.parametrize(
    "args",
    [
        [],
        ["a"],
        ["a", "b", "c"],
        ["--at-most", "45", "a", "b"],
        ["--at-most", "x", "a", "b"],
        ["--at-most", str(sound.LARGEST + 1), "a", "b"],
        ["--seconds", "0", "a", "b"],
        ["--seconds", "8193", "a", "b"],
        ["a", "b", "--seconds"],
    ],
)
def test_called_as_it_is_not_to_be_it_says_how_it_is(args: list[str], capsys) -> None:
    assert sound.main(args) == 2
    assert capsys.readouterr().err.startswith("usage: pscript-sound-samples ")


def test_the_bounds_that_can_be_asked_for_are_taken(tmp_path: Path) -> None:
    source = tone(tmp_path / "a.wav", 1.0)
    assert len(made(tmp_path, source, "--seconds", "1")) == 44 + 32000
    assert len(made(tmp_path, source, "--seconds", "8192", "--at-most", str(sound.LARGEST))) == 44 + 32000
    one = tone(tmp_path / "one.wav", 1 / 16000)
    assert len(made(tmp_path, one, "--at-most", "46")) == 46


def test_without_the_library_it_says_what_is_missing(tmp_path: Path, capsys, monkeypatch) -> None:
    import sys

    monkeypatch.setitem(sys.modules, "miniaudio", None)
    assert sound.main([str(tone(tmp_path / "a.wav", 0.1)), str(tmp_path / "x")]) == 1
    assert 'pip install "palimpsests-script[sound]"' in capsys.readouterr().err
