"""Scripts for `tools/gen_vectors.py`: a model's file named on the record.

Kept apart only to keep each file of the tools small. The scripts are built
from the pieces the generator already has, which it hands in.
"""

from __future__ import annotations

DIGEST = "5f" * 32


def named(actor_id: str = "worker", **changes: object) -> dict:
    op = {
        "op": "name_model",
        "actor": actor_id,
        "name": "toy-q4.gguf",
        "digest": DIGEST,
        "size": 1_117_320_736,
        "checked": "size-and-date",
    }
    op.update(changes)
    return {key: value for key, value in op.items() if value is not ...}


def model_scripts(start: dict, task: dict) -> list[dict]:
    START, TASK = start, task
    return [
        {
            "name": "a model's file is named on the record, by its SHA-256 and how it was checked",
            "ops": [
                # Before a run there is no record to name it on.
                named(),
                START,
                named(),
                named("planner", name="ggml-tiny.bin", digest="0a" * 32, size=0, checked="sha256"),
                named("worker", name="mmproj.gguf", **{"from": "https://models.example.org/org/toy/mmproj.gguf"}),
                # More than one of an actor's, and the same one again: each is said as it is told.
                named(),
                # An actor that is paused, or stopped, is still the one that worked from it.
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "pause"},
                named(),
                {"op": "operator_stop", "operator": "op-1", "target": "worker", "level": "stop"},
                named(),
                # It changes nothing but the record.
                TASK,
            ],
        },
        {
            "name": "a model that is not named as one is leaves nothing on the record",
            "ops": [
                START,
                named("nobody"),
                named(name=""),
                named(name="n" * 256),
                named(name="n" * 255),
                named(digest="5F" * 32),
                named(digest="5f" * 31),
                named(digest=""),
                named(checked="by-eye"),
                named(checked=""),
                named(**{"from": ""}),
                named(**{"from": "h" * 1001}),
                named(**{"from": "h" * 1000}),
                named(size=-1),
                named(size=2**63),
                named(size=2**63 - 1),
                named(size="12"),
                named(size=1.0),
                named(size=True),
                named(size=None),
                named(size=...),
                named(**{"from": None}),
                named(**{"from": 7}),
                named(**{"from": ["https://models.example.org/a.gguf"]}),
                # Counted by characters, not by what they take to write.
                named(name="\U0001f9ea" * 255),
                named(name="\U0001f9ea" * 256),
                named(name="n" * 1025),
                named(**{"from": "h" * 1025}),
                named(size=1.5),
                named(name=7),
                named(digest=...),
                named(checked=...),
                named(actor=...),
                named(more="than is asked"),
            ],
        },
        {
            "name": "after a full stop, or with the journal out, no model is named",
            "ops": [
                START,
                {"op": "journal", "fail_kind": "model_named"},
                named(),
                named("planner"),
                {"op": "journal", "broken": False},
                {"op": "recover_journal", "operator": "op-1"},
                named(),
                {"op": "full_stop", "operator": "op-1"},
                named(),
                {"op": "reset_full_stop", "operator": "op-1"},
                named(),
            ],
        },
    ]
