"""A model's file fetched from the network under a policy of its own."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest

from palimpsests_script import fetch
from palimpsests_script.cli import main
from palimpsests_script.errors import ScriptError
from palimpsests_script.fetch import Answer, FetchPolicy, FetchRefused

FILE = b"GGUF" + bytes(range(256)) * 40
SHA = hashlib.sha256(FILE).hexdigest()
URL = "https://models.example.org/org/toy/resolve/main/toy.gguf"
POLICY = FetchPolicy(True, ("models.example.org",), ("cdn.example.net",), 10**9, True)


class Told:
    """A web that answers as it was told to, and keeps what it was asked."""

    def __init__(self, answers: dict[str, Answer]) -> None:
        self.answers = answers
        self.asked: list[str] = []
        self.closed = 0

    def ask(self, url: str) -> Answer:
        self.asked.append(url)
        answer = self.answers[url]
        return Answer(answer.status, answer.headers, answer.body, self._close)

    def _close(self) -> None:
        self.closed += 1


def whole(data: bytes = FILE, length: int | None = None, at_once: int = 1000) -> Answer:
    said = {} if length == -1 else {"content-length": str(len(data) if length is None else length)}
    return Answer(200, said, iter([data[at : at + at_once] for at in range(0, len(data), at_once)]))


def sent_on(to: str, status: int = 302) -> Answer:
    return Answer(status, {"location": to}, iter(()))


def logged(line: str) -> tuple[str, dict]:
    """A line of the log: what kind it is, and what it says."""
    said = json.loads(line)
    return said.pop("kind"), {key: value for key, value in said.items() if key not in ("seq", "ts_ns")}


def refused(tmp_path: Path, web: Told, url: str = URL, policy: FetchPolicy = POLICY, **given) -> str:
    given.setdefault("sha256", SHA)
    with pytest.raises(FetchRefused) as told:
        fetch.fetch(url, tmp_path, policy, web=web, **given)
    # Nothing is left of what was refused but the line that says so.
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl"]
    last = logged((tmp_path / "fetched.jsonl").read_text().splitlines()[-1])
    assert last[0] == "fetch_refused" and last[1]["why"] == str(told.value)
    # The address is written in plain letters, and without what follows a `?`.
    assert last[1]["url"].isascii() and "?" not in last[1]["url"] and len(last[1]["url"]) <= 1000
    assert last[1]["url"].startswith(url.split("?")[0][:20].encode("ascii", "backslashreplace").decode())
    return str(told.value)


def test_a_file_is_fetched_held_against_its_sha256_and_written_down_twice(tmp_path: Path) -> None:
    web = Told({URL: whole()})
    seen: list[tuple[int, int | None]] = []
    fetched = fetch.fetch(URL, tmp_path, POLICY, sha256=SHA.upper(), web=web, told=lambda *at: seen.append(at))
    assert fetched.file == tmp_path / "toy.gguf" and fetched.file.read_bytes() == FILE
    assert (fetched.size, fetched.sha256, fetched.pinned) == (len(FILE), SHA, True)
    assert fetched.hosts == ("models.example.org",)
    assert seen[-1] == (len(FILE), len(FILE)) and len(seen) == 11
    origin = json.loads((tmp_path / "toy.gguf.origin.json").read_text())
    assert origin == fetched.origin() and origin["url"] == URL and origin["sha256"] == SHA
    assert logged((tmp_path / "fetched.jsonl").read_text()) == ("model_fetched", origin)
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl", "toy.gguf", "toy.gguf.origin.json"]
    assert web.asked == [URL]
    # It is not written over: not the file, and not what says where it came from.
    again = Told({URL: whole()})
    with pytest.raises(FetchRefused, match="there already"):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=again)
    assert again.asked == []
    (tmp_path / "toy.gguf").unlink()
    with pytest.raises(FetchRefused, match="there already"):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=again)
    assert again.asked == []


def test_nothing_is_fetched_unless_the_policy_allows_it(tmp_path: Path) -> None:
    web = Told({URL: whole()})
    for policy in (FetchPolicy(), FetchPolicy(False, ("models.example.org",))):
        assert "does not allow" in refused(tmp_path, web, policy=policy)
    assert "does not name" in refused(tmp_path, web, policy=FetchPolicy(True, ("other.example.org",)))
    # A host a fetch may be sent on to is not one it may be asked of.
    assert "does not name" in refused(tmp_path, web, url="https://cdn.example.net/toy.gguf")
    # Pinned unless the policy says otherwise.
    assert "given beforehand" in refused(tmp_path, web, sha256=None)
    assert "64 of the digits" in refused(tmp_path, web, sha256="abc")
    assert web.asked == []
    loose = FetchPolicy(True, ("models.example.org",), (), 10**9, False)
    fetched = fetch.fetch(URL, tmp_path, loose, web=web)
    assert not fetched.pinned and fetched.sha256 == SHA and fetched.origin()["pinned"] is False


@pytest.mark.parametrize(
    ("url", "why"),
    [
        ("http://models.example.org/toy.gguf", "not an https address"),
        ("ftp://models.example.org/toy.gguf", "not an https address"),
        ("file:///etc/passwd", "not an https address"),
        ("https://someone:word@models.example.org/toy.gguf", "a name or a password"),
        ("https://user@models.example.org/toy.gguf", "a name or a password"),
        ("https://models.example.org:8443/toy.gguf", "a port of its own"),
        ("https://models.example.org:x/toy.gguf", "not an address"),
        ("https://MODELS.example.org.evil.test/toy.gguf", "does not name"),
        ("https://evil.test/models.example.org/toy.gguf", "does not name"),
        ("https://models.example.org@evil.test/toy.gguf", "a name or a password"),
        ("https://[::1]/toy.gguf", "no host by a plain name"),
        ("https://127.0.0.1/toy.gguf", "no host by a plain name"),
        ("https://127.1/toy.gguf", "no host by a plain name"),
        ("https://models.example.org../toy.gguf", "no host by a plain name"),
        ("https://models.exa\tmple.org/toy.gguf", "in plain letters"),
        ("https://models.example.org/toy\n.gguf", "in plain letters"),
        ("https://models.example.org/t\u00e9.gguf", "in plain letters"),
        ("https://\u212aodels.example.org/toy.gguf", "in plain letters"),
        ("https://models.example.org/\udcff.gguf", "in plain letters"),
        ("https://models.example.org/a b.gguf", "in plain letters"),
        (" https://models.example.org/toy.gguf", "in plain letters"),
        ("HTTPS://models.example.org/toy.gguf", "in plain letters"),
        ("https://models.example.org/com0.gguf", "not a name"),
        ("https:///toy.gguf", "no host by a plain name"),
        ("https://models.example.org/toy.txt", "does not end as a model's file does"),
        ("https://models.example.org/", "not a name"),
        ("https://models.example.org/..%2F..%2Fescape.gguf", "not a name"),
        ("https://models.example.org/%2e%2e/.hidden.gguf", "not a name"),
        ("https://models.example.org/nul.gguf", "not a name"),
        ("https://models.example.org/" + "a" * 5000 + ".gguf", "longer than an address"),
    ],
)
def test_an_address_that_is_not_one_to_fetch_from_is_never_asked(tmp_path: Path, url: str, why: str) -> None:
    web = Told({})
    assert why in refused(tmp_path, web, url=url)
    assert web.asked == []


def test_the_host_is_named_whole_whatever_its_letters(tmp_path: Path) -> None:
    web = Told({"https://Models.Example.ORG./toy.gguf": whole()})
    fetched = fetch.fetch("https://Models.Example.ORG./toy.gguf", tmp_path, POLICY, sha256=SHA, web=web)
    assert fetched.hosts == ("models.example.org",)


def test_a_name_can_be_given_and_is_held_to_the_same(tmp_path: Path) -> None:
    url = "https://models.example.org/download?id=7"
    web = Told({url: whole()})
    assert "give one with --name if it is one" in refused(tmp_path, web, url=url)
    for name in ("../up.gguf", "a/b.gguf", "a\\b.gguf", ".hidden.gguf", "COM1.gguf", "x.gguf.", "x.exe", ""):
        refused(tmp_path, web, url=url, name=name)
    assert web.asked == []
    fetched = fetch.fetch(url, tmp_path, POLICY, sha256=SHA, name="Toy-1.Q4_K_M.GGUF", web=web)
    assert fetched.file.name == "Toy-1.Q4_K_M.GGUF"


def test_every_step_it_is_sent_on_is_held_against_the_policy(tmp_path: Path) -> None:
    cdn = "https://cdn.example.net/blob/abc?sig=1"
    web = Told({URL: sent_on(cdn), cdn: whole()})
    fetched = fetch.fetch(URL, tmp_path / ".", POLICY, sha256=SHA, web=web)
    assert fetched.hosts == ("models.example.org", "cdn.example.net") and web.asked == [URL, cdn]
    # What says where it came from holds the address that was asked, not the one it was sent on to.
    assert "sig=1" not in (tmp_path / "toy.gguf.origin.json").read_text()
    assert "sig=1" not in (tmp_path / "fetched.jsonl").read_text()
    for path in list(tmp_path.iterdir()):
        path.unlink()
    # A place by its own host, as the host says it.
    near = "https://models.example.org/blob/abc"
    web = Told({URL: sent_on("/blob/abc", 307), near: whole()})
    assert fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=web).hosts == ("models.example.org",)
    for path in list(tmp_path.iterdir()):
        path.unlink()
    for to, why in [
        ("https://evil.test/toy.gguf", "does not name"),
        ("http://cdn.example.net/blob", "not an https address"),
        ("//evil.test/blob", "does not name"),
        ("file:///etc/passwd", "not an https address"),
        ("https://u:p@cdn.example.net/blob", "a name or a password"),
        ("https://cdn.example.net:444/blob", "a port of its own"),
        ("javascript:alert(1)", "not an https address"),
        ("https://cdn.example.net/\u00e9", "in plain letters"),
    ]:
        web = Told({URL: sent_on(to)})
        assert why in refused(tmp_path, web) and web.asked == [URL]
        (tmp_path / "fetched.jsonl").unlink()
    web = Told({URL: Answer(302, {}, iter(()))})
    assert "to nowhere" in refused(tmp_path, web)
    (tmp_path / "fetched.jsonl").unlink()
    # An address with no host in it is a place at the same host, however it looks.
    same = "https://models.example.org/org/toy/resolve/main/evil.test/toy.gguf"
    web = Told({URL: sent_on("https:evil.test/toy.gguf"), same: whole()})
    assert fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=web).hosts == ("models.example.org",)
    for path in list(tmp_path.iterdir()):
        path.unlink()
    # Round and round is not followed for ever.
    web = Told({URL: sent_on(URL)})
    assert "more than 5 times" in refused(tmp_path, web) and len(web.asked) == 6


def test_what_comes_is_held_to_what_was_said_of_it(tmp_path: Path) -> None:
    small = FetchPolicy(True, ("models.example.org",), (), 10**9, True)
    assert "is not the file that was asked for" in refused(tmp_path, Told({URL: whole(FILE + b"x")}), policy=small)
    assert "cut short" in refused(tmp_path, Told({URL: whole(length=len(FILE) + 1)}))
    assert "more came than the host said" in refused(tmp_path, Told({URL: whole(length=len(FILE) - 1)}))
    assert "nothing came" in refused(tmp_path, Told({URL: whole(b"", length=-1)}))
    assert "not a number" in refused(tmp_path, Told({URL: Answer(200, {"content-length": "-5"}, iter(()))}))
    for status in (204, 206, 300, 304, 305, 401, 403, 404, 500):
        assert f"answered {status}" in refused(tmp_path, Told({URL: Answer(status, {}, iter([FILE]))}))
    # No larger than the policy takes: by what the host says, and by what comes when it says nothing.
    tight = FetchPolicy(True, ("models.example.org",), (), len(FILE) - 1, True)
    web = Told({URL: whole()})
    assert "more than the fetch policy takes" in refused(tmp_path, web, policy=tight)
    assert "more came than the fetch policy takes" in refused(tmp_path, Told({URL: whole(length=-1)}), policy=tight)
    exact = FetchPolicy(True, ("models.example.org",), (), len(FILE), True)
    assert fetch.fetch(URL, tmp_path, exact, sha256=SHA, web=Told({URL: whole(length=-1)})).size == len(FILE)


def test_what_stops_on_the_way_leaves_nothing(tmp_path: Path) -> None:
    def cut(error: BaseException) -> object:
        yield FILE[:100]
        raise error

    assert "stopped" in refused(tmp_path, Told({URL: Answer(200, {}, cut(FetchRefused("what was coming stopped")))}))
    # Whatever ends it: nothing half-written is left, though nothing may be said of it in the log.
    for error in (KeyboardInterrupt(), MemoryError(), OSError("the line dropped")):
        with pytest.raises(type(error)):
            fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: Answer(200, {}, cut(error))}))
        assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl"]

    def gone(count: int, length: int | None) -> None:
        raise BrokenPipeError

    with pytest.raises(BrokenPipeError):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: whole()}), told=gone)
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl"]
    assert "could not be written" not in (tmp_path / "fetched.jsonl").read_text()


def test_what_does_not_begin_as_a_models_file_is_not_kept(tmp_path: Path) -> None:
    loose = FetchPolicy(True, ("models.example.org",), (), 10**9, False)
    page = b"<!DOCTYPE html><html>Sign in to continue</html>"
    for data in (page, b"GG", b"ggml", b"\x1f\x8b\x08\x00rest"):
        why = refused(tmp_path, Told({URL: whole(data, at_once=3)}), policy=loose, sha256=None)
        assert "does not begin as a model's file does" in why
    speech = b"lmgg" + bytes(100)
    fetched = fetch.fetch(URL, tmp_path, loose, name="tiny.bin", web=Told({URL: whole(speech, at_once=1)}))
    assert fetched.file.read_bytes() == speech


def test_what_comes_too_slowly_is_not_waited_for(tmp_path: Path) -> None:
    now = [0.0]

    def drip(pieces: int, every: float, size: int) -> object:
        yield b"GGUF"
        for _ in range(pieces):
            now[0] += every
            yield bytes(size)

    slow = Told({URL: Answer(200, {}, drip(10, 59.0, 1))})
    assert "slower than 8192 bytes a second for 120 seconds" in refused(
        tmp_path,
        slow,
        policy=FetchPolicy(True, ("models.example.org",), (), 10**9, False),
        sha256=None,
        clock=lambda: now[0],
    )
    # Slow for a while and then not: only what is slow over two whole minutes is given up.
    data = b"GGUF" + bytes(8192 * 130)
    steady = Told({URL: Answer(200, {}, drip(130, 1.0, 8192))})
    loose = FetchPolicy(True, ("models.example.org",), (), 10**9, False)
    assert fetch.fetch(URL, tmp_path, loose, web=steady, clock=lambda: now[0]).size == len(data)


def test_the_file_and_what_says_where_it_came_from_are_kept_together_or_not_at_all(tmp_path: Path, monkeypatch) -> None:
    # What says where it came from appears while the file comes: neither is kept.
    def planted() -> object:
        yield FILE
        (tmp_path / "toy.gguf.origin.json").write_text("another's")

    with pytest.raises(FetchRefused, match="there already"):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: Answer(200, {}, planted())}))
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl", "toy.gguf.origin.json"]
    assert (tmp_path / "toy.gguf.origin.json").read_text() == "another's"
    (tmp_path / "toy.gguf.origin.json").unlink()

    # A link by the file's name, to nowhere, put there while the file comes: not written through.
    def linked() -> object:
        yield FILE
        (tmp_path / "toy.gguf").symlink_to(tmp_path / "elsewhere")

    if hasattr(Path, "symlink_to"):
        try:
            with pytest.raises(FetchRefused, match="there already"):
                fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: Answer(200, {}, linked())}))
        except OSError:
            pytest.skip("links cannot be made here")
        assert not (tmp_path / "elsewhere").exists()
        (tmp_path / "toy.gguf").unlink()

    # Where a file cannot have a second name it is moved, and still not over another.
    def no_second_name(*_: object) -> None:
        raise PermissionError("no links here")

    monkeypatch.setattr(fetch.os, "link", no_second_name)
    fetched = fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: whole()}))
    assert (
        fetched.file.read_bytes() == FILE and json.loads(fetch.origin_file(fetched.file).read_text())["sha256"] == SHA
    )
    assert sorted(path.name for path in tmp_path.iterdir()) == ["fetched.jsonl", "toy.gguf", "toy.gguf.origin.json"]
    with pytest.raises(FetchRefused, match="there already"):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=Told({URL: whole()}))


def test_a_log_that_cannot_be_written_is_found_before_any_host_is_asked(tmp_path: Path) -> None:
    web = Told({URL: whole()})
    with pytest.raises(FetchRefused, match="the log cannot be written"):
        fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=web, log=tmp_path / "nowhere" / "log.jsonl")
    assert web.asked == [] and list(tmp_path.iterdir()) == []
    with pytest.raises(FetchRefused, match="no such directory"):
        fetch.fetch(URL, tmp_path / "nowhere", POLICY, sha256=SHA, web=web)
    other = tmp_path / "logs"
    other.mkdir()
    fetch.fetch(URL, tmp_path, POLICY, sha256=SHA, web=web, log=other / "log.jsonl")
    assert logged((other / "log.jsonl").read_text())[0] == "model_fetched" and not (tmp_path / "fetched.jsonl").exists()


def test_an_address_is_written_down_without_what_follows_its_question_mark(tmp_path: Path) -> None:
    url = URL + "?pass=LETMEIN&download=true#frag"
    fetched = fetch.fetch(url, tmp_path, POLICY, sha256=SHA, web=Told({url: whole()}))
    assert fetched.url == URL
    for written in ("toy.gguf.origin.json", "fetched.jsonl"):
        assert "LETMEIN" not in (tmp_path / written).read_text()


def test_a_policy_says_only_what_is_known_and_allows_nothing_unsaid(tmp_path: Path) -> None:
    assert fetch.read_policy(None) == FetchPolicy()
    # One that is named is to be there: a slip in its name is not a policy that allows nothing.
    with pytest.raises(ScriptError, match="cannot be read"):
        fetch.read_policy(tmp_path / "none.toml")
    with pytest.raises(ScriptError, match="cannot be read"):
        fetch.read_policy(tmp_path)
    marked = tmp_path / "marked.toml"
    marked.write_bytes(b"\xef\xbb\xbfversion = 1\n")
    assert fetch.read_policy(marked) == FetchPolicy()
    assert fetch.parse_policy("version = 1") == FetchPolicy()
    said = fetch.parse_policy(
        'version = 1\nallow = true\nhosts = ["huggingface.co", "huggingface.co"]\n'
        'through = ["cdn-lfs.huggingface.co"]\nat_most_gb = 3\npinned = false\n'
    )
    assert said == FetchPolicy(True, ("huggingface.co",), ("cdn-lfs.huggingface.co",), 3 * 10**9, False)
    assert said.shown()["at_most_bytes"] == 3 * 10**9
    for text in [
        "",
        "version = 2",
        "version = true",
        "version = 1.0",
        'version = 1\nhosts = ["127.0.0.1"]',
        'version = 1\nhosts = ["169.254.169.254"]',
        'version = 1\nthrough = ["0x7f.1"]',
        'version = 1\nthrough = ["example.0x7f"]',
        'version = 1\nhosts = ["huggingface.co."]',
        "version = 1\nallow = 1",
        "version = 1\nallow = true",
        "version = 1\nallow = true\nhosts = []",
        'version = 1\nhosts = "huggingface.co"',
        'version = 1\nhosts = ["*.huggingface.co"]',
        'version = 1\nhosts = ["Huggingface.co"]',
        'version = 1\nhosts = ["huggingface.co:443"]',
        'version = 1\nhosts = ["https://huggingface.co"]',
        'version = 1\nhosts = ["localhost"]',
        'version = 1\nhosts = ["huggingface.co/"]',
        'version = 1\nthrough = ["cdn..net"]',
        "version = 1\nat_most_gb = 0",
        "version = 1\nat_most_gb = 1.5",
        "version = 1\nat_most_gb = 1001",
        'version = 1\npinned = "no"',
        "version = 1\nanything = 1",
        "version = ",
    ]:
        with pytest.raises(ScriptError):
            fetch.parse_policy(text)
    file = tmp_path / "fetch.toml"
    file.write_bytes(b"\xff\xfe")
    with pytest.raises(ScriptError, match="not text"):
        fetch.read_policy(file)
    file.write_text("version = 1\n" + "# x\n" * 20000)
    with pytest.raises(ScriptError, match="longer"):
        fetch.read_policy(file)


def test_the_command_says_what_the_policy_allows_and_refuses_without_one(tmp_path: Path, capsys) -> None:
    assert main(["fetch", "--show"]) == 0
    assert json.loads(capsys.readouterr().out) == {
        "is": "policy",
        "allow": False,
        "hosts": [],
        "through": [],
        "at_most_bytes": 20 * 10**9,
        "pinned": True,
    }
    policy = tmp_path / "fetch.toml"
    policy.write_text('version = 1\nallow = true\nhosts = ["models.example.org"]\n')
    assert main(["fetch", "--show", "--policy", str(policy)]) == 0
    assert json.loads(capsys.readouterr().out)["hosts"] == ["models.example.org"]
    assert main(["fetch"]) == 2
    # --show fetches nothing, and a policy that is named and is not there is said.
    assert main(["fetch", URL, "--show", "--policy", str(policy), "--to", str(tmp_path)]) == 2
    assert "fetches nothing" in capsys.readouterr().err
    assert main(["fetch", "--show", "--policy", str(tmp_path / "slip.toml")]) == 2
    assert "cannot be read" in capsys.readouterr().err
    assert not (tmp_path / "fetched.jsonl").exists()
    assert main(["fetch", URL]) == 2
    assert "--to" in capsys.readouterr().err
    # With no policy nothing is asked of any host.
    assert main(["fetch", URL, "--to", str(tmp_path), "--sha256", SHA]) == 2
    assert "does not allow" in capsys.readouterr().err
    assert main(["fetch", URL, "--to", str(tmp_path), "--json"]) == 2
    assert json.loads(capsys.readouterr().out) == {
        "is": "refused",
        "why": "the fetch policy does not allow fetching from the network",
    }
    # Under a policy, and unpinned against it: refused before any host is asked.
    assert main(["fetch", URL, "--to", str(tmp_path), "--policy", str(policy)]) == 2
    assert "given beforehand" in capsys.readouterr().err
    lines = (tmp_path / "fetched.jsonl").read_text().splitlines()
    assert [logged(line)[0] for line in lines] == ["fetch_refused"] * 3
