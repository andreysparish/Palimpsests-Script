"""What a run holds for an operator, from the operator's side: shown, and answered with a file."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from palimpsests_script import held
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError


def shown(directory: Path, hold: int, digest: str = "ab12cd34", **more) -> None:
    message = {"hold": hold, "from": "writer", "to": "reader", "schema": "report/1", "labels": ["secret"]}
    message |= {"digest": digest + "0" * 56, "body": {"text": "it\x1b[2J\nsays"}} | more
    (directory / f"{hold}-{digest}.json").write_text(json.dumps(message), encoding="utf-8")


def test_what_is_held_is_told_with_nothing_in_it_that_is_not_printed(tmp_path: Path, capsys) -> None:
    assert main(["held", str(tmp_path)]) == 0
    assert capsys.readouterr().out == "nothing is held\n"
    shown(tmp_path, 12)
    shown(tmp_path, 3, body={"text": "x" * 2000})
    # Not the run's: a file that is not JSON, one that is no table, one not named by a hold.
    (tmp_path / "4-00000000.json").write_text("{", encoding="utf-8")
    (tmp_path / "5-00000000.json").write_text("[1]", encoding="utf-8")
    (tmp_path / "notes.json").write_text("{}", encoding="utf-8")
    assert main(["held", str(tmp_path)]) == 0
    lines = capsys.readouterr().out.splitlines()
    assert lines[0] == '3-ab12cd34: from "writer" to "reader" ("report/1"), carrying ["secret"]'
    assert lines[1].endswith(" ... (more in its file)") and len(lines[1]) < 700
    assert lines[2].startswith("12-ab12cd34: ") and lines[3] == '    {"text": "it\\u001b[2J\\nsays"}'
    assert len(lines) == 4
    # What says who sent it is printed as plainly as what it holds.
    shown(tmp_path, 13, **{"from": "w\x9b2J\u202e", "schema": "s\n9-00000000: from"})
    assert main(["held", str(tmp_path)]) == 0
    out = capsys.readouterr().out
    assert out.isascii() and len(out.splitlines()) == 6 and '"w\\u009b2J\\u202e"' in out
    (tmp_path / "13-ab12cd34.json").unlink()
    # A thing that waits before it is written out: what would leave, and where it can be read.
    thing = {"hold": 14, "file_out": "re\x1bport.md", "from": "writer", "type": "text/markdown", "size": 20}
    thing |= {"labels": ["secret"], "digest": "ab12cd34" + "0" * 56, "thing": "/run/things/ab12\n9-0: x"}
    (tmp_path / "14-ab12cd34.json").write_text(json.dumps(thing), encoding="utf-8")
    assert main(["held", str(tmp_path)]) == 0
    out = capsys.readouterr().out
    lines = out.splitlines()
    assert out.isascii() and len(lines) == 6
    told = '14-ab12cd34: a file "re\\u001bport.md" ("text/markdown", 20 bytes) that "writer" would write out, '
    assert lines[4] == told + 'carrying ["secret"]'
    assert lines[5] == '    to be read at "/run/things/ab12\\n9-0: x"'
    (tmp_path / "14-ab12cd34.json").unlink()
    assert main(["held", str(tmp_path / "none")]) == 2
    assert "not a directory" in capsys.readouterr().err


def test_an_answer_is_a_file_of_the_messages_name_that_holds_who_answers(tmp_path: Path, capsys) -> None:
    shown(tmp_path, 7)
    shown(tmp_path, 8, "ffffffff")
    assert main(["held", str(tmp_path), "--approve", "7-ab12cd34", "--as", "andrii"]) == 0
    assert "7-ab12cd34.approve: the run takes it" in capsys.readouterr().out
    assert (tmp_path / "7-ab12cd34.approve").read_bytes() == b"andrii\n"
    assert main(["held", str(tmp_path), "--reject", "8-ffffffff", "--as", "op-2@desk"]) == 0
    assert (tmp_path / "8-ffffffff.reject").read_text(encoding="utf-8") == "op-2@desk\n"
    # Nothing is left of the writing but the answers.
    assert sorted(p.name for p in tmp_path.iterdir() if not p.name.endswith(".json")) == [
        "7-ab12cd34.approve",
        "8-ffffffff.reject",
    ]
    capsys.readouterr()
    for args, why in [
        (["--approve", "7-ab12cd34", "--as", "andrii"], "has an answer already"),
        (["--reject", "7-ab12cd34", "--as", "andrii"], "has an answer already"),
        (["--approve", "9-ab12cd34", "--as", "andrii"], "no message is held there as 9-ab12cd34"),
        # The number alone names no message: the numbers begin again with every run.
        (["--approve", "8", "--as", "andrii"], "named as its file is"),
        (["--approve", "8-eeeeeeee", "--as", "andrii"], "no message is held there as 8-eeeeeeee"),
        (["--approve", "../8-ffffffff", "--as", "andrii"], "named as its file is"),
        (["--approve", "8-ffffffff"], "needs --as"),
        (["--as", "andrii"], "--as goes with"),
    ]:
        assert main(["held", str(tmp_path), *args]) == 2, args
        assert why in capsys.readouterr().err, args
    (tmp_path / "7-ab12cd34.approve").unlink()
    for name in ["", " ", "a b", "a/b", "x" * 65, "a\nb", "a:b", "andrii\n", "Оператор", "\u3164", "ope\u0301"]:
        with pytest.raises(ScriptError, match="a name to answer under"):
            held.answer(tmp_path, "7-ab12cd34", "approve", name)
    with pytest.raises(ScriptError, match="an answer is one of"):
        held.answer(tmp_path, "7-ab12cd34", "drop", "andrii")
    assert held.is_operator_name("a.b@c_d-1") and held.is_operator_name("x" * 64) and not held.is_operator_name(7)
    assert not list(tmp_path.glob("*.approve")) and not list(tmp_path.glob(".*"))


def test_another_body_is_put_in_a_held_messages_place_with_a_file_that_says_who_and_what(tmp_path, capsys) -> None:
    shown(tmp_path, 7)
    body = tmp_path / "body.json"
    # As an editor on Windows may save it: with a mark at its beginning.
    body.write_text('\ufeff{"text": "it says\\u001b \u043b\u0438\u0448\u0435 this"}', encoding="utf-8")
    args = ["held", str(tmp_path), "--replace", "7-ab12cd34", "--as", "andrii", "--body", str(body)]
    assert main(args) == 0
    assert "7-ab12cd34.replace: the run takes it" in capsys.readouterr().out
    written = (tmp_path / "7-ab12cd34.replace").read_bytes()
    # Who and what, and nothing else; whole, on one line.
    assert written.endswith(b"}\n") and written.count(b"\n") == 1
    assert json.loads(written) == {"as": "andrii", "body": {"text": "it says\x1b \u043b\u0438\u0448\u0435 this"}}
    assert sorted(p.name for p in tmp_path.iterdir()) == ["7-ab12cd34.json", "7-ab12cd34.replace", "body.json"]
    # One answer at a time, of whatever kind.
    assert main(["held", str(tmp_path), "--approve", "7-ab12cd34", "--as", "andrii"]) == 2
    assert main(args) == 2
    assert capsys.readouterr().err.count("has an answer already") == 2
    (tmp_path / "7-ab12cd34.replace").unlink()
    # A file that waits to be written out has no body to put another in the place of.
    thing = {"hold": 9, "file_out": "report.md", "from": "writer", "type": "text/markdown", "size": 20}
    (tmp_path / "9-ab12cd34.json").write_text(json.dumps(thing), encoding="utf-8")
    assert main([*args[:2], "--replace", "9-ab12cd34", "--as", "andrii", "--body", str(body)]) == 2
    assert "nothing is put in its place" in capsys.readouterr().err
    most = 256 << 10
    deep = lambda levels: "[" * levels + "]" * levels  # noqa: E731
    for content, why in [
        ("[1]", "a body: a table"),
        ('"text"', "a body: a table"),
        ("{", "not a file of JSON"),
        # Said twice, whichever a reader would keep.
        ('{"text": "a", "text": "b"}', "a key is there twice"),
        ('{"list": [{"a": 1, "a": 2}]}', "a key is there twice"),
        # What the kernel would refuse, or the run not read, is not written to stand there unanswered.
        ('{"n": NaN}', "not one the kernel takes"),
        ('{"n": 1.5}', "not one the kernel takes"),
        ('{"n": 1e3}', "not one the kernel takes"),
        ('{"n": ' + str(1 << 63) + "}", "not one the kernel takes"),
        ('{"n": -' + str((1 << 63) + 1) + "}", "not one the kernel takes"),
        ('{"n": ' + "9" * 400 + "}", "not one the kernel takes"),
        ('{"n": ' + deep(65) + "}", "not one the kernel takes"),
        ('{"n": ' + "[" * 64 + "1" + "]" * 64 + "}", "not one the kernel takes"),
        ('{"n": ' + deep(100_000) + "}", "not a file of JSON"),
        ('{"text": "\\ud800"}', "cannot be written as JSON"),
        ('{"text": "' + "x" * (most - 10) + '"}', "larger than a message may be"),
        (" " * (4 << 20) + "{}", "more than is read of a body's file"),
    ]:
        body.write_text(content, encoding="utf-8")
        assert main(args) == 2, content[:20]
        assert why in capsys.readouterr().err, content[:20]
    assert main([*args[:-1], str(tmp_path)]) == 2 and "not a file" in capsys.readouterr().err
    # As large as a message may be, counted as the kernel writes it and not as the file is spaced or
    # as its letters would be written out; and as deep, and with the numbers at their ends.
    for content in [
        '{ "text" :   "' + "x" * (most - 11) + '"\n}\n',
        '{"text": "' + "\u044f" * ((most - 11) // 2) + '"}',
        '{"n": '
        + deep(64)
        + ', "at": '
        + "[" * 63
        + "1"
        + "]" * 63
        + ', "low": -'
        + str(1 << 63)
        + ', "high": '
        + str((1 << 63) - 1)
        + ', "none": null}',
        "{}",
    ]:
        body.write_text(content, encoding="utf-8")
        assert main(args) == 0, content[:20]
        taken = json.loads((tmp_path / "7-ab12cd34.replace").read_bytes())
        assert taken == {"as": "andrii", "body": json.loads(content)}
        (tmp_path / "7-ab12cd34.replace").unlink()
    # An answer that is there is said to be, and what to do if the run left it.
    (tmp_path / "7-ab12cd34.replace").write_text("{}", encoding="utf-8")
    assert main(args) == 2 and "has to be removed first" in capsys.readouterr().err
    (tmp_path / "7-ab12cd34.replace").unlink()
    # A thing takes no body, not an empty one either.
    assert main([*args[:2], "--replace", "9-ab12cd34", "--as", "andrii", "--body", str(body)]) == 2
    assert "nothing is put in its place" in capsys.readouterr().err
    for wrong, why in [
        (["--replace", "7-ab12cd34", "--as", "andrii"], "--replace goes with --body"),
        (["--approve", "7-ab12cd34", "--as", "andrii", "--body", str(body)], "--replace goes with --body"),
        (["--body", str(body)], "--replace goes with --body"),
        (["--replace", "7-ab12cd34", "--body", str(body)], "needs --as"),
        (["--replace", "7-ab12cd34", "--as", "andrii", "--body", str(tmp_path / "none.json")], "not a file"),
    ]:
        assert main(["held", str(tmp_path), *wrong]) == 2, wrong
        assert why in capsys.readouterr().err, wrong
    with pytest.raises(ScriptError, match="a body goes with replace"):
        held.answer(tmp_path, "7-ab12cd34", "approve", "andrii", {"text": "x"})
    assert not list(tmp_path.glob("*.replace")) and not list(tmp_path.glob(".*"))


def test_a_file_the_run_removes_while_it_is_listed_is_passed_over(tmp_path: Path, monkeypatch) -> None:
    shown(tmp_path, 1)
    shown(tmp_path, 2)
    stat = Path.stat

    def gone(self: Path, **more):
        if self.name.startswith("1-") and self.suffix == ".json":
            raise FileNotFoundError(self)
        return stat(self, **more)

    monkeypatch.setattr(Path, "stat", gone)
    assert [stem for _, stem, _ in held.held(tmp_path)] == ["2-ab12cd34"]


def test_a_run_packed_from_toml_names_where_what_is_held_is_shown(tmp_path: Path, capsys) -> None:
    (tmp_path / "policy.toml").write_text("version = 1\n", encoding="utf-8")
    (tmp_path / "a.toml").write_text('[actor]\nid = "a"\nclass = "tool"\n', encoding="utf-8")
    run = 'policy = "policy.toml"\njournal = "j.pala"\n{held}\n[watchdog]\ndir = "watch"\nsilence_ms = 2000\n'
    run += '[[actor]]\nmanifest = "a.toml"\nprogram = "x"\n'
    (tmp_path / "run.toml").write_text(run.format(held='held = "held"'), encoding="utf-8")
    assert main(["pack", str(tmp_path / "run.toml"), "-o", str(tmp_path / "run.json")]) == 0
    assert json.loads((tmp_path / "run.json").read_text(encoding="utf-8"))["held"] == "held"
    capsys.readouterr()
    for wrong in ("held = 5", 'held = ""', "held = true"):
        (tmp_path / "run.toml").write_text(run.format(held=wrong), encoding="utf-8")
        assert main(["pack", str(tmp_path / "run.toml"), "-o", str(tmp_path / "again.json")]) == 2
        assert "'held' is a directory" in capsys.readouterr().err
    # So with where the texts a run keeps to be read are.
    (tmp_path / "run.toml").write_text(run.format(held='knowledge = "knowledge"'), encoding="utf-8")
    assert main(["pack", str(tmp_path / "run.toml"), "-o", str(tmp_path / "run.json")]) == 0
    assert json.loads((tmp_path / "run.json").read_text(encoding="utf-8"))["knowledge"] == "knowledge"
    for wrong in ("knowledge = 5", 'knowledge = ""'):
        (tmp_path / "run.toml").write_text(run.format(held=wrong), encoding="utf-8")
        assert main(["pack", str(tmp_path / "run.toml"), "-o", str(tmp_path / "again.json")]) == 2
        assert "'knowledge' is a directory" in capsys.readouterr().err


def test_an_operator_vouches_with_a_file_that_names_the_marks_taken_off(tmp_path: Path, capsys) -> None:
    shown(tmp_path, 7, labels=["secret", "untrusted:@in"], may_vouch=["secret"])
    shown(tmp_path, 8, "ffffffff", labels=["secret"])
    shown(tmp_path, 9, "eeeeeeee", file_out="a.txt", labels=["secret"], may_vouch=["secret"], thing="/t/x")
    assert main(["held", str(tmp_path)]) == 0
    out = capsys.readouterr().out
    assert out.count('    one who vouches for it may take off ["secret"]') == 2
    args = ["held", str(tmp_path), "--vouch", "7-ab12cd34", "--as", "andrii", "--off", "secret"]
    assert main(args) == 0
    assert "7-ab12cd34.vouch: the run takes it" in capsys.readouterr().out
    assert json.loads((tmp_path / "7-ab12cd34.vouch").read_bytes()) == {"as": "andrii", "off": ["secret"]}
    assert main(args) == 2
    assert "has an answer already" in capsys.readouterr().err
    (tmp_path / "7-ab12cd34.vouch").unlink()
    assert main([*args[:2], "--vouch", "9-eeeeeeee", "--as", "andrii", "--off", "secret"]) == 0
    capsys.readouterr()
    for more, said in [
        (["--vouch", "7-ab12cd34", "--as", "andrii"], "--vouch goes with --off"),
        (["--approve", "7-ab12cd34", "--as", "andrii", "--off", "secret"], "--vouch goes with --off"),
        (["--off", "secret"], "--vouch goes with --off"),
        (["--vouch", "7-ab12cd34", "--off", "secret"], "needs --as"),
        (["--vouch", "7-ab12cd34", "--as", "andrii", "--off", "secret", "secret"], "each once"),
        (["--vouch", "7-ab12cd34", "--as", "andrii", "--off", ""], "a text"),
        (["--vouch", "7-ab12cd34", "--as", "andrii", "--off", "x" * 1025], "a text"),
        (
            ["--vouch", "7-ab12cd34", "--as", "andrii", "--off", "secret", "untrusted:@in"],
            '["untrusted:@in"] cannot be taken off it: those that can are ["secret"]',
        ),
        (["--vouch", "8-ffffffff", "--as", "andrii", "--off", "secret"], "its rule lets none be"),
        (["--as", "andrii"], "--as goes with --approve, --reject, --replace or --vouch"),
    ]:
        assert main([*args[:2], *more]) == 2, more
        assert said in capsys.readouterr().err, more
    for off in ([], None, "secret", [5], [["secret"]], ["s"] * 2, [str(n) for n in range(65)]):
        with pytest.raises(ScriptError):
            held.answer(tmp_path, "7-ab12cd34", "vouch", "andrii", off=off)
    with pytest.raises(ScriptError, match="marks to take off go with vouch"):
        held.answer(tmp_path, "7-ab12cd34", "approve", "andrii", off=["secret"])
    with pytest.raises(ScriptError, match="cannot be written as JSON"):
        shown(tmp_path, 6, "dddddddd", labels=["\ud800"], may_vouch=["\ud800"])
        held.answer(tmp_path, "6-dddddddd", "vouch", "andrii", off=["\ud800"])
    assert sorted(p.name for p in tmp_path.iterdir() if not p.name.endswith(".json")) == ["9-eeeeeeee.vouch"]
