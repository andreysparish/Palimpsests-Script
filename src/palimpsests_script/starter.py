"""A run made ready to begin: a profile's policy and actors, a run file, and the JSON `pscript-run` takes.

A profile is a policy with the actors it is for, kept with this package,
each whole in one file: who may send what to whom, and what bounds it. `make` copies one into a
directory of its own, tells each actor which model to be, writes the run's
file and packs it. What comes out is begun with `pscript-run`, and is a
place to start from: the policy, the manifests and the descriptions are
files to be read and changed.

As a profile comes, its actors are the toy model, which has no weights:
the run is the same everywhere and needs nothing but Python. With a model
in a file, every actor is that model.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
import tomllib
from importlib import resources
from pathlib import Path

from .errors import ScriptError
from .keys import make_key

# What every actor's process may write: where it leaves the report of how it ended.
OUT = "out"
# Where a made run keeps the key of its journal's head file.
KEY = "keys/journal.key"


def _root() -> Path:
    return Path(str(resources.files("palimpsests_script") / "profiles"))


def profiles() -> dict[str, dict]:
    """The profiles there are, by name: what each is about, its policy, and its actors.

    Each is kept whole in one file. `about` says what it is; `policy` is
    the policy's file, to the letter; and each `actor` has its `id`, its
    `manifest` (the manifest's file, to the letter) and what it is `told`
    to be (its description).
    """
    return {file.stem: tomllib.loads(file.read_text(encoding="utf-8")) for file in sorted(_root().glob("*.toml"))}


def _quoted(text: str) -> str:
    """A string as TOML writes it: as JSON does, but with letters as themselves."""
    return json.dumps(text, ensure_ascii=False).replace("\x7f", "\\u007f")


def _everyone_reads() -> list[str]:
    """Where the programs an actor is made of are installed, on this machine."""
    package = Path(__file__).resolve().parent.parent
    places = [Path(sys.prefix), Path(sys.base_prefix), package]
    return sorted({str(place.resolve()) for place in places if place.exists()})


def make(
    where: Path,
    profile: str,
    model: Path | None = None,
    n_ctx: int = 4096,
) -> Path:
    """Make the run in `where`, which is not there yet or is empty. Gives the packed run's file."""
    try:
        return _make(where, profile, model, n_ctx)
    except OSError as error:
        raise ScriptError(f"{where}: the run cannot be made there: {error.strerror or error}") from error


def _make(
    where: Path,
    profile: str,
    model: Path | None = None,
    n_ctx: int = 4096,
) -> Path:
    known = profiles()
    if profile not in known:
        raise ScriptError(f"no profile named {profile!r}: there are {sorted(known)}")
    if not 1 <= n_ctx <= 10_000_000:
        raise ScriptError("how much a model holds at once is from 1 to 10,000,000 tokens")
    where = where.resolve()
    if where.exists() and (not where.is_dir() or any(where.iterdir())):
        raise ScriptError(f"{where}: it is there, and is not an empty directory: name another")
    if model is not None:
        model = model.resolve()
        if not model.is_file():
            raise ScriptError(f"{model}: no such file: a model is named by its file")
    # Made beside where it is to be, and put there whole: what cannot be
    # made leaves nothing behind.
    # Under a name of its own length, whatever the run's directory is called.
    making = where.parent / f".pscript-making-{os.getpid()}"
    try:
        where.parent.mkdir(parents=True, exist_ok=True)
        if making.exists():
            shutil.rmtree(making)
        making.mkdir()
    except OSError as error:
        raise ScriptError(f"{where}: the run cannot be made there: {error.strerror or error}") from error
    try:
        _fill(making, profile, known[profile], model, n_ctx)
        if where.exists():
            # An empty directory that is there is filled as it is: whoever stands in it stays in it.
            for made in sorted(making.iterdir()):
                made.rename(where / made.name)
        else:
            making.rename(where)
    except UnicodeError as error:
        raise ScriptError(f"a name that is not text cannot be written into the run's files: {error}") from error
    except OSError as error:
        raise ScriptError(f"{where}: the run cannot be made there: {error.strerror or error}") from error
    finally:
        if making.exists():
            shutil.rmtree(making)
    return where / "run.json"


def _fill(where: Path, profile: str, about: dict, model: Path | None, n_ctx: int) -> None:
    """Put the run's files into `where`, which is empty, and pack the run."""
    actors = [actor["id"] for actor in about["actor"]]
    (where / OUT).mkdir()
    (where / KEY).parent.mkdir(mode=0o700)
    make_key(where / KEY)
    (where / "policy.toml").write_text(about["policy"], encoding="utf-8", newline="\n")
    for kept in about["actor"]:
        actor, described = kept["id"], dict(kept["told"])
        (where / f"{actor}.toml").write_text(kept["manifest"], encoding="utf-8", newline="\n")
        if model is not None:
            described["backend"] = {"kind": "llamacpp", "model": str(model), "n_ctx": n_ctx}
        described["report"] = f"{OUT}/{actor}.json"
        text = json.dumps(described, indent=2, ensure_ascii=False) + "\n"
        (where / f"{actor}.json").write_text(text, encoding="utf-8")
    lines = [
        f"# The {profile} profile: {about['about']}.",
        "#",
        "# Every actor's process is confined: it reads its description, the model",
        "# and where Python is installed here, and writes its report into `out`.",
        "# After changing anything here, pack the run again:",
        "#",
        "#     pscript pack run.toml -o run.json --reads <where Python is installed>",
        'policy = "policy.toml"',
        'journal = "journal.pala"',
        "# The key the journal's head file is marked with. Keep it: without it the",
        "# journal is not continued, and not checked in full. No actor is given it.",
        f"journal_key = {_quoted(KEY)}",
        "",
        "[watchdog]",
        'dir = "watch"',
        "silence_ms = 5000",
    ]
    for actor in actors:
        reads = [f"{actor}.json", *([str(model)] if model is not None else [])]
        lines += [
            "",
            "[[actor]]",
            f"manifest = {_quoted(actor + '.toml')}",
            f"program = {_quoted(sys.executable)}",
            f'args = ["-m", "palimpsests_script.language", {_quoted(actor + ".json")}]',
            f"reads = [{', '.join(_quoted(path) for path in reads)}]",
            f"writes = [{_quoted(OUT)}]",
        ]
    (where / "run.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")
    # Packed by the same door a run written by hand goes through, so that it is checked the same.
    from .cli import _pack

    packed = where / "run.json"
    asked = argparse.Namespace(run_file=str(where / "run.toml"), output=str(packed), reads=_everyone_reads())
    if _pack(asked) != 0:
        raise ScriptError(f"the {profile} profile's policy did not pass its check")


def choose(ask=None, say=print, model_given: bool = False) -> tuple[str, Path | None]:
    """Ask whoever is there which profile and, unless one was given, which model. Gives what they said."""
    ask = input if ask is None else ask
    known = profiles()
    names = sorted(known)
    say("Profiles:")
    for number, name in enumerate(names, 1):
        say(f"  {number}. {name}: {known[name]['about']}")
    answer = ask(f"Which one (1-{len(names)})? ").strip()
    if answer in names:
        profile = answer
    elif answer.isascii() and answer.isdigit() and 1 <= int(answer) <= len(names):
        profile = names[int(answer) - 1]
    else:
        raise ScriptError(f"{answer!r} is not one of them")
    if model_given:
        return profile, None
    file = ask("A model's file (.gguf), or nothing for the toy model: ").strip()
    return profile, Path(file).expanduser() if file else None
