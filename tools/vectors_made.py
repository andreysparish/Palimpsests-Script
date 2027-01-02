"""Vectors for files that are made into something else before they come in. Kept apart to keep each file small."""

from __future__ import annotations

import copy
from collections.abc import Callable

from vectors_things import LARGEST, MEND, OP, arrive, d, emit, file_parts, recv

JOURNAL = "application/vnd.pala"


def made(name: str, n: int | str, kind: str, size: int, came: int | str, came_as: str = JOURNAL, came_size: int = 900):
    """What a converter made of a file that came in, told as whoever ran the converter would tell it."""
    told = arrive(name, n, kind, size)
    came = came if isinstance(came, str) else d(came)
    return {**told, "op": "arrive_made", "from": came, "from_type": came_as, "from_size": came_size}


def refuse(name: str, kind: str, reason: str) -> dict:
    return {"op": "refuse_file", "name": name, "type": kind, "reason": reason}


def made_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """The policy with files, and with journals that come in to the worker as text a converter made of them."""
    with_made, actors = file_parts(policy, actor)
    converted = {"by": "journal", "makes": "text/markdown", "max_made_bytes": 50}
    with_made["allow"]["file_in"] += [
        {"to": "worker", "schema": "file/1", "types": JOURNAL, "max_bytes": 1000, **converted},
        # The same kind, larger: for another actor, by another converter.
        {"to": "holder", "schema": "doc/1", "types": JOURNAL, "max_bytes": 5000, **converted, "by": "long-journal"},
    ]
    return with_made, actors


def made_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    POLICY, ACTORS = made_parts(policy, actor)
    scripts = [
        {
            "name": "a file that is to be made into something else comes in as what was made of it",
            "ops": [
                start,
                made("run.pala", 51, "text/markdown", 40, 50),
                # Not the worker's until it is delivered; then the worker's as any thing is.
                emit("worker", "run.md", 51),
                recv("worker"),
                emit("worker", "run.md", 51),
                # What it was made from is nobody's: only what was made came in.
                emit("worker", "run.pala", 50),
                # The first rule that takes the file as it came: a larger one is for another, by another.
                made("long.pala", 53, "text/markdown", 50, 52, JOURNAL, 1001),
                recv("holder"),
            ],
        },
        {
            "name": "what was not made as its rule says does not come in, and why",
            "ops": [
                start,
                # As it came, where its rule has it made into something else; and made, where its rule does not.
                arrive("run.pala", 50, JOURNAL, 900),
                made("notes.txt", 51, "text/markdown", 40, 50, "text/plain", 10),
                made("run.pala", 51, "text/plain", 40, 50),
                made("run.pala", 51, "text/markdown", 51, 50),
                made("run.pala", 51, "text/markdown", 50, "no"),
                made("run.pala", "no", "text/markdown", 50, 50),
                made("run.pala", 51, "text/markdown", 50, 50, "journal"),
                made("run.pala", 51, "text/markdown", 50, 50, JOURNAL, LARGEST + 1),
                made("run.pala", 51, "text/markdown", 50, 50, JOURNAL, 5001),
                made("run.pala", 51, "text/markdown", 50, 50, "image/jpeg", 10),
                made("a/b", 51, "text/markdown", 50, 50),
                made("run.pala", 51, "text", 50, 50),
                made("run.pala", 51, "text/markdown", LARGEST + 1, 50),
                # Asked in order: how it came, its rule, what was made, and the digests last.
                made("run.pala", "no", "text/plain", 51, "no", "image/jpeg", LARGEST + 1),
                made("run.pala", "no", "text/plain", 51, "no", JOURNAL, 900),
                made("run.pala", "no", "text/markdown", 51, "no", JOURNAL, 900),
                made("run.pala", "no", "text/markdown", 50, "no", JOURNAL, 900),
                # What a converter failed at is recorded as whoever ran it says, in its words.
                refuse("run.pala", JOURNAL, "its converter failed"),
                refuse("a/b", "no type", ""),
                # The same bytes made twice are the thing they were; as another size they are not.
                made("run.pala", 51, "text/markdown", 50, 50),
                made("again.pala", 51, "text/markdown", 50, 54),
                made("again.pala", 51, "text/markdown", 49, 54),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                # One whose actor is not there to take it.
                {"op": "operator_stop", **OP, "target": "worker", "level": "stop"},
                made("late.pala", 55, "text/markdown", 5, 56),
                refuse("late.pala", JOURNAL, "its converter took too long"),
            ],
        },
        {
            "name": "a file made into something else whose coming in could not be recorded did not come in",
            "ops": [
                start,
                {"op": "journal", "fail_kind": "thing_entered"},
                made("run.pala", 51, "text/markdown", 40, 50),
                refuse("run.pala", JOURNAL, "its converter failed"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                recv("worker"),
                made("run.pala", 51, "text/plain", 40, 50),
                made("run.pala", 51, "text/markdown", 40, 50),
                recv("worker"),
                {"op": "journal", "fail_kind": "denied"},
                refuse("run.pala", JOURNAL, "its converter failed"),
                *MEND,
                {"op": "full_stop", **OP},
                made("run.pala", 51, "text/markdown", 40, 50),
                refuse("run.pala", JOURNAL, "its converter failed"),
            ],
        },
        {
            "name": "what the kernel is told of a file is held to what a file is, and to a line of plain text",
            "ops": [
                # Before the run has begun nothing is told.
                made("run.pala", 51, "text/markdown", 40, 50),
                refuse("run.pala", JOURNAL, "its converter failed"),
                start,
                refuse("run.pala", JOURNAL, ""),
                refuse("run.pala", JOURNAL, "x" * 200),
                refuse("run.pala", JOURNAL, "x" * 201),
                refuse("run.pala", JOURNAL, "ю" * 100),
                refuse("run.pala", JOURNAL, "ю" * 101),
                refuse("run.pala", JOURNAL, "one line\nand another"),
                refuse("run.pala", JOURNAL, "a\x00b"),
                refuse("run.pala", JOURNAL, "a\x1b[2Jb"),
                refuse("run.pala", JOURNAL, "a\u202eb"),
                refuse("run.pala", JOURNAL, "a\u0085b"),
                refuse("run.pala", "journal", "its converter failed"),
                refuse("nul", JOURNAL, "its converter failed"),
                refuse("x" * 1025, JOURNAL, "its converter failed"),
                refuse("run.pala", "a/" + "x" * 1024, "its converter failed"),
                # In the kernel's own words it is still what the kernel was told.
                refuse("run.pala", JOURNAL, "no rule allows it"),
                # Text is text of a length: at the bound, and past it.
                made("run.pala", 51, "text/markdown", 40, "x" * 1024),
                made("run.pala", 51, "text/markdown", 40, "x" * 1025),
                made("run.pala", 51, "text/markdown", 40, 50, "a/" + "x" * 1022),
                made("run.pala", 51, "text/markdown", 40, 50, "a/" + "x" * 1023),
                made("run.pala", "x" * 1025, "text/markdown", 40, 50),
                made("run.pala", 51, "a/" + "x" * 1023, 40, 50),
                # Nothing made is still something made; what was made may be the bytes it was made from.
                made("empty.pala", 57, "text/markdown", 0, 50),
                made("same.pala", 58, "text/markdown", 40, 58, JOURNAL, 40),
                # What the run holds as one kind does not come in made as another.
                arrive("held.txt", 59, "text/plain", 40),
                made("held.pala", 59, "text/markdown", 40, 50),
                made("held.pala", 57, "text/markdown", 1, 50),
                {"op": "end_run", "how": "done"},
                made("run.pala", 51, "text/markdown", 40, 50),
                refuse("run.pala", JOURNAL, "its converter failed"),
            ],
        },
    ]
    return [{"policy": POLICY, "actors": ACTORS, **script} for script in scripts]


def made_checks(actor: Callable[..., dict]) -> list[dict]:
    """A small policy with a converter in it, as the check reads it: sound, and each way it can be unsound."""
    actors = [actor("a", ins={"f": "file/1"})]
    sound = {
        "version": 1,
        "schema": {"file/1": {"name": "str", "file": "thing:text/*"}},
        "allow": {
            "file_in": [
                {
                    "to": "a",
                    "schema": "file/1",
                    "types": JOURNAL,
                    "max_bytes": 1000,
                    "by": "journal",
                    "makes": "text/markdown",
                    "max_made_bytes": 100,
                }
            ]
        },
    }

    def other(**changes: object) -> dict:
        policy = copy.deepcopy(sound)
        policy["allow"]["file_in"][0] |= changes
        return policy

    def both(at: int, types: str = JOURNAL, by: str | None = None) -> dict:
        """The sound policy with one more rule: for these kinds as they are, or made by another."""
        policy = copy.deepcopy(sound)
        policy["schema"]["file/1"]["file"] = "thing"
        more = {"to": "a", "schema": "file/1", "types": types, "max_bytes": 50}
        if by is not None:
            more |= {"by": by, "makes": "text/markdown", "max_made_bytes": 100}
        policy["allow"]["file_in"].insert(at, more)
        return policy

    plain = copy.deepcopy(sound)
    for key in ("by", "makes", "max_made_bytes"):
        del plain["allow"]["file_in"][0][key]
    return [
        {"name": "a file comes in as what a converter makes of it", "policy": sound, "actors": actors},
        {
            "name": "a converter makes what the schema does not take",
            "policy": other(makes="image/png"),
            "actors": actors,
        },
        # Without the converter the same rule lets nothing in: the schema takes text, the rule names journals.
        {"name": "the same rule without its converter", "policy": plain, "actors": actors},
        {"name": "another converter is another policy", "policy": other(by="other"), "actors": actors},
        {"name": "more that may be made is another policy", "policy": other(max_made_bytes=101), "actors": actors},
        {"name": "another kind made is another policy", "policy": other(makes="text/plain"), "actors": actors},
        # What a converter may be named: as long as this, with these in it, and beginning so.
        {"name": "a converter with a long name", "policy": other(by="x" * 64), "actors": actors},
        {"name": "a converter with a line and a dash in its name", "policy": other(by="0a_b-c"), "actors": actors},
        {"name": "as much made as a thing can be", "policy": other(max_made_bytes=LARGEST), "actors": actors},
        {"name": "one byte made", "policy": other(max_made_bytes=1), "actors": actors},
        # Named as nothing, a converter is not named: the rule is the one without it.
        {
            "name": "a converter named as nothing",
            "policy": other(by=None, makes=None, max_made_bytes=None),
            "actors": actors,
        },
        # A kind of file one rule has made into something else, no other rule takes as it is:
        # whichever comes first, and whatever their sizes.
        {"name": "a kind made into something else and also taken as it is", "policy": both(0), "actors": actors},
        {"name": "a kind taken as it is and also made into something else", "policy": both(1), "actors": actors},
        {
            "name": "a kind made into something else beside every kind as it is",
            "policy": both(1, "*/*"),
            "actors": actors,
        },
        {
            "name": "a kind made into something else beside another kind as it is",
            "policy": both(1, "text/plain"),
            "actors": actors,
        },
        {
            "name": "a kind made into something else by one of two",
            "policy": both(1, JOURNAL, "other"),
            "actors": actors,
        },
    ]


def made_malformed() -> list[dict]:
    def rule(**changes: object) -> dict:
        base = {"to": "a", "schema": "file/1", "types": JOURNAL, "max_bytes": 10}
        whole = {**base, "by": "journal", "makes": "text/markdown", "max_made_bytes": 10, **changes}
        return {
            "version": 1,
            "allow": {"file_in": [{key: value for key, value in whole.items() if value != "left out"}]},
        }

    return [
        rule(by="left out"),
        rule(makes="left out"),
        rule(max_made_bytes="left out"),
        rule(by="left out", makes="left out"),
        rule(by=7),
        rule(by=""),
        rule(by="Journal"),
        rule(by="-journal"),
        rule(by="_journal"),
        rule(by="jour.nal"),
        rule(by=None),
        rule(makes=None),
        rule(max_made_bytes=None),
        rule(by=None, makes=None),
        rule(max_made_bytes=-1),
        rule(max_made_bytes=1 << 63),
        rule(by="a b"),
        rule(by="x" * 65),
        rule(by=["journal"]),
        rule(makes="text"),
        rule(makes="text/*"),
        rule(makes=7),
        rule(max_made_bytes=0),
        rule(max_made_bytes=LARGEST + 1),
        rule(max_made_bytes="10"),
        rule(max_made_bytes=True),
        rule(made="journal"),
    ]
