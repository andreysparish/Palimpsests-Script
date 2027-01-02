#!/usr/bin/env python3
"""Try a bundle as a person's machine would have it: moved, and with nothing of this machine's.

    python tools/try_bundle.py bundle

The bundle (`tools/bundle.py`) is copied to a place whose name has a space
in it, and everything is run from there with an environment that names no
Python, no packages and no path: its `pscript` says which it is and lists
the profiles; a run is made of the documents profile and begun with the
bundle's own kernel; a note is put in, and what the two models wrote of it
comes out; the run is asked to end, and its journal is checked.

It is the toy model that writes: what is tried is that the programs find
each other wherever they are put, not what a model says.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

EXE = ".exe" if sys.platform == "win32" else ""
# What a program cannot do without on the system, and nothing of a Python's.
KEPT = ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "TEMP", "TMP", "HOME", "USERPROFILE", "LOCALAPPDATA")
# What is imported to know that a part of the package that was asked for is there and loads.
PARTS = {
    "pdf": "pypdf",
    "image": "PIL.Image",
    "sound": "miniaudio",
    "native": "palimpsests",
    "vision": "llama_cpp",
    "speech": "pywhispercpp",
}
# The moved Python says where it is, where it looks, and where it took the package from.
WHERE = (
    "import json, sys, palimpsests_script; "
    "print(json.dumps([sys.prefix, sys.base_prefix, palimpsests_script.__file__, *[p for p in sys.path if p]]))"
)


def hold(so: bool, why: object) -> None:
    """What is tried holds, or the trial ends saying what did not."""
    if not so:
        raise SystemExit(f"the bundle does not do as it should: {why}")


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    env = {name: os.environ[name] for name in KEPT if name in os.environ}
    # Windows has a list of places for programs on every machine, and some libraries take
    # it as given: the system's own place alone, where no Python is.
    if EXE and "SYSTEMROOT" in env:
        env["PATH"] = str(Path(env["SYSTEMROOT"]) / "System32")
    with tempfile.TemporaryDirectory(prefix="pscript bundle ", ignore_cleanup_errors=True) as tmp:
        bundle = Path(tmp) / "moved here" / "bundle"
        shutil.copytree(argv[1], bundle, symlinks=True)
        pscript, kernel = (str(bundle / "bin" / f"{name}{EXE}") for name in ("pscript", "pscript-run"))

        def said(*args: str) -> str:
            done = subprocess.run([pscript, *args], capture_output=True, text=True, env=env, check=False, timeout=300)
            if done.returncode != 0:
                raise SystemExit(f"pscript {' '.join(args)} failed:\n{done.stdout}{done.stderr}")
            return done.stdout

        print("pscript:", said("--version").strip())
        within = os.path.realpath(bundle)
        python = bundle / "python" / ("python.exe" if EXE else "bin/python3")

        def asked(code: str) -> str:
            done = subprocess.run(
                [str(python), "-I", "-c", code], capture_output=True, text=True, env=env, check=False, timeout=300
            )
            hold(done.returncode == 0, (code, done.stdout, done.stderr))
            return done.stdout

        # Its Python is the moved one, and all it looks in is in the moved bundle: a bundle
        # that still leaned on where it was made would be found out here.
        places = json.loads(asked(WHERE))
        hold(all(Path(os.path.realpath(place)).is_relative_to(within) for place in places), places)
        carried = (bundle / "CARRIED.txt").read_text(encoding="utf-8").splitlines()[0]
        hold(carried.startswith("with: "), carried)
        for part in filter(None, carried.removeprefix("with: ").split(",")):
            asked(f"import {PARTS[part]}")
            print("loads:", part)
        profiles = [profile["name"] for profile in json.loads(said("profiles"))["profiles"]]
        hold("documents" in profiles, profiles)
        run = Path(tmp) / "a run"
        said("init", str(run), "--profile", "documents", "--files", "2", "--program", kernel)
        described = json.loads((run / "run.json").read_text(encoding="utf-8"))
        # Every program the run names is the bundle's own.
        named = [actor["program"] for actor in described["actors"]]
        hold(all(Path(os.path.realpath(program)).is_relative_to(within) for program in named), named)
        # And is named plainly: not in the form of a path that only some programs take.
        hold(not any(program.startswith("\\\\") for program in named), named)
        (run / "things" / "in" / "note.txt").write_text("The bridge is closed on Monday.\n", encoding="utf-8")
        with (Path(tmp) / "shown.txt").open("w", encoding="utf-8") as shown:
            going = subprocess.Popen([kernel, str(run / "run.json")], stdout=shown, stderr=subprocess.STDOUT, env=env)
            try:
                out = run / "things" / "out"
                until = time.monotonic() + 180
                while (
                    (not out.is_dir() or len(list(out.iterdir())) < 2)
                    and going.poll() is None
                    and time.monotonic() < until
                ):
                    time.sleep(0.5)
                if going.poll() is None:
                    (run / "watch" / "end").touch()
                try:
                    code = going.wait(timeout=60)
                except subprocess.TimeoutExpired:
                    code = None
            finally:
                if going.poll() is None:
                    going.kill()
                    going.wait()
        told = (Path(tmp) / "shown.txt").read_text(encoding="utf-8")
        hold(out.is_dir(), told[-4000:])
        written = sorted(path.name for path in out.iterdir())
        hold(written == ["check-1.md", "summary-1.md"], (written, told[-2000:]))
        # Six is what a run says that was asked to end, and ended as it should.
        hold(code == 6 and '"how":"asked"' in told, (code, told[-2000:]))
        print("a run of the moved bundle:", ", ".join(written))
        print(next((line for line in told.splitlines() if line.startswith("confinement:")), "confinement: not said"))
        verified = subprocess.run(
            [kernel, "--key", str(run / "keys" / "journal.key"), "--verify", str(run / "journal.pala")],
            capture_output=True,
            text=True,
            env=env,
            check=False,
            timeout=300,
        )
        hold(verified.returncode == 0, verified.stdout + verified.stderr)
        print("its journal:", verified.stdout.strip().splitlines()[-1])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
