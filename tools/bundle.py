#!/usr/bin/env python3
"""Put together the programs a person is given whole: a bundle.

A bundle is a directory that can be put anywhere and names no place:

    bundle/
      python/   a Python of its own, with this package and what it needs
      bin/      pscript, pscript-run, pscript-watchdog and the others

`pscript` there is the program `pscript-py`, which finds the Python by
where it is itself. The window looks for the two programs in a bundle put
beside it (`gui/README.md`), and the installers carry one.

It is made from a Python that can itself be put anywhere (a "standalone"
build: its own files only, found from where its program is), the package's
wheel, and the kernel's programs as they were built. What the package can
use and does not need (reading PDF files, pictures, sound, a model) is
named with `--with`, as `pip` names it.

    python tools/bundle.py --python /path/to/python --wheel dist/*.whl \\
        --programs kernel/target/release --with pdf,image,sound --out bundle

Nothing is fetched by this but what `pip` fetches for `--with`.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

WINDOWS = sys.platform == "win32"
EXE = ".exe" if WINDOWS else ""
# The kernel's programs a bundle carries, and the one that stands as `pscript` in it.
PROGRAMS = ("pscript-run", "pscript-watchdog", "pscript-journal-text", "pscript-launch")
LAUNCHER = "pscript-py"
# What a bundle carries, said in it: what of the package was asked for, then every
# package in its Python by name and version.
CARRIED = "CARRIED.txt"
PURELIB = "import sysconfig; print(sysconfig.get_paths()['purelib'])"


class Failed(Exception):
    """A bundle could not be made, and why."""


def python_in(home: Path) -> Path:
    """The Python of a home that can be put anywhere, as such builds lay it out."""
    found = home / "python.exe" if WINDOWS else home / "bin" / "python3"
    if not found.is_file():
        raise Failed(f"{found}: no Python there: --python names the directory of a standalone Python")
    return found


def ran(command: list[str], what: str) -> str:
    done = subprocess.run(command, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise Failed(f"{what} failed:\n{done.stdout}{done.stderr}")
    return done.stdout


def make(python_home: Path, wheel: Path, programs: Path, out: Path, extras: list[str]) -> None:
    if out.exists():
        raise Failed(f"{out}: there already; a bundle is made where nothing is")
    if not wheel.is_file() or wheel.suffix != ".whl":
        raise Failed(f"{wheel}: not a wheel")
    missing = [name for name in (*PROGRAMS, LAUNCHER) if not (programs / f"{name}{EXE}").is_file()]
    if missing:
        raise Failed(f"{programs}: not built there: {', '.join(missing)}")
    python_in(python_home)
    shutil.copytree(python_home, out / "python", symlinks=True)
    python = python_in(out / "python")
    # A Python that was put there by a tool that manages Pythons says that nothing is to be
    # installed into it. This copy is the bundle's own, and is installed into.
    for marker in (out / "python").rglob("EXTERNALLY-MANAGED"):
        marker.unlink()
    scripts = out / "python" / ("Scripts" if WINDOWS else "bin")
    before = {path.name for path in scripts.iterdir()} if scripts.is_dir() else set()
    wanted = str(wheel) + (f"[{','.join(extras)}]" if extras else "")
    # Isolated, as the bundle's Python is always run: nothing of the maker's own is looked at.
    pip = [str(python), "-I", "-m", "pip", "install", "--no-cache-dir", "--no-warn-script-location"]
    ran([*pip, "--disable-pip-version-check", wanted], "installing the package into the bundle's Python")
    # What went in, by name and version: said in the bundle, for whoever asks what it carries.
    carried = ran([str(python), "-I", "-m", "pip", "freeze", "--all"], "asking what was installed")
    # Without where a package was taken from, where that is said: a place of the maker's.
    names = "".join(f"{line.split(' @ ')[0]}\n" for line in carried.splitlines())
    (out / CARRIED).write_text(f"with: {','.join(extras)}\n{names}", encoding="utf-8")
    # The scripts `pip` made name this Python by where it is now, and would name nothing once
    # the bundle is moved: they are taken out, and `pscript` in `bin` stands for them.
    for script in scripts.iterdir():
        if script.name not in before or script.name.lower().startswith("pip"):
            script.unlink()
    packages = Path(ran([str(python), "-I", "-c", PURELIB], "asking where packages are").strip())
    # Nothing is installed into a bundle once it is made: the installer is not carried.
    for left in (*packages.glob("pip"), *packages.glob("pip-*.dist-info")):
        shutil.rmtree(left)
    # Where the wheel was when it was installed is a place of the maker's.
    for named in packages.glob("*.dist-info/direct_url.json"):
        named.unlink()
    # What was compiled as it was installed names where that was. Compiled again with no
    # place in it, and to be used whatever date the files come to have where they are laid.
    for cache in packages.rglob("__pycache__"):
        shutil.rmtree(cache, ignore_errors=True)
    compiled = [str(python), "-I", "-m", "compileall", "-q", "-s", str(packages), "-p", "packages"]
    ran([*compiled, "--invalidation-mode", "unchecked-hash", str(packages)], "compiling the packages")
    for text in ("LICENSE", "NOTICE"):
        shutil.copy2(Path(__file__).resolve().parent.parent / text, out / text)
    (out / "bin").mkdir()
    for name in PROGRAMS:
        shutil.copy2(programs / f"{name}{EXE}", out / "bin" / f"{name}{EXE}")
    shutil.copy2(programs / f"{LAUNCHER}{EXE}", out / "bin" / f"pscript{EXE}")
    said = ran([str(out / "bin" / f"pscript{EXE}"), "--version"], "asking the bundle's pscript which it is")
    print(f"made {out}: {said.strip()}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--python", required=True, type=Path, help="the directory of a standalone Python")
    parser.add_argument("--wheel", required=True, type=Path, help="this package, built as a wheel")
    parser.add_argument("--programs", required=True, type=Path, help="where the kernel's programs were built")
    parser.add_argument("--with", dest="extras", default="", help="what else of the package to install: pdf,image,…")
    parser.add_argument("--out", required=True, type=Path, help="where the bundle is made: nothing is there yet")
    args = parser.parse_args(argv)
    try:
        make(args.python, args.wheel, args.programs, args.out, [extra for extra in args.extras.split(",") if extra])
    except Failed as failed:
        print(f"bundle: {failed}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
