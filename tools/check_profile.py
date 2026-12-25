"""Hold events against the profile of events in `profile/pscript-events.json`.

The kernel in Rust has the profile built in and reads a journal against it
(`pscript-run --verify`). This is the same reading written a second time,
for the reference's events: so that the two readings can be held against
each other, and the profile against what the kernels write.

    python tools/check_profile.py

reads the shared vectors (`python tools/gen_vectors.py --files` makes them)
and says whether every event in them follows the profile, and whether the
profile has anything that no vector shows.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROFILE = ROOT / "profile" / "pscript-events.json"
PLAIN = ("text", "int", "count", "bool", "digest", "texts")
DIGEST = re.compile(r"[0-9a-f]{64}\Z")


def read_profile(path: Path = PROFILE) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def name(profile: dict) -> str:
    """What an event written under this profile says its profile is."""
    # One that is not fixed yet says so in its name: a journal of a build between releases is not one of a release.
    return f"{profile['profile']}/{profile['version']}" + ("" if profile.get("fixed", True) else "-dev")


def is_a(value: object, kind: str, sets: dict) -> bool:
    """Whether a value is what a type of the profile says."""
    if kind.endswith("?"):
        if value is None:
            return True
        kind = kind[:-1]
    if value is None:
        return False
    if kind == "text":
        return isinstance(value, str)
    if kind == "int":
        return type(value) is int and -(2**63) <= value < 2**64
    if kind == "count":
        return type(value) is int and 0 <= value < 2**64
    if kind == "bool":
        return type(value) is bool
    if kind == "digest":
        return isinstance(value, str) and DIGEST.match(value) is not None
    if kind == "texts":
        return isinstance(value, list) and all(isinstance(item, str) for item in value)
    if kind.startswith("set:"):
        return isinstance(value, str) and value in sets.get(kind[4:], ())
    return False


def follows(profile: dict, kind: object, fields: dict) -> str | None:
    """Why an event does not follow the profile, or nothing if it does."""
    event = profile["events"].get(kind) if isinstance(kind, str) else None
    if event is None:
        return f"the profile has no event {kind!r}"
    must, may = event["fields"], event.get("may", {})
    for field, value in fields.items():
        kind_of = must.get(field, may.get(field))
        if kind_of is None:
            return f"{kind}: the profile has no field {field!r} for it"
        if not is_a(value, kind_of, profile["sets"]):
            return f"{kind}: {field!r} is not {kind_of}"
    for field in must:
        if field not in fields:
            return f"{kind}: {field!r} is not there"
    return None


def whole(profile: dict) -> list[str]:
    """What is wrong with the profile's own file."""
    wrong = []
    for kind, event in profile["events"].items():
        if set(event) - {"says", "fields", "may"} or not event.get("says") or not event.get("fields"):
            wrong.append(f"{kind}: an event has 'says' and 'fields', and may have 'may'")
            continue
        must, may = event["fields"], event.get("may", {})
        for field, kind_of in [*must.items(), *may.items()]:
            plain = kind_of[:-1] if kind_of.endswith("?") else kind_of
            if plain not in PLAIN and not (plain.startswith("set:") and plain[4:] in profile["sets"]):
                wrong.append(f"{kind}: {field!r} is of no type the profile has: {kind_of}")
        if set(must) & set(may):
            wrong.append(f"{kind}: a field is both needed and left to choice")
    return wrong


def of_vector(event: dict) -> tuple[object, dict]:
    """An event as the vectors hold it: its place and time beside its fields."""
    return event["kind"], {key: value for key, value in event.items() if key not in ("kind", "seq", "ts_ns")}


def against(profile: dict, events: list[dict]) -> list[str]:
    """What these events, as the vectors hold them, show against the profile."""
    wrong = whole(profile)
    seen: set[tuple[str, str]] = set()
    for event in events:
        kind, fields = of_vector(event)
        why = follows(profile, kind, fields)
        if why is not None:
            wrong.append(why)
        seen.update((str(kind), field) for field in fields)
    for kind, event in profile["events"].items():
        for field in [*event["fields"], *event.get("may", {})]:
            if (kind, field) not in seen:
                wrong.append(f"{kind}: no vector shows {field!r}")
    return wrong


def main() -> int:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import gen_vectors

    vectors = gen_vectors.read_vectors()
    events = [event for script in vectors["scripts"] for event in script["expect"]["events"]]
    profile = read_profile()
    wrong = sorted(set(against(profile, events)))
    for line in wrong:
        print(line)
    print(f"{name(profile)}: {len(events)} event(s) of the vectors read, {len(wrong)} thing(s) wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main())
