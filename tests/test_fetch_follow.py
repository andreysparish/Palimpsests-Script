"""A fetch that a program follows: it ends when that program wants the file no longer."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from palimpsests_script import fetch
from palimpsests_script.cli import main
from palimpsests_script.fetch import Answer

FILE = b"GGUF" + bytes(range(256)) * 40
SHA = hashlib.sha256(FILE).hexdigest()
URL = "https://models.example.org/org/toy/resolve/main/toy.gguf"


class Told:
    """A web that answers as it was told to."""

    def __init__(self, answers: dict[str, Answer]) -> None:
        self.answers = answers

    def ask(self, url: str) -> Answer:
        return self.answers[url]


def whole() -> Answer:
    return Answer(200, {"content-length": str(len(FILE))}, iter([FILE[:1000], FILE[1000:]]))


def test_a_fetch_that_is_followed_ends_when_its_input_does_and_keeps_nothing(
    tmp_path: Path, monkeypatch, capsys
) -> None:
    import threading
    import time

    from palimpsests_script import cli

    policy = tmp_path / "fetch.toml"
    policy.write_text('version = 1\nallow = true\nhosts = ["models.example.org"]\n')
    ended = threading.Event()

    def slowly() -> object:
        yield FILE[:1000]
        # The one that follows it wants it no longer; the next piece finds that out.
        ended.set()
        time.sleep(0.3)
        yield FILE[1000:]

    monkeypatch.setattr(cli, "_input_ends", lambda: ended.wait(10))
    monkeypatch.setattr(fetch, "TheWeb", lambda: Told({URL: Answer(200, {}, slowly())}))
    asked = [
        "fetch",
        URL,
        "--to",
        str(tmp_path),
        "--policy",
        str(policy),
        "--sha256",
        SHA,
        "--json",
        "--until-input-ends",
    ]
    assert main(asked) == 2
    said = [json.loads(line) for line in capsys.readouterr().out.splitlines()]
    assert said[-1] == {"is": "stopped"} and all(one["is"] != "fetched" for one in said)
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetch.toml", "fetched.jsonl"]
    # With its input open to the end, it is fetched as any.
    ended.clear()
    monkeypatch.setattr(fetch, "TheWeb", lambda: Told({URL: whole()}))
    assert main(asked) == 0
    assert json.loads(capsys.readouterr().out.splitlines()[-1])["is"] == "fetched"
    ended.set()
