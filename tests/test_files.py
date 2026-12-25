"""Files: what comes into a run from outside as a file, and what leaves it as one."""

from __future__ import annotations

import hashlib
from dataclasses import replace

import pytest

from conftest import build
from palimpsests_script import JournalUnavailable, PolicyDenied, ScriptError, check, parse_manifest, parse_policy
from palimpsests_script import journal as j
from palimpsests_script.kernel import INTAKE
from palimpsests_script.model import MAX_OUT_NAME, beside, is_file_name, is_out_name


def d(n: int) -> str:
    return hashlib.sha256(f"file {n}".encode()).hexdigest()


ACTORS = [
    {"actor": {"id": "worker", "class": "deliberative"}, "ports": {"in": {"f": "file/1"}}},
    {"actor": {"id": "other", "class": "deliberative"}, "ports": {}},
]

POLICY = {
    "version": 1,
    "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
    "allow": {
        "file_in": [{"to": "worker", "schema": "file/1", "types": "text/*", "max_bytes": 100}],
        "file_out": [{"actor": "worker", "types": "text/*", "max_bytes": 50}],
    },
    "stop": [{"when": {"budget": "files_out", "over": 50, "window_ms": 1000}, "target": "@all", "level": "pause"}],
}


@pytest.fixture
def files():
    kernel, journal = build(POLICY, ACTORS)
    kernel.start()
    return kernel, journal


def kinds(journal) -> list[str]:
    return [event.kind for event in journal.events]


def reasons(journal) -> list[str]:
    return [event.fields["reason"] for event in journal.events if event.kind == j.DENIED]


def test_what_a_file_may_be_named():
    good = ("a", "a.txt", ".hidden", "звіт.md", "a b", "x" * 255, "config", "com10", "a.b.c")
    assert all(is_file_name(name) for name in good)
    wrong = ("", ".", "..", "a/b", "a\\b", "a:b", "a.", "a ", "x" * 256, "я" * 128, "a\nb", "a\x7fb", "a*", "a?")
    assert not any(is_file_name(name) for name in wrong)
    devices = ("con", "CON", "nul.txt", "Aux.tar.gz", "com1", "LPT9.x", "conin$", "COM0", "con.fig")
    assert not any(is_file_name(name) for name in devices)
    assert not any(is_file_name(name) for name in (7, None, b"a", "\ud800"))
    # A device's name with spaces after it or a small digit, and what is not seen in a name.
    assert not any(is_file_name(name) for name in ("NUL .txt", "con  ", "com\u00b9", "LPT\u00b3.x"))
    unseen = ("a\u202eb", "a\u200bb", "\ufeffa", "a\u2028b", "a\u00adb", "a\u2066b", "a\u061cb", "a\ufffab")
    assert not any(is_file_name(name) for name in unseen)
    assert all(is_file_name(name) for name in ("con\u0131n$", "COM\u0663", "a\u00a0b", "a\u2027b", "a\u202fb"))


def test_what_a_file_written_out_may_be_named():
    assert all(is_out_name(name) for name in ("a", "report.md", "x" * MAX_OUT_NAME, "a.b-c~d e"))
    wrong = ("", ".hidden", ".a.leaving", "-rf", "~a", " a", "x" * (MAX_OUT_NAME + 1), "ю" * 101, "nul", "a/b", 7)
    assert not any(is_out_name(name) for name in wrong)


def test_a_name_beside_a_name():
    assert beside("report.md", 1) == "report.md" and beside("report.md", 2) == "report.2.md"
    assert beside("report", 3) == "report.3" and beside(".profile", 2) == ".profile.2"
    assert beside("a.tar.gz", 2) == "a.tar.2.gz" and beside("a.", 2) == "a.2."


def test_a_file_comes_in_and_goes_out(files):
    kernel, journal = files
    assert kernel.arrive("notes.md", d(1), "text/markdown", 20) == "worker"
    entered = journal.events[-1]
    assert entered.kind == j.THING_ENTERED and entered.fields["to"] == "worker" and entered.fields["rule"] == 0
    with pytest.raises(PolicyDenied, match="not held"):
        kernel.emit("worker", "copy.md", d(1))
    message = kernel.recv("worker")
    assert (message.sender, message.body) == (INTAKE, {"name": "notes.md", "file": d(1)})
    assert kernel.holds("worker", d(1)) and kernel.held(d(1))
    assert kernel.emit("worker", "copy.md", d(1)) == "copy.md"
    left = journal.events[-1]
    assert left.kind == j.THING_LEFT and left.fields["labels"] == [f"untrusted:{INTAKE}"]
    assert left.fields["as"] == "copy.md" and left.fields["type"] == "text/markdown"


def test_a_file_that_may_not_come_in_is_refused_on_the_record(files):
    kernel, journal = files
    refused = [
        ("a/b", d(1), "text/plain", 1),
        ("a.txt", d(1), "text", 1),
        ("a.txt", d(1), "text/plain", -1),
        ("a.txt", d(1), "text/plain", True),
        ("a.txt", d(1), "image/png", 1),
        ("a.txt", d(1), "text/plain", 101),
        ("a.txt", "", "text/plain", 1),
    ]
    for one in refused:
        with pytest.raises(PolicyDenied):
            kernel.arrive(*one)
    said = [
        "not named as one file is",
        "type is not a media type",
        "size is not one a thing can have",
        "size is not one a thing can have",
        "no rule allows it",
        "no rule allows it",
        "not named by a digest",
    ]
    assert reasons(journal) == said
    kernel.arrive("a.txt", d(1), "text/plain", 1)
    with pytest.raises(PolicyDenied, match="another size"):
        kernel.arrive("b.txt", d(1), "text/plain", 2)
    with pytest.raises(PolicyDenied, match="another type"):
        kernel.arrive("b.md", d(1), "text/markdown", 1)
    # What the run holds for whoever it is for, no actor holds.
    assert kernel.held(d(1)) and not kernel.holds(INTAKE, d(1)) and not kernel.holds("worker", d(1))
    for one in ((7, d(1), "text/plain", 1), ("a", None, "text/plain", 1), ("a", d(1), b"text/plain", 1)):
        with pytest.raises(ScriptError, match="are text"):
            kernel.arrive(*one)
    assert kinds(journal).count(j.THING_ENTERED) == 1


def test_what_may_not_leave_is_refused(files):
    kernel, journal = files
    kernel.arrive("a.txt", d(1), "text/plain", 51)
    kernel.recv("worker")
    for name in ("", "a/b", "x" * (MAX_OUT_NAME + 1), "nul", ".a", "-a", "~a", " a"):
        with pytest.raises(PolicyDenied, match="not named as a file written out"):
            kernel.emit("worker", name, d(1))
    with pytest.raises(PolicyDenied, match="larger"):
        kernel.emit("worker", "a.txt", d(1))
    with pytest.raises(PolicyDenied, match="not held"):
        kernel.emit("worker", "a.txt", d(2))
    assert j.THING_LEFT not in kinds(journal)


class Leaving:
    """A journal that fails when asked to make a file ready, or to let it be seen."""

    def __init__(self, inner, fail: str):
        self.inner, self.fail = inner, fail
        self.append = inner.append

    def leave(self, actor: str, digest: str, name: str) -> str:
        if self.fail == "leave":
            raise OSError("no room")
        return name

    def left_as(self, written: str) -> None:
        if self.fail == "left_as":
            raise OSError("no room")


@pytest.mark.parametrize("fail", ["leave", "left_as"])
def test_a_file_that_cannot_be_written_out_stops_the_run(fail):
    from palimpsests_script import MemoryJournal

    inner = MemoryJournal()
    kernel, _ = build(POLICY, ACTORS, journal=Leaving(inner, fail))
    kernel.start()
    kernel.arrive("a.txt", d(1), "text/plain", 1)
    kernel.recv("worker")
    with pytest.raises(JournalUnavailable, match="could not write a thing out"):
        kernel.emit("worker", "a.txt", d(1))
    # It is on the record as left only if it was made ready.
    assert (j.THING_LEFT in [event.kind for event in inner.events]) == (fail == "left_as")
    with pytest.raises(JournalUnavailable):
        kernel.arrive("b.txt", d(2), "text/plain", 1)


def test_rules_for_files_are_checked():
    policy = parse_policy(POLICY)
    manifests = [parse_manifest(a) for a in ACTORS]
    assert check(policy, manifests) == []
    assert policy.digest() != parse_policy({**POLICY, "allow": {}}).digest()
    spoilt_in = replace(policy, files_in=(replace(policy.files_in[0], max_bytes=0),))
    spoilt_out = replace(policy, files_out=(replace(policy.files_out[0], types=frozenset({"text"})),))
    for spoilt in (spoilt_in, spoilt_out):
        assert [finding.code for finding in check(spoilt, manifests)] == ["bad-rule"]
