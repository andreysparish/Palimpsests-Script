"""Files: what comes into a run from outside as a file, and what leaves it as one."""

from __future__ import annotations

import hashlib
import json
from dataclasses import replace

import pytest

from conftest import build
from palimpsests_script import JournalUnavailable, PolicyDenied, ScriptError, check, parse_manifest, parse_policy
from palimpsests_script import journal as j
from palimpsests_script._files import MAX_TOLD
from palimpsests_script.cli import main
from palimpsests_script.errors import PolicyError, StopLatched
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


def test_a_file_its_rule_holds_waits_for_an_operator():
    held = {**POLICY, "allow": {**POLICY["allow"], "file_out": [{**POLICY["allow"]["file_out"][0], "hold": True}]}}
    kernel, journal = build(held, ACTORS)
    kernel.start()
    kernel.arrive("notes.md", d(1), "text/markdown", 10)
    kernel.recv("worker")
    # A number, and nothing written: what waits is known as it was asked for.
    assert kernel.emit("worker", "copy.md", d(1)) == 0
    assert kinds(journal)[-1] == j.FILE_OUT_HELD and j.THING_LEFT not in kinds(journal)
    waits = {"actor": "worker", "digest": d(1), "name": "copy.md", "type": "text/markdown", "size": 10}
    assert kernel.leaving() == {0: {**waits, "labels": ["untrusted:@in"], "rule": 0}}
    # What is given is not the kernel's own: changed, it changes nothing.
    kernel.leaving()[0]["name"] = "other.md"
    assert kernel.emit("worker", "second.md", d(1)) == 1
    # Its actor lets go of it: it waits all the same, and is kept for that.
    kernel.drop_thing("worker", d(1))
    assert not kernel.holds("worker", d(1))
    # An operator is named in text, for a thing as for a message.
    for answer in (kernel.approve, kernel.reject):
        with pytest.raises(ScriptError, match="operator calls take text"):
            answer(0, 5)
    kernel.approve(0, "op-1")
    assert kinds(journal)[-2:] == [j.FILE_OUT_RELEASED, j.THING_LEFT]
    left = journal.events[-1].fields
    assert (left["name"], left["as"], left["labels"], left["rule"]) == ("copy.md", "copy.md", ["untrusted:@in"], 0)
    assert journal.events[-2].fields == {"hold": 0, "operator": "op-1"}
    kernel.reject(1, "op-2")
    assert journal.events[-1].fields == {"hold": 1, "operator": "op-2", "reason": "operator"}
    assert kernel.leaving() == {} and kinds(journal).count(j.THING_LEFT) == 1
    for answer in (kernel.approve, kernel.reject):
        with pytest.raises(ScriptError, match="no held message 1"):
            answer(1, "op-1")
    # What waits is kept by the run, though its actor lets go of it: until it is answered.
    keeps = {**held, "allow": {**held["allow"], "thing": [{"actor": "worker", "types": "text/*", "max_bytes": 100}]}}
    kernel, journal = build(keeps, ACTORS)
    kernel.start()
    kernel.put("worker", d(2), "text/plain", 10)
    assert kernel.emit("worker", "made.txt", d(2)) == 0
    kernel.drop_thing("worker", d(2))
    assert not kernel.holds("worker", d(2)) and kernel.held(d(2))
    kernel.reject(0, "op-1")
    assert not kernel.held(d(2))
    # A rule that holds is another policy than one that does not, and says so only if it does.
    assert parse_policy(held).digest() != parse_policy(POLICY).digest()
    unheld = {**POLICY, "allow": {**POLICY["allow"], "file_out": [{**POLICY["allow"]["file_out"][0], "hold": False}]}}
    assert parse_policy(unheld).digest() == parse_policy(POLICY).digest()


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


JOURNAL = "application/vnd.pala"
MADE = {"by": "journal", "makes": "text/markdown", "max_made_bytes": 50}
WITH_MADE = {
    **POLICY,
    "allow": {
        **POLICY["allow"],
        "file_in": [
            *POLICY["allow"]["file_in"],
            {"to": "worker", "schema": "file/1", "types": JOURNAL, "max_bytes": 1000, **MADE},
        ],
    },
}


@pytest.fixture
def made():
    kernel, journal = build(WITH_MADE, ACTORS)
    kernel.start()
    return kernel, journal


def test_a_file_comes_in_as_what_its_converter_made_of_it(made):
    kernel, journal = made
    assert kernel.arrive_made("run.pala", d(2), "text/markdown", 40, (d(1), JOURNAL, 900)) == "worker"
    entered = [event.fields for event in journal.events if event.kind == j.THING_ENTERED]
    assert len(entered) == 1
    told = {"by": "journal", "from_digest": d(1), "from_size": 900, "from_type": JOURNAL}
    assert told.items() <= entered[0].items()
    assert entered[0]["digest"] == d(2) and entered[0]["type"] == "text/markdown" and entered[0]["size"] == 40
    # Only what was made came in: what it was made from is nobody's.
    assert kernel.held(d(2)) and not kernel.held(d(1))
    message = kernel.recv("worker")
    assert message.body == {"name": "run.pala", "file": d(2)}
    assert kernel.holds("worker", d(2)) and not kernel.holds("worker", d(1))
    # A file with no converter to its rule says nothing of one.
    kernel.arrive("a.txt", d(3), "text/plain", 1)
    plain = [event.fields for event in journal.events if event.kind == j.THING_ENTERED][1]
    assert not {"by", "from_digest", "from_size", "from_type"} & plain.keys()


def test_what_a_converter_may_not_make_is_refused_on_the_record(made):
    kernel, journal = made
    came = (d(1), JOURNAL, 900)
    refused = [
        (kernel.arrive, ("run.pala", d(1), JOURNAL, 900)),
        (kernel.arrive_made, ("a.txt", d(2), "text/markdown", 40, (d(1), "text/plain", 5))),
        (kernel.arrive_made, ("run.pala", d(2), "text/plain", 40, came)),
        (kernel.arrive_made, ("run.pala", d(2), "text/markdown", 51, came)),
        (kernel.arrive_made, ("run.pala", d(2), "text/markdown", 40, ("x", JOURNAL, 900))),
        (kernel.arrive_made, ("run.pala", d(2), "text/markdown", 40, (d(1), JOURNAL, 1001))),
        (kernel.arrive_made, ("run.pala", d(2), "text/markdown", 40, (d(1), "pala", 900))),
        (kernel.arrive_made, ("run.pala", d(2), "text/markdown", 40, (d(1), JOURNAL, -1))),
        (kernel.arrive_made, ("run.pala", "x", "text/markdown", 40, came)),
    ]
    for call, told in refused:
        with pytest.raises(PolicyDenied):
            call(*told)
    assert reasons(journal) == [
        "is to be made into something else first, and was not",
        "is not to be made into anything else",
        "made into another type than its rule says",
        "made larger than its rule allows",
        "made from what is not named by a digest",
        "no rule allows it",
        "type is not a media type",
        "size is not one a thing can have",
        "not named by a digest",
    ]
    assert not kernel.held(d(1)) and not kernel.held(d(2))
    # As much as the rule allows is taken, and no byte more.
    assert kernel.arrive_made("run.pala", d(2), "text/markdown", 50, came) == "worker"
    for told in ((d(1), 7, 900), (None, JOURNAL, 900)):
        with pytest.raises(ScriptError, match="are text"):
            kernel.arrive_made("run.pala", d(4), "text/markdown", 40, told)
    with pytest.raises(PolicyDenied, match="size is not one"):
        kernel.arrive_made("run.pala", d(4), "text/markdown", 40, (d(1), JOURNAL, True))
    # What was made is asked about apart from what it was made of, and a refusal names the file as it came.
    with pytest.raises(PolicyDenied, match="made into what is not a media type"):
        kernel.arrive_made("run.pala", d(4), "text", 40, came)
    for size in (-1, True, (1 << 40) + 1):
        with pytest.raises(PolicyDenied, match="made with a size no thing can have"):
            kernel.arrive_made("run.pala", d(4), "text/markdown", size, came)
    last = [event.fields for event in journal.events if event.kind == j.DENIED][-1]
    assert (last["name"], last["type"], last["what"]) == ("run.pala", JOURNAL, "file")
    # What it was made from is three things, and nothing else is taken for them.
    before = len(journal.events)
    for told in ((d(1), JOURNAL), (), [d(1), JOURNAL, 900], {"digest": d(1)}, (d(1), JOURNAL, 900, 1)):
        with pytest.raises(ScriptError, match="its digest, its type and its size"):
            kernel.arrive_made("run.pala", d(4), "text/markdown", 40, told)
    assert len(journal.events) == before
    # Nothing made is still something made; and what was made may be the bytes it was made from.
    assert kernel.arrive_made("empty.pala", d(5), "text/markdown", 0, came) == "worker"
    assert kernel.arrive_made("same.pala", d(6), "text/markdown", 40, (d(6), JOURNAL, 40)) == "worker"


def test_a_file_not_taken_is_put_on_record(made):
    kernel, journal = made
    with pytest.raises(PolicyDenied, match="its converter failed"):
        kernel.refuse_file("run.pala", JOURNAL, "its converter failed")
    denied = [event.fields for event in journal.events if event.kind == j.DENIED]
    told = {"actor": INTAKE, "what": "file_told", "reason": "its converter failed", "name": "run.pala", "type": JOURNAL}
    assert denied == [told]
    # Told of a file, as a file is named and typed, in a line of plain text of no great length.
    unsound = [
        ("a/b", JOURNAL, "x"),
        ("run.pala", "pala", "x"),
        ("run.pala", JOURNAL, ""),
        ("run.pala", JOURNAL, "a\nb"),
        ("run.pala", JOURNAL, "a\x00b"),
        ("run.pala", JOURNAL, "a\x1bb"),
        ("run.pala", JOURNAL, "a\u202eb"),
        ("run.pala", JOURNAL, "x" * (MAX_TOLD + 1)),
        ("run.pala", JOURNAL, "ю" * (MAX_TOLD // 2 + 1)),
    ]
    for one in unsound:
        with pytest.raises(ScriptError, match="a line of plain text"):
            kernel.refuse_file(*one)
    with pytest.raises(PolicyDenied):
        kernel.refuse_file("run.pala", JOURNAL, "ю" * (MAX_TOLD // 2))
    assert len([event for event in journal.events if event.kind == j.DENIED]) == 2
    for told in ((7, JOURNAL, "x"), ("a", None, "x"), ("a", JOURNAL, b"x")):
        with pytest.raises(ScriptError, match="are text"):
            kernel.refuse_file(*told)
    kernel.full_stop("by hand")
    with pytest.raises(StopLatched):
        kernel.refuse_file("run.pala", JOURNAL, "its converter failed")
    assert len([event for event in journal.events if event.kind == j.DENIED]) == 2


def test_rules_that_name_a_converter_are_checked():
    policy = parse_policy(WITH_MADE)
    manifests = [parse_manifest(a) for a in ACTORS]
    assert check(policy, manifests) == []
    assert policy.files_in[1].made == ("journal", "text/markdown", 50)
    assert policy.digest() != parse_policy(POLICY).digest()
    rule = WITH_MADE["allow"]["file_in"][1]
    others = [{"by": "other"}, {"makes": "text/plain"}, {"max_made_bytes": 51}]
    digests = {policy.digest()}
    for other in others:
        changed = {
            **WITH_MADE,
            "allow": {**WITH_MADE["allow"], "file_in": [WITH_MADE["allow"]["file_in"][0], {**rule, **other}]},
        }
        digests.add(parse_policy(changed).digest())
    assert len(digests) == 4
    # All three, or none; and each what it is to be.
    wrong = [
        {"by": None},
        {"makes": None},
        {"max_made_bytes": None},
        {"by": "Journal"},
        {"by": ""},
        {"by": "a" * 65},
        {"makes": "text"},
        {"makes": "text/*"},
        {"max_made_bytes": 0},
        {"max_made_bytes": (1 << 40) + 1},
        {"max_made_bytes": True},
    ]
    for other in wrong:
        spoilt = {key: value for key, value in {**rule, **other}.items() if value is not None}
        changed = {**WITH_MADE, "allow": {**WITH_MADE["allow"], "file_in": [spoilt]}}
        with pytest.raises(PolicyError):
            parse_policy(changed)
    # What is made must be what the receiver's port takes: here an image is not text.
    spoilt = replace(
        policy, files_in=(policy.files_in[0], replace(policy.files_in[1], made=("journal", "image/png", 50)))
    )
    assert "bad-rule" in [finding.code for finding in check(spoilt, manifests)]
    shapes = [
        ("Journal", "text/markdown", 50),
        ("journal", "text", 50),
        ("journal", "text/markdown", 0),
        ("journal", 7, 50),
        ("journal", None, 50),
        ("journal", "text/markdown"),
        (),
        ("journal", "text/markdown", 50, 1),
        ("journal", "text/markdown", True),
    ]
    # A rule with a converter that is nothing is not the rule without one.
    empty = replace(policy, files_in=(policy.files_in[0], replace(policy.files_in[1], made=())))
    bare = replace(policy, files_in=(policy.files_in[0], replace(policy.files_in[1], made=None)))
    assert empty.digest() != bare.digest()
    for unsound in shapes:
        spoilt = replace(policy, files_in=(policy.files_in[0], replace(policy.files_in[1], made=unsound)))
        assert "bad-rule" in [finding.code for finding in check(spoilt, manifests)]


def test_a_packed_run_carries_its_converters(tmp_path, capsys):
    policy = (
        'version = 1\n[schema."file/1"]\nname = "str"\nfile = "thing:text/*"\n'
        '[[allow.file_in]]\nto = "only"\nschema = "file/1"\ntypes = "application/vnd.pala"\nmax_bytes = 10\n'
        'by = "journal"\nmakes = "text/markdown"\nmax_made_bytes = 10\n'
    )
    (tmp_path / "policy.toml").write_text(policy, encoding="utf-8")
    manifest = '[actor]\nid = "only"\nclass = "deliberative"\n[ports.in]\nf = "file/1"\n'
    (tmp_path / "only.toml").write_text(manifest, encoding="utf-8")
    run = 'policy = "policy.toml"\njournal = "j.pala"\n{}[watchdog]\ndir = "w"\nsilence_ms = 5000\n'
    run += '[[actor]]\nmanifest = "only.toml"\nprogram = "x"\n{}'
    file = tmp_path / "run.toml"
    good = '[converters.journal]\nprogram = "pscript-journal-text"\nwait_ms = 2000\n'
    refused = [
        ('things = "kept"\n', "", "the same ones"),
        ('things = "kept"\n', '[converters.other]\nprogram = "x"\n', "the same ones"),
        ('things = "kept"\n', good + '[converters.more]\nprogram = "x"\n', "the same ones"),
        ('things = "kept"\n', '[converters.journal]\nargs = ["x"]\n', "has 'program'"),
        ('things = "kept"\n', '[converters.journal]\nprogram = "x"\nother = 1\n', "has 'program'"),
        ('things = "kept"\n', '[converters.journal]\nprogram = "x"\nwait_ms = "1"\n', "has 'program'"),
        ('things = "kept"\n', '[converters.journal]\nprogram = "x"\nwait_ms = 99\n', "from 100 to 600000"),
        ('things = "kept"\n', '[converters.journal]\nprogram = "x"\nwait_ms = 600001\n', "from 100 to 600000"),
        ('things = "kept"\n', '[converters.journal]\nprogram = "x"\nreads = [""]\n', "has 'program'"),
        ('things = "kept"\nconverters = 7\n', "", "has 'program'"),
        ("", good, "need 'things'"),
    ]
    # What a converter is held to, where the run says: some of the three, each within its bounds.
    for bad in (
        "7",
        "{ threads = 4 }",
        "{ memory_mb = 15 }",
        '{ memory_mb = "64" }',
        "{ cpu_s = 0 }",
        "{ cpu_s = 1.5 }",
    ):
        refused.append(('things = "kept"\n', good + f"limits = {bad}\n", "'limits' (a table of 'memory_mb'"))
    refused.append(('things = "kept"\n', good + "limits = { file_mb = 4194305 }\n", "'file_mb' (1 to 4194304)"))
    for top, tables, why in refused:
        file.write_text(run.format(top, tables), encoding="utf-8")
        assert main(["pack", str(file)]) == 2, tables
        assert why in capsys.readouterr().err, tables
    file.write_text(run.format('things = "kept"\n', good), encoding="utf-8")
    assert main(["pack", str(file), "-o", str(tmp_path / "run.json")]) == 0
    packed = json.loads((tmp_path / "run.json").read_text(encoding="utf-8"))
    assert packed["converters"] == {"journal": {"program": "pscript-journal-text", "wait_ms": 2000}}
    file.write_text(
        run.format('things = "kept"\n', good + "limits = { memory_mb = 2048, cpu_s = 5 }\n"), encoding="utf-8"
    )
    assert main(["pack", str(file), "-o", str(tmp_path / "run.json")]) == 0
    packed = json.loads((tmp_path / "run.json").read_text(encoding="utf-8"))
    assert packed["converters"]["journal"]["limits"] == {"memory_mb": 2048, "cpu_s": 5}


def test_a_kind_of_file_is_made_into_something_else_or_taken_as_it_is_and_not_both():
    manifests = [parse_manifest(a) for a in ACTORS]
    rule = WITH_MADE["allow"]["file_in"][1]

    def codes(*rules: dict) -> list[str]:
        policy = {**WITH_MADE, "schema": {"file/1": {"name": "str", "file": "thing"}}}
        policy["allow"] = {**WITH_MADE["allow"], "file_in": list(rules)}
        return [finding.code for finding in check(parse_policy(policy), manifests)]

    plain = {"to": "worker", "schema": "file/1", "max_bytes": 500}
    assert codes(rule, {**plain, "types": "text/*"}) == []
    assert codes(rule, {**rule, "max_bytes": 5000, "by": "other"}) == []
    # However the two are ordered and whatever their sizes: a small journal would come in as it is.
    for other in (JOURNAL, "*/*", "application/*", ["text/plain", JOURNAL]):
        assert codes({**plain, "types": other}, rule) == ["unconverted"], other
        assert codes(rule, {**plain, "types": other, "max_bytes": 5000}) == ["unconverted"], other
    assert codes(rule, {**plain, "types": "*/*"}, {**plain, "types": JOURNAL}) == ["unconverted", "unconverted"]
