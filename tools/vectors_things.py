"""Scripts for `tools/gen_vectors.py`: things, who holds them, and messages that name them.

Kept apart only to keep each file of the tools small. The scripts are built
from the pieces the generator already has, which it hands in.
"""

from __future__ import annotations

import copy
import hashlib
from collections.abc import Callable

OP = {"operator": "op-1"}
MEND = [{"op": "journal", "broken": False}, {"op": "recover_journal", **OP}]
LARGEST = 1 << 40


def d(n: int) -> str:
    """The digest of a thing there is no need to have: the kernel never reads one."""
    return hashlib.sha256(f"thing {n}".encode()).hexdigest()


def put(actor: str, n: int | str, kind: str = "image/png", size: int = 10) -> dict:
    return {"op": "put", "actor": actor, "digest": n if isinstance(n, str) else d(n), "type": kind, "size": size}


def drop(actor: str, n: int | str) -> dict:
    return {"op": "drop", "actor": actor, "digest": n if isinstance(n, str) else d(n)}


def pic(n: int | str, note: str = "look") -> dict:
    image = n if isinstance(n, str) else d(n)
    return {"op": "send", "from": "planner", "to": "worker", "schema": "pic/1", "body": {"note": note, "image": image}}


def any_of(sender: str, to: str, n: int) -> dict:
    return {"op": "send", "from": sender, "to": to, "schema": "any/1", "body": {"it": d(n)}}


def two(a: int, b: int) -> dict:
    return {"op": "send", "from": "planner", "to": "worker", "schema": "two/1", "body": {"a": d(a), "b": d(b)}}


def recv(actor: str) -> dict:
    return {"op": "recv", "actor": actor}


def thing_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """The base policy with things in it, and actors with ports for the messages that name them."""
    with_things = copy.deepcopy(policy)
    with_things["schema"] |= {
        "pic/1": {"note": "str", "image": "thing:image/*"},
        "any/1": {"it": "thing"},
        "two/1": {"a": "thing", "b": "thing:text/plain"},
    }
    with_things["allow"]["message"] += [
        {"from": "planner", "to": "worker", "schema": "pic/1"},
        {"from": "planner", "to": "worker", "schema": "any/1"},
        {"from": "planner", "to": "worker", "schema": "two/1"},
        {"from": "worker", "to": "planner", "schema": "any/1"},
        {"from": "reader", "to": "worker", "schema": "any/1"},
    ]
    with_things["allow"]["thing"] = [
        {"actor": "planner", "types": ["image/*", "text/plain"], "max_bytes": 1000},
        {"actor": ["worker", "holder"], "types": "application/pdf", "max_bytes": 10},
        {"actor": "reader", "types": "*/*", "max_bytes": LARGEST},
    ]
    # The worker's budget on messages is in the way of scripts that send it several.
    with_things["stop"] = [
        {**rule, "when": {**rule["when"], "over": 50}} if rule["when"].get("budget") == "messages" else rule
        for rule in with_things["stop"]
    ]
    actors = [
        actor(
            "planner",
            ins={"r": "report/1", "a": "any/1"},
            outs={"t": "task/1", "p": "pic/1", "a": "any/1", "w": "two/1"},
        ),
        actor(
            "worker",
            ins={"t": "task/1", "p": "pic/1", "a": "any/1", "w": "two/1"},
            outs={"r": "report/1", "a": "any/1"},
        ),
        actor("reader", untrusted=True, outs={"a": "any/1"}),
        actor("reflex", "reactive", on_stop="switch", fallback="reflex-safe"),
        actor("reflex-safe", "fallback"),
        actor("holder", "reactive", on_stop="hold"),
        actor("human", "operator"),
    ]
    return with_things, actors


def thing_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    START = start
    POLICY, ACTORS = thing_parts(policy, actor)
    held = copy.deepcopy(POLICY)
    held["allow"]["message"] = [{**rule, "hold": rule["schema"] == "pic/1"} for rule in held["allow"]["message"]]
    bounded = copy.deepcopy(POLICY)
    bounded["stop"].append(
        {"when": {"budget": "things", "over": 2, "window_ms": 1000}, "target": "planner", "level": "pause"}
    )
    scripts = [
        {
            "name": "a thing is kept, named in a message, and held by the one the message is delivered to",
            "ops": [
                START,
                put("planner", 1),
                pic(1),
                # Not yet the worker's: a message that is sent is not one that was handed over.
                any_of("worker", "planner", 1),
                recv("worker"),
                any_of("worker", "planner", 1),
                recv("planner"),
                # Kept again, by the one who keeps it or by another, it is the thing it was.
                put("planner", 1),
                put("planner", 1, "image/png", 10),
            ],
        },
        {
            "name": "what cannot be kept as a thing is refused, and why",
            "ops": [
                START,
                put("planner", d(1).upper()),
                put("planner", d(1)[:63]),
                put("planner", d(1) + "0"),
                put("planner", ""),
                put("planner", "../" + d(1)[3:]),
                put("planner", 1, "image"),
                put("planner", 1, "Image/png"),
                put("planner", 1, "image/*"),
                put("planner", 1, "*/*"),
                put("planner", 1, "image/png/x"),
                put("planner", 1, "image/"),
                put("planner", 1, "/png"),
                put("planner", 1, ""),
                put("planner", 1, "image/p ng"),
                put("planner", 1, "image/" + "p" * 64),
                put("planner", 1, "image/" + "p" * 63),
                put("planner", 2, "image/vnd.x+y-z"),
                put("planner", 3, "image/png", LARGEST + 1),
                put("planner", 3, "application/pdf", LARGEST + 1),
                put("planner", 3, "image/png", 1001),
                put("planner", 3, "image/png", 1000),
                put("planner", 4, "image/png", 0),
                put("planner", 5, "application/pdf"),
                put("planner", 5, "text/html"),
                put("planner", 5, "text/plain"),
                put("reader", 6, "x/y", LARGEST),
                put("reader", 8, "x/y", LARGEST + 1),
                put("nobody", 6),
                put("worker", 6, "application/pdf", 11),
                put("worker", 6, "application/pdf", 10),
                put("holder", 6, "application/pdf", 10),
                # What one actor holds a thing as is its own: another finds nothing out by having the same kept.
                put("worker", 5, "application/pdf", 10),
                put("planner", 6, "image/png", 10),
                put("planner", 3, "image/png", 999),
                put("planner", 4, "image/png", 1),
                put("planner", 3, "image/jpeg", 1000),
                # A kind is one of those a pattern means by its first half whole, not by how it begins.
                put("planner", 7, "imagex/png"),
                put("planner", 7, "imag/png"),
                put("planner", 7, "text/plainer"),
                # What the one who reads an actor's file found it could not read into the store.
                {"op": "refuse_thing", "actor": "planner", "reason": "nothing that is a file stands under the name"},
                {"op": "refuse_thing", "actor": "planner", "reason": "x" * 1024},
                {"op": "refuse_thing", "actor": "planner", "reason": "x" * 1025},
                {"op": "refuse_thing", "actor": "nobody", "reason": "x"},
                {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
                {"op": "refuse_thing", "actor": "worker", "reason": "x"},
            ],
        },
        {
            "name": "a message names only things its sender holds, of the kind its field takes",
            "ops": [
                START,
                pic(1),
                put("worker", 2, "application/pdf"),
                any_of("planner", "worker", 2),
                put("planner", 3, "text/plain"),
                pic(3),
                pic("not a digest"),
                pic(d(1).upper()),
                {**pic(1), "body": {"note": "look", "image": 7}},
                {**pic(1), "body": {"note": "look", "image": None}},
                {**pic(1), "body": {"note": "look", "image": [d(1)]}},
                {**pic(1), "body": {"note": "look"}},
                put("planner", 1),
                two(1, 1),
                two(4, 3),
                two(1, 3),
                two(3, 3),
                any_of("planner", "worker", 3),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                # The worker holds what it was handed, and nothing it has only seen named.
                any_of("worker", "planner", 1),
                any_of("worker", "planner", 3),
                any_of("worker", "planner", 4),
                recv("planner"),
                recv("planner"),
            ],
        },
        {
            "name": "a thing an actor holds no longer cannot be named by it, and is still held by the others",
            "ops": [
                START,
                drop("planner", 1),
                put("planner", 1),
                pic(1),
                drop("planner", 1),
                drop("planner", 1),
                pic(1),
                any_of("planner", "worker", 1),
                drop("worker", 1),
                recv("worker"),
                any_of("worker", "planner", 1),
                recv("planner"),
                pic(1),
                drop("worker", 1),
                any_of("worker", "planner", 1),
                recv("worker"),
                any_of("worker", "planner", 1),
                drop("nobody", 1),
                drop("planner", "x"),
                drop("reader", 1),
            ],
        },
        {
            "name": "an operator's version of a held message names no thing its sender could not have named",
            "policy": held,
            "ops": [
                START,
                put("planner", 1),
                put("planner", 4, "text/plain"),
                put("worker", 5, "application/pdf"),
                pic(1),
                {"op": "replace", "hold": 0, **OP, "body": {"note": "x", "image": d(9)}},
                {"op": "replace", "hold": 0, **OP, "body": {"note": "x", "image": d(5)}},
                {"op": "replace", "hold": 0, **OP, "body": {"note": "x", "image": d(4)}},
                {"op": "replace", "hold": 0, **OP, "body": {"note": "x", "image": "no"}},
                {"op": "replace", "hold": 0, **OP, "body": {"note": "instead", "image": d(1)}},
                recv("worker"),
                # Held, and its sender holds the thing no longer when it is let through: it was sent while it did.
                pic(1),
                drop("planner", 1),
                {"op": "replace", "hold": 1, **OP, "body": {"note": "y", "image": d(1)}},
                {"op": "approve", "hold": 1, **OP},
                drop("worker", 1),
                recv("worker"),
                any_of("worker", "planner", 1),
                pic(1),
                {"op": "reject", "hold": 2, **OP},
            ],
        },
        {
            "name": "a budget on things stops the actor that goes over it; one not running keeps and drops nothing",
            "policy": bounded,
            "ops": [
                START,
                put("planner", 1, "image/png", 10),
                put("planner", "no", "image/png", 10),
                put("planner", 2, "image/png", 10),
                put("planner", 3, "image/png", 10),
                drop("planner", 1),
                pic(1),
                {"op": "operator_resume", **OP, "target": "planner"},
                {"op": "put", "actor": "planner", "digest": d(3), "type": "image/png", "size": 10, "t": 9_000_000_000},
                pic(1),
                {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
                put("worker", 7, "application/pdf"),
                drop("worker", 1),
                recv("worker"),
                {"op": "operator_resume", **OP, "target": "worker"},
                recv("worker"),
                drop("worker", 1),
            ],
        },
        {
            "name": "a thing the journal could not say was kept or handed over is neither",
            "ops": [
                START,
                put("planner", 1),
                pic(1),
                {"op": "journal", "broken": True},
                put("planner", 2),
                drop("planner", 1),
                recv("worker"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                pic(2),
                pic(1),
                recv("worker"),
                any_of("worker", "planner", 1),
                recv("worker"),
            ],
        },
        {
            "name": "a thing that cannot be put where the actor can read it is not handed over, and the run stops there",
            "ops": [
                START,
                put("planner", 1),
                put("planner", 3, "text/plain"),
                two(1, 3),
                {"op": "journal", "fail_give": True},
                recv("worker"),
                any_of("worker", "planner", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                any_of("worker", "planner", 1),
                recv("worker"),
                any_of("worker", "planner", 3),
                {"op": "journal", "fail_kind": "thing_given"},
                any_of("planner", "worker", 3),
                recv("worker"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                any_of("worker", "planner", 1),
                recv("worker"),
                any_of("worker", "planner", 1),
            ],
        },
        {
            "name": "the two halves of having a thing kept: the asking, counted, and what was read",
            "policy": bounded,
            "ops": [
                START,
                {"op": "ask_put", "actor": "reader", "type": "x/y"},
                {"op": "ask_put", "actor": "worker", "type": "application/pdf"},
                {"op": "ask_put", "actor": "worker", "type": "x/y"},
                {"op": "ask_put", "actor": "worker", "type": "x"},
                {"op": "ask_put", "actor": "nobody", "type": "x/y"},
                # What was read is held to the rule again: nothing is kept as a kind that was not asked for.
                {**put("reader", 1, "x/y", 5), "op": "kept"},
                {**put("reader", 2, "x", 5), "op": "kept"},
                {**put("reader", 2, "*/*", 5), "op": "kept"},
                {**put("worker", 2, "x/y", 5), "op": "kept"},
                {**put("worker", 2, "application/pdf", 11), "op": "kept"},
                {**put("worker", "no", "application/pdf", 1), "op": "kept"},
                {**put("worker", 2, "application/pdf", 10), "op": "kept"},
                {**put("nobody", 2, "application/pdf", 10), "op": "kept"},
                # Asking is what is counted: twice asked is over this budget, with nothing kept.
                {"op": "ask_put", "actor": "planner", "type": "image/png"},
                {"op": "ask_put", "actor": "planner", "type": "no"},
                {"op": "ask_put", "actor": "planner", "type": "image/png"},
                {**put("planner", 3), "op": "kept"},
            ],
        },
        {
            "name": "what a thing is marked with comes with it, whatever becomes of the delivery",
            "ops": [
                START,
                put("reader", 1, "text/plain"),
                any_of("reader", "worker", 1),
                recv("worker"),
                # The worker has read what came from outside, and what it sends says so.
                any_of("worker", "planner", 1),
                recv("planner"),
                put("reader", 2, "text/plain"),
                any_of("reader", "holder", 2),
            ],
        },
        {
            "name": "a delivery that fails after a thing was handed over leaves its mark on the one it was for",
            "ops": [
                START,
                put("reader", 1, "text/plain"),
                any_of("reader", "worker", 1),
                {"op": "journal", "fail_kind": "delivered"},
                recv("worker"),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                # Not delivered, and the worker does not hold it; what it sends is marked all the same.
                any_of("worker", "planner", 1),
                {"op": "send", "from": "worker", "to": "planner", "schema": "report/1", "body": {"text": "done"}},
                recv("planner"),
                recv("worker"),
                any_of("worker", "planner", 1),
            ],
        },
        {
            "name": "a thing whose keeping or giving up could not be recorded is not kept, and is not given up",
            "ops": [
                START,
                {"op": "journal", "fail_kind": "thing_kept"},
                put("planner", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                pic(1),
                put("planner", 1),
                {"op": "journal", "fail_kind": "thing_dropped"},
                drop("planner", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                pic(1),
                drop("planner", 1),
                pic(1),
            ],
        },
        {
            "name": "what one actor holds a thing as is nothing to another, and a new run begins with nothing held",
            "ops": [
                START,
                put("reader", 1, "x/one", 5),
                # The same bytes, said to be something else and another size: kept, as if nobody had.
                put("planner", 1, "image/png", 9),
                put("worker", 1, "application/pdf", 10),
                pic(1),
                recv("worker"),
                # Handed over, it is held as its sender held it.
                any_of("worker", "planner", 1),
                put("worker", 1, "application/pdf", 10),
                # Given up, it is still what it was to the one who gave it up: a message sent before names what it named.
                put("planner", 2, "image/png", 9),
                pic(2),
                drop("planner", 2),
                put("planner", 2, "text/plain", 9),
                put("planner", 2, "image/png", 8),
                recv("worker"),
                pic(2),
                put("planner", 2, "image/png", 9),
                pic(2),
                # Handed a thing it knows as something else, an actor holds it as what it knew.
                put("worker", 3, "application/pdf", 4),
                put("planner", 3, "image/png", 4),
                pic(3),
                recv("worker"),
                recv("worker"),
                drop("worker", 3),
                put("worker", 3, "image/png", 4),
                {"op": "end_run", "how": "done"},
                START,
                pic(1),
                drop("worker", 1),
                put("planner", 1, "text/plain", 3),
                any_of("planner", "worker", 1),
            ],
        },
    ]
    return [{"policy": POLICY, "actors": ACTORS, **script} for script in scripts]


def thing_checks(actor: Callable[..., dict]) -> list[dict]:
    """A small policy with things in it, as the check reads it: sound, and with an actor there is not."""
    actors = [actor("a", outs={"p": "pic/1"}), actor("b", ins={"p": "pic/1"})]
    sound = {
        "version": 1,
        "schema": {"pic/1": {"image": "thing:image/*"}},
        "allow": {
            "message": [{"from": "a", "to": "b", "schema": "pic/1"}],
            "thing": [{"actor": "a", "types": ["image/*"], "max_bytes": 1000}],
        },
    }
    unknown = copy.deepcopy(sound)
    unknown["allow"]["thing"].append({"actor": ["b", "nobody"], "types": "*/*", "max_bytes": 1})
    return [
        {"name": "a policy with things in it, and actors that send and take them", "policy": sound, "actors": actors},
        {"name": "a rule for things names an actor there is not", "policy": unknown, "actors": actors},
    ]


def thing_malformed() -> list[dict]:
    def rule(**changes: object) -> dict:
        thing = {"actor": "planner", "types": "image/png", "max_bytes": 10, **changes}
        return {"version": 1, "allow": {"thing": [{key: value for key, value in thing.items() if value != "left out"}]}}

    def field(kind: object) -> dict:
        return {"version": 1, "schema": {"pic/1": {"image": kind}}}

    return [
        rule(types="image"),
        rule(types=[]),
        rule(types=7),
        rule(types=["image/*", 3]),
        rule(types=["image/png", "*/png"]),
        rule(types="IMAGE/png"),
        rule(types="IMAGE/*"),
        rule(types="a/b/*"),
        rule(types="/*"),
        rule(types=".a/*"),
        rule(types="a b/*"),
        rule(types="left out"),
        rule(max_bytes=0),
        rule(max_bytes=-1),
        rule(max_bytes=LARGEST + 1),
        rule(max_bytes=True),
        rule(max_bytes=1.5),
        rule(max_bytes="10"),
        rule(max_bytes="left out"),
        rule(actor="left out"),
        rule(actor=[]),
        rule(actor=7),
        rule(size=10),
        {"version": 1, "allow": {"thing": {"actor": "planner"}}},
        {"version": 1, "allow": {"things": []}},
        field("thing:"),
        field("thing:image"),
        field("thing:*/png"),
        field("thing:IMAGE/png"),
        field("thing:IMAGE/*"),
        field("thing:/*"),
        field("thing:image/png/x"),
        field("things"),
        field("thing "),
        field("Thing"),
    ]


# The first and the last of each run of characters that are not seen in a name, and their neighbours that are.
UNSEEN_ENDS = [0x600, 0x605, 0x61C, 0x6DD, 0x70F, 0x180E, 0x200B, 0x200F, 0x202A, 0x2060, 0x2064, 0x2065, 0x206F]
UNSEEN_ENDS += [0xFFF9, 0xFFFB]
SEEN_ENDS = [0x5FF, 0x606, 0x180D, 0x200A, 0x202F, 0x205F, 0x2070, 0xFFF8, 0xFFFC]


def arrive(name: str, n: int | str, kind: str = "text/plain", size: int = 10) -> dict:
    return {"op": "arrive", "name": name, "digest": n if isinstance(n, str) else d(n), "type": kind, "size": size}


def emit(actor: str, name: str, n: int | str) -> dict:
    return {"op": "emit", "actor": actor, "name": name, "digest": n if isinstance(n, str) else d(n)}


def file_parts(policy: dict, actor: Callable[..., dict]) -> tuple[dict, list[dict]]:
    """The policy with things, and with files that come in to the worker and go out from it."""
    with_files, actors = thing_parts(policy, actor)
    with_files["schema"] |= {
        "file/1": {"name": "str", "file": "thing:text/*"},
        "doc/1": {"name": "str", "file": "thing"},
    }
    with_files["allow"]["file_in"] = [
        {"to": "worker", "schema": "file/1", "types": ["text/*", "image/png"], "max_bytes": 100},
        {"to": "holder", "schema": "doc/1", "types": "application/pdf", "max_bytes": LARGEST},
        # What the first rule does not take for its size, a later one may.
        {"to": "holder", "schema": "doc/1", "types": "text/csv", "max_bytes": 200},
        {"to": "reflex", "schema": "doc/1", "types": "image/png", "max_bytes": 5},
    ]
    with_files["allow"]["file_out"] = [
        {"actor": "worker", "types": "text/markdown", "max_bytes": 5},
        {"actor": ["worker", "planner"], "types": ["text/*", "application/pdf"], "max_bytes": 50},
        {"actor": "worker", "types": "*/*", "max_bytes": 2},
    ]
    for one in actors:
        if one["actor"]["id"] == "worker":
            one["ports"]["in"]["f"] = "file/1"
        if one["actor"]["id"] in ("holder", "reflex"):
            one["ports"]["in"] = {"d": "doc/1"}
    return with_files, actors


def file_scripts(start: dict, policy: dict, actor: Callable[..., dict]) -> list[dict]:
    START = start
    POLICY, ACTORS = file_parts(policy, actor)
    bounded = copy.deepcopy(POLICY)
    bounded["stop"].append(
        {"when": {"budget": "files_out", "over": 2, "window_ms": 1000}, "target": "worker", "level": "pause"}
    )
    scripts = [
        {
            "name": "a file comes in, is handed to the actor it is for, marked as from outside, and is written out again",
            "ops": [
                START,
                arrive("notes.md", 1, "text/markdown", 20),
                # Not the worker's until it is delivered.
                emit("worker", "copy.md", 1),
                recv("worker"),
                emit("worker", "copy.md", 1),
                # A second of the same name is beside the first, and a third beside that.
                emit("worker", "copy.md", 1),
                emit("worker", "copy.md", 1),
                emit("worker", "copy", 1),
                emit("worker", "copy", 1),
                emit("worker", ".copy", 1),
                emit("worker", ".copy", 1),
                emit("worker", "a.b.c", 1),
                emit("worker", "a.b.c", 1),
                # The worker has read what came from outside, and what it sends says so.
                any_of("worker", "planner", 1),
                recv("planner"),
                emit("planner", "from-the-planner.md", 1),
                recv("worker"),
            ],
        },
        {
            "name": "what cannot come in as a file is refused, and why",
            "ops": [
                START,
                arrive("", 1),
                arrive("a/b", 1),
                arrive("..", 1),
                arrive("nul.txt", 1),
                arrive("COM1", 1),
                arrive("com10", 1),
                arrive("a.", 1),
                arrive("a ", 1),
                arrive("a:b", 1),
                arrive("a\tb", 1),
                arrive("a\u0085b", 1),
                arrive("a\u00a0b", 1),
                arrive("сторінка 1.txt", 2),
                arrive("x" * 255, 3),
                arrive("x" * 256, 3),
                arrive("ю" * 127, 4),
                arrive("ю" * 128, 4),
                arrive("a.txt", "no"),
                arrive("a.txt", 5, "text"),
                # Asked in order: the name, the kind, the size, a rule, and the digest last.
                arrive("a/b", 5, "text", LARGEST + 1),
                arrive("a.txt", "no", "text", LARGEST + 1),
                arrive("a.txt", "no", "text/plain", LARGEST + 1),
                arrive("a.txt", "no", "text/plain", 101),
                arrive("a.bin", "no", "application/octet-stream", 1),
                arrive("CONOUT$", 5),
                arrive("conout$.txt", 5),
                arrive("NUL .txt", 5),
                arrive("com\u00b9", 5),
                arrive("LPT\u00b3.txt", 5),
                arrive("a\u202eb.txt", 5),
                arrive("a\u200bb.txt", 5),
                arrive("\ufeffa.txt", 5),
                arrive("a\u2028b.txt", 5),
                arrive("a\u00adb.txt", 5),
                *(arrive(f"a{chr(c)}b", 5) for c in UNSEEN_ENDS),
                # Next to what is not seen, and seen; and a space that is not the space a device's name ends in.
                *(arrive(f"a{chr(c)}b", 40 + n) for n, c in enumerate(SEEN_ENDS)),
                arrive("NUL\u00a0.txt", 39),
                # Names that only look like a device's: these are files' names.
                arrive("con\u0131n$", 11),
                arrive("COM\u0663", 12),
                arrive("-rf", 13),
                arrive("~a.txt", 14),
                arrive(" a.txt", 15),
                arrive("a.csv", 16, "text/csv", 101),
                arrive("a.csv", 17, "text/csv", 201),
                arrive("a.txt", 5, "text/plain", LARGEST + 1),
                arrive("a.txt", 5, "text/plain", 101),
                arrive("a.txt", 5, "text/plain", 100),
                arrive("a.png", 6, "image/png", 10),
                arrive("a.jpg", 6, "image/jpeg", 10),
                arrive("a.pdf", 7, "application/pdf", LARGEST),
                arrive("a.bin", 8, "application/octet-stream", 1),
                # The same bytes again: under another name they are the file they were; as another kind or size they are not.
                arrive("b.txt", 5, "text/plain", 100),
                arrive("b.md", 5, "text/markdown", 100),
                arrive("b.txt", 5, "text/plain", 99),
                arrive("b.md", 5, "text/markdown", 99),
                # Marked when the file is taken, not when it has come: until then the actor calls its tools.
                {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}},
                recv("worker"),
                {"op": "tool_call", "actor": "worker", "tool": "add", "args": {"a": 1}},
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("holder"),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("worker"),
                recv("holder"),
            ],
        },
        {
            "name": "what cannot be written out is refused, and why",
            "ops": [
                START,
                arrive("notes.txt", 1, "text/plain", 50),
                arrive("long.txt", 2, "text/plain", 51),
                recv("worker"),
                recv("worker"),
                put("planner", 3, "image/png", 5),
                put("worker", 4, "application/pdf", 5),
                emit("worker", "", 1),
                emit("worker", "a/b", 1),
                emit("worker", "../x", 1),
                emit("worker", "nul", 1),
                emit("worker", "x" * 200, 1),
                emit("worker", "x" * 201, 1),
                emit("worker", "ю" * 100, 1),
                emit("worker", "ю" * 100 + "x", 1),
                emit("worker", ".hidden", 1),
                emit("worker", ".a.txt.leaving", 1),
                emit("worker", "-rf", 1),
                emit("worker", "~a.txt", 1),
                emit("worker", " a.txt", 1),
                emit("worker", "a\u202etxt.exe", 1),
                emit("worker", "com\u00b2.txt", 1),
                # Asked in order: the name before the thing.
                emit("worker", "a/b", 9),
                emit("worker", "a.txt", "no"),
                emit("worker", "a.txt", 9),
                emit("worker", "a.txt", 3),
                emit("worker", "a.txt", 2),
                emit("planner", "a.png", 3),
                emit("reader", "a.txt", 1),
                emit("nobody", "a.txt", 1),
                emit("worker", "a.pdf", 4),
                # One that holds a thing of a kind that may leave, and is not one who may write out.
                arrive("a.pdf", 7, "application/pdf", 5),
                recv("holder"),
                emit("holder", "a.pdf", 7),
                # The first rule that takes the kind and the size, not the first that takes the kind.
                arrive("s.md", 21, "text/markdown", 5),
                arrive("m.md", 22, "text/markdown", 6),
                recv("worker"),
                recv("worker"),
                emit("worker", "s.md", 21),
                emit("worker", "m.md", 22),
                put("worker", 23, "application/pdf", 2),
                emit("worker", "tiny.pdf", 23),
                # A name written is taken, whichever name was asked for.
                emit("worker", "s.md", 21),
                emit("worker", "s.2.md", 21),
                emit("worker", "s.md", 21),
                drop("worker", 1),
                emit("worker", "a.txt", 1),
            ],
        },
        {
            "name": "a file is not handed to an actor that is not there to take it; a budget on writing out; a new run",
            "policy": bounded,
            "ops": [
                START,
                {"op": "operator_stop", **OP, "target": "holder", "level": "stop"},
                arrive("a.pdf", 7, "application/pdf", 5),
                {"op": "operator_stop", **OP, "target": "reflex", "level": "switch"},
                arrive("r.png", 8, "image/png", 5),
                # One that is paused is there to take it, when it goes on.
                {"op": "operator_stop", **OP, "target": "worker", "level": "pause"},
                arrive("a.txt", 1),
                arrive("b.txt", 2),
                recv("worker"),
                {"op": "operator_resume", **OP, "target": "worker"},
                recv("worker"),
                recv("worker"),
                emit("worker", "one.txt", 1),
                emit("worker", "", 1),
                emit("worker", "three.txt", 1),
                {"op": "operator_resume", **OP, "target": "worker"},
                {"op": "end_run", "how": "done"},
                START,
                emit("worker", "one.txt", 1),
                arrive("a.md", 1, "text/markdown", 3),
                recv("worker"),
                {"op": "emit", "actor": "worker", "name": "one.txt", "digest": d(1), "t": 9_000_000_000},
            ],
        },
        {
            "name": "a file whose coming in or going out could not be recorded did neither",
            "ops": [
                START,
                {"op": "journal", "fail_kind": "thing_entered"},
                arrive("a.txt", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                recv("worker"),
                # What did not come in fixed nothing: the same bytes may come as another kind.
                {"op": "journal", "fail_kind": "thing_entered"},
                arrive("k.txt", 31),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                arrive("k.md", 31, "text/markdown", 10),
                {"op": "journal", "fail_keep": True},
                arrive("a.txt", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                recv("worker"),
                arrive("a.txt", 1),
                recv("worker"),
                {"op": "journal", "fail_leave": True},
                emit("worker", "out.txt", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                {"op": "journal", "fail_kind": "thing_left"},
                emit("worker", "out.txt", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                # Recorded, and then not let be seen: that is a journal that cannot be written.
                {"op": "journal", "fail_left": True},
                emit("worker", "out.txt", 1),
                *MEND,
                {"op": "operator_resume", **OP, "target": "@all"},
                emit("worker", "out.txt", 1),
                {"op": "full_stop", **OP},
                arrive("b.txt", 2),
                emit("worker", "out.txt", 1),
            ],
        },
    ]
    from vectors_made import made_scripts  # after this module: it takes its parts from here

    with_files = [{"policy": POLICY, "actors": ACTORS, **script} for script in scripts]
    return with_files + made_scripts(start, policy, actor)


def file_checks(actor: Callable[..., dict]) -> list[dict]:
    """A small policy with files in it, as the check reads it: sound, and each way it can be unsound."""
    actors = [actor("a", ins={"f": "file/1"}), actor("b")]
    sound = {
        "version": 1,
        "schema": {
            "file/1": {"name": "str", "file": "thing"},
            "odd/1": {"name": "str", "file": "thing", "more": "int"},
        },
        "allow": {
            "file_in": [{"to": "a", "schema": "file/1", "types": "*/*", "max_bytes": 1000}],
            "file_out": [{"actor": "a", "types": "text/plain", "max_bytes": 1000}],
        },
    }

    def other(**changes: object) -> dict:
        policy = copy.deepcopy(sound)
        policy["allow"]["file_in"][0] |= changes
        return policy

    nobody = copy.deepcopy(sound)
    nobody["allow"]["file_out"][0]["actor"] = ["a", "nobody"]
    named = {**sound, "schema": {"file/1": {"name": "int", "file": "thing"}}}
    filed = {**sound, "schema": {"file/1": {"name": "str", "file": "str"}}}
    pictures = {"schema": {"file/1": {"name": "str", "file": "thing:image/png"}}}
    apart = {**other(types=["text/*", "image/jpeg"]), **pictures}
    partly = {**other(types=["text/*", "image/*"]), **pictures}
    own = [
        {"name": "a policy with files in it", "policy": sound, "actors": actors},
        {"name": "a file is for an actor there is not", "policy": other(to="nobody"), "actors": actors},
        {"name": "a file is for an actor with no port for it", "policy": other(to="b"), "actors": actors},
        {"name": "a file comes as a schema there is not", "policy": other(schema="none/1"), "actors": actors},
        {"name": "a file comes as a schema with more in it", "policy": other(schema="odd/1"), "actors": actors},
        {"name": "a file comes as a schema whose name is no text", "policy": named, "actors": actors},
        {"name": "a file comes as a schema whose file is no thing", "policy": filed, "actors": actors},
        {"name": "a rule for writing out names an actor there is not", "policy": nobody, "actors": actors},
        {"name": "a file comes as a schema that takes none of its kinds", "policy": apart, "actors": actors},
        {"name": "a file comes as a schema that takes some of its kinds", "policy": partly, "actors": actors},
    ]
    from vectors_made import made_checks

    return own + made_checks(actor)


def file_malformed() -> list[dict]:
    def rule(which: str, **changes: object) -> dict:
        base = {"file_in": {"to": "a", "schema": "file/1"}, "file_out": {"actor": "a"}}[which]
        made = {**base, "types": "text/plain", "max_bytes": 10, **changes}
        return {"version": 1, "allow": {which: [{key: value for key, value in made.items() if value != "left out"}]}}

    own = [
        rule("file_in", to="left out"),
        rule("file_in", to=7),
        rule("file_in", to=["a"]),
        rule("file_in", schema="left out"),
        rule("file_in", schema=7),
        rule("file_in", types="text"),
        rule("file_in", types="left out"),
        rule("file_in", max_bytes=0),
        rule("file_in", max_bytes=LARGEST + 1),
        rule("file_in", max_bytes="left out"),
        rule("file_in", actor="a"),
        rule("file_out", actor="left out"),
        rule("file_out", actor=[]),
        rule("file_out", types=["text/plain", "*/x"]),
        rule("file_out", max_bytes=True),
        rule("file_out", max_bytes="left out"),
        rule("file_out", to="a"),
        {"version": 1, "allow": {"file_in": {"to": "a"}}},
        {"version": 1, "allow": {"files_in": []}},
    ]
    from vectors_made import made_malformed

    return own + made_malformed()
