"""The tool that puts a bundle together: what it refuses, before anything is copied."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

import pytest

TOOL = Path(__file__).resolve().parents[1] / "tools" / "bundle.py"
spec = importlib.util.spec_from_file_location("bundle_tool", TOOL)
bundle = importlib.util.module_from_spec(spec)
sys.modules["bundle_tool"] = bundle
spec.loader.exec_module(bundle)


def laid_out(tmp_path: Path) -> tuple[Path, Path, Path]:
    """A Python's home, a wheel and the programs, each only as much as is looked at."""
    home = tmp_path / "home"
    python = home / "python.exe" if bundle.WINDOWS else home / "bin" / "python3"
    python.parent.mkdir(parents=True)
    python.write_text("", encoding="utf-8")
    wheel = tmp_path / "package-0-py3-none-any.whl"
    wheel.write_text("", encoding="utf-8")
    programs = tmp_path / "programs"
    programs.mkdir()
    for name in (*bundle.PROGRAMS, bundle.LAUNCHER):
        (programs / f"{name}{bundle.EXE}").write_text("", encoding="utf-8")
    return home, wheel, programs


def test_a_bundle_is_not_made_of_what_is_not_there(tmp_path: Path) -> None:
    home, wheel, programs = laid_out(tmp_path)
    out = tmp_path / "out"
    out.mkdir()
    with pytest.raises(bundle.Failed, match="there already"):
        bundle.make(home, wheel, programs, out, [])
    out.rmdir()
    with pytest.raises(bundle.Failed, match="not a wheel"):
        bundle.make(home, tmp_path / "package.tar.gz", programs, out, [])
    (programs / f"pscript-watchdog{bundle.EXE}").unlink()
    (programs / f"{bundle.LAUNCHER}{bundle.EXE}").unlink()
    with pytest.raises(bundle.Failed, match=r"not built there: pscript-watchdog, pscript-py"):
        bundle.make(home, wheel, programs, out, [])
    home, wheel, programs = laid_out(tmp_path / "again")
    with pytest.raises(bundle.Failed, match="no Python there"):
        bundle.make(tmp_path / "nowhere", wheel, programs, out, [])
    # Nothing was made by any of them.
    assert not out.exists()
    asked = ["--python", str(tmp_path / "nowhere"), "--wheel", str(wheel), "--programs", str(programs)]
    assert bundle.main([*asked, "--out", str(out)]) == 1
