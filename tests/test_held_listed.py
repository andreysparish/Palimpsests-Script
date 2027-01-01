"""What a run holds for an operator, listed for a program to read."""

from __future__ import annotations

import json
from pathlib import Path

from palimpsests_script import held
from palimpsests_script.cli import main


def shown(directory: Path, hold: int, digest: str = "ab12cd34", **more) -> None:
    message = {"hold": hold, "from": "writer", "to": "reader", "schema": "report/1", "labels": ["secret"]}
    message |= {"digest": digest + "0" * 56, "body": {"text": "it says"}} | more
    (directory / f"{hold}-{digest}.json").write_text(json.dumps(message), encoding="utf-8")


def test_what_is_held_is_listed_for_a_program_the_earliest_first(tmp_path: Path, capsys) -> None:
    assert main(["held", str(tmp_path), "--json"]) == 0
    assert json.loads(capsys.readouterr().out) == {"held": [], "more": 0}
    shown(tmp_path, 12, may_vouch=["secret"])
    shown(tmp_path, 3, body={"text": "\x1b[2J\u202e" + "x" * 5000})
    thing = {"hold": 14, "file_out": "report.md", "from": "writer", "type": "text/markdown", "size": 20}
    thing |= {"labels": ["secret"], "digest": "ab12cd34" + "0" * 56, "thing": "/run/things/ab12"}
    (tmp_path / "14-ab12cd34.json").write_text(json.dumps(thing), encoding="utf-8")
    # Not the run's: passed over, as where they are told in words.
    (tmp_path / "4-00000000.json").write_text("{", encoding="utf-8")
    (tmp_path / "notes.json").write_text("{}", encoding="utf-8")
    assert main(["held", str(tmp_path), "--json"]) == 0
    out = capsys.readouterr().out
    # One line, with nothing in it that a terminal or a reader of lines would take for more.
    assert out.isascii() and out.count("\n") == 1
    told = json.loads(out)
    assert told["more"] == 0
    long, message, file = told["held"]
    assert [one["name"] for one in told["held"]] == ["3-ab12cd34", "12-ab12cd34", "14-ab12cd34"]
    assert long["more"] is True and len(long["shown"]) == held.LISTED_SHOWN_AT_MOST
    assert message == {
        "name": "12-ab12cd34",
        "kind": "message",
        "from": "writer",
        "to": "reader",
        "schema": "report/1",
        "labels": ["secret"],
        "marks_cut": False,
        "may_vouch": ["secret"],
        "shown": '{\n "text": "it says"\n}',
        "more": False,
    }
    assert file == {
        "name": "14-ab12cd34",
        "kind": "file",
        "from": "writer",
        "file_out": "report.md",
        "type": "text/markdown",
        "size": 20,
        "thing": "/run/things/ab12",
        "labels": ["secret"],
        "marks_cut": False,
        "may_vouch": [],
    }


def test_what_is_not_as_the_run_writes_it_is_listed_as_nothing(tmp_path: Path) -> None:
    # The files lie where an actor's words reach: what is no text where one belongs is not passed on.
    odd = {"from": ["writer"], "to": 7, "schema": "s" * 2000, "labels": ["a", 3, None, "b"], "may_vouch": "all"}
    shown(tmp_path, 1, **odd)
    shown(tmp_path, 2, file_out={"a": 1}, type=None, size=-5)
    shown(tmp_path, 3, file_out="out.txt", size=True, labels=[str(n) for n in range(500)])
    message, file, many = held.listed(tmp_path)["held"]
    assert (message["from"], message["to"], message["schema"]) == (None, None, None)
    assert message["labels"] == ["a", "b"] and message["may_vouch"] == [] and message["marks_cut"] is True
    assert (file["kind"], file["file_out"], file["type"], file["size"]) == ("file", None, None, None)
    assert many["size"] is None and len(many["labels"]) == held.MARKS_AT_MOST and many["marks_cut"] is True


def test_no_more_are_listed_at_once_than_a_program_is_given(tmp_path: Path, capsys) -> None:
    for hold in range(1, held.LISTED_AT_MOST + 8):
        shown(tmp_path, hold)
    told = held.listed(tmp_path)
    assert len(told["held"]) == held.LISTED_AT_MOST and told["more"] == 7
    assert told["held"][0]["name"] == "1-ab12cd34"
    # A listing is not an answer, and is not asked for with one.
    assert main(["held", str(tmp_path), "--json", "--approve", "1-ab12cd34", "--as", "op"]) == 2
    assert "--json lists what is held" in capsys.readouterr().err
    assert not list(tmp_path.glob("*.approve"))
    assert main(["held", str(tmp_path / "none"), "--json"]) == 2


def test_what_could_not_be_passed_on_whole_does_not_spoil_the_listing(tmp_path: Path, capsys) -> None:
    # A text that is no UTF-8 when written, a length no program counts to, a body too deep to write.
    (tmp_path / "1-ab12cd34.json").write_text(
        '{"from": "w\\ud800", "to": "reader", "labels": ["m\\udfff"], "body": {"text": "a\\ud800b"}}', encoding="utf-8"
    )
    shown(tmp_path, 2, file_out="out.bin", size=2**64)
    (tmp_path / "3-ab12cd34.json").write_text('{"body": ' + "[" * 600 + "]" * 600 + "}", encoding="utf-8")
    # One that cannot be read at all is passed over, in words as in JSON.
    (tmp_path / "4-ab12cd34.json").write_text("[" * 200_000, encoding="utf-8")
    assert main(["held", str(tmp_path), "--json"]) == 0
    out = capsys.readouterr().out
    out.encode("utf-8")
    told = json.loads(out)
    odd, big, deep = told["held"]
    assert "\ud800" not in json.dumps(told) and odd["from"] == "w?" and odd["labels"] == ["m?"]
    assert odd["shown"] == '{\n "text": "a?b"\n}' and odd["more"] is False
    assert big["size"] is None
    assert (deep["name"], deep["shown"] is None or len(deep["shown"]) <= held.LISTED_SHOWN_AT_MOST) == (
        "3-ab12cd34",
        True,
    )
    assert deep["more"] is True
    assert main(["held", str(tmp_path)]) == 0
    assert "4-ab12cd34" not in capsys.readouterr().out


def test_no_more_is_read_or_printed_than_is_listed(tmp_path: Path, capsys, monkeypatch) -> None:
    long = "m" * held.LISTED_TEXT_AT_MOST
    for hold in range(1, held.LISTED_AT_MOST + 40):
        shown(
            tmp_path, hold, labels=[long + str(n) for n in range(64)], may_vouch=[long[:-3] + str(n) for n in range(64)]
        )
    read = []
    whole = held._read
    monkeypatch.setattr(held, "_read", lambda path: read.append(path) or whole(path))
    assert main(["held", str(tmp_path), "--json"]) == 0
    out = capsys.readouterr().out
    told = json.loads(out)
    assert len(told["held"]) == held.LISTED_AT_MOST and told["more"] == 39
    # The rest are counted by their names, and not opened.
    assert len(read) == held.LISTED_AT_MOST
    # A mark longer than is passed on is not; and what is printed is far under what a reader of it takes.
    assert told["held"][0]["labels"] == [] and told["held"][0]["marks_cut"] is True
    assert len(told["held"][0]["may_vouch"]) == held.MARKS_AT_MOST
    assert len(out) < 2 << 20
