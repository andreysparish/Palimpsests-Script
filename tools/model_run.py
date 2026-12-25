"""Run two language actors on a model in a GGUF file under the kernel, and say what was measured.

One command for a machine that has a model:

    pip install ".[native]"
    cargo build --release --manifest-path kernel/Cargo.toml
    python tools/model_run.py /path/to/model.gguf

It makes a run in a directory of its own from `examples/language`, with
both actors on the model given, starts it with `pscript-run`, and prints:
what the run ended with, how many messages went through the kernel, what
each actor says of itself (how long its passes over the model took, and
the longest it went from one step to asking the kernel again: that is the
longest a pause waited to be heard), and whether the journal holds.

The budgets of the example's policy are moved out of the way, so that
what a run ends with is the model's doing and not theirs.

With `--pause-at N` the policy pauses the worker once it has taken N
steps: in the middle of what it is reading or writing. Nothing in a run
lifts a pause yet, so both actors then wait as long as `--wait-s` says and
end, and the run ends with 5.

With `--stop-after SECONDS` it also makes the `stop` file that long after
the run began, while the models are at work, and says how long it took
from then until every process had ended.

It ends with 0 if the run showed what it was asked to show, 1 if not (and
says what was not), 2 if it could not begin.
"""

from __future__ import annotations

import argparse
import json
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXAMPLE = ROOT / "examples" / "language"
# What marks a directory as one this made, and so as one it may make anew.
MARK = "made-by-model-run"
STEPS = 'budget = "steps", over = 400, window_ms = 60000'
MESSAGES = 'budget = "messages", over = 20, window_ms = 60000'
DAY = 86_400_000


def quoted(text: str) -> str:
    """A string as TOML writes it: as JSON does, but with letters as themselves."""
    return json.dumps(text, ensure_ascii=False).replace("\x7f", "\\u007f")


def run_program() -> Path | None:
    name = "pscript-run.exe" if sys.platform == "win32" else "pscript-run"
    built = ROOT / "kernel" / "target" / "release" / name
    if built.exists():
        return built
    found = shutil.which("pscript-run")
    return Path(found) if found else None


def make(where: Path, model: Path, args: argparse.Namespace) -> str | None:
    """Make the run's directory. What is wrong, if it cannot be made."""
    # Made anew, so only what this made before is removed, and never what holds the model.
    if where in (model, *model.parents):
        return f"{where}: the model is in it"
    if where.exists() and not (where / MARK).exists() and (not where.is_dir() or any(where.iterdir())):
        return f"{where}: it is there, and was not made by this: name another, or remove it"
    policy = (EXAMPLE / "policy.toml").read_text(encoding="utf-8")
    if policy.count(STEPS) != 1 or policy.count(MESSAGES) != 1:
        return "the example's policy is not as this expects"
    if where.exists():
        shutil.rmtree(where)
    where.mkdir(parents=True)
    (where / MARK).write_text("", encoding="utf-8")
    (where / "out").mkdir()
    for name in ("planner.toml", "worker.toml"):
        shutil.copy(EXAMPLE / name, where / name)
    # Out of the way: no run here is to be ended by a budget it was not asked to meet.
    steps = args.pause_at if args.pause_at is not None else 1_000_000
    policy = policy.replace(STEPS, f'budget = "steps", over = {steps}, window_ms = {DAY}')
    policy = policy.replace(MESSAGES, f'budget = "messages", over = 1000000, window_ms = {DAY}')
    (where / "policy.toml").write_text(policy, encoding="utf-8")
    for who in ("planner", "worker"):
        described = json.loads((EXAMPLE / f"{who}.json").read_text(encoding="utf-8"))
        described["backend"] = {"kind": "llamacpp", "model": str(model), "n_ctx": args.n_ctx}
        described["report"] = f"out/{who}.json"
        described["max_tokens"] = args.max_tokens
        described["wait_s"] = args.wait_s
        described["read_at_once"] = args.read_at_once
        described["turns"] = args.turns
        (where / f"{who}.json").write_text(json.dumps(described, indent=2) + "\n", encoding="utf-8")
    lines = [
        'policy = "policy.toml"',
        'journal = "journal.pala"',
        *(['confine = "none"'] if args.confine == "none" else []),
        "",
        "[watchdog]",
        'dir = "watch"',
        "silence_ms = 5000",
    ]
    for who in ("planner", "worker"):
        lines += [
            "",
            "[[actor]]",
            f'manifest = "{who}.toml"',
            f"program = {quoted(sys.executable)}",
            f'args = ["-m", "palimpsests_script.language", "{who}.json"]',
            f'reads = ["{who}.json", {quoted(str(model))}]',
            'writes = ["out"]',
        ]
    (where / "run.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("model", type=Path, help="a model in a GGUF file")
    parser.add_argument("--dir", type=Path, default=Path("model-run"), help="where the run is made (made anew)")
    parser.add_argument("--n-ctx", type=int, default=2048)
    parser.add_argument("--turns", type=int, default=2, help="how many tasks the planner hands out")
    parser.add_argument("--max-tokens", type=int, default=24, help="tokens of text in one message")
    parser.add_argument("--wait-s", type=int, default=900, help="how long an actor waits for the other")
    parser.add_argument("--stop-after", type=float, default=None, help="make the stop file this many seconds in")
    parser.add_argument("--read-at-once", type=int, default=8, help="tokens the model reads in one pass")
    parser.add_argument("--pause-at", type=int, default=None, help="pause the worker after this many of its steps")
    parser.add_argument("--confine", choices=["default", "none"], default="default")
    args = parser.parse_args()

    model = args.model.resolve()
    program = run_program()
    if not model.is_file():
        print(f"{model}: not a file")
        return 2
    if program is None:
        print("pscript-run is not built: cargo build --release --manifest-path kernel/Cargo.toml")
        return 2
    if min(args.n_ctx, args.turns, args.max_tokens, args.wait_s) < 1 or not 1 <= args.read_at_once <= 4096:
        print("--n-ctx, --turns, --max-tokens and --wait-s are at least 1, --read-at-once from 1 to 4096")
        return 2
    if args.pause_at is not None and args.pause_at < 1:
        print("--pause-at is at least 1")
        return 2
    try:
        str(model).encode("utf-8")
    except UnicodeEncodeError:
        print("the model's path is not one that can be written down")
        return 2
    try:
        import palimpsests_script
        from palimpsests_script.cli import main as pscript
    except ImportError:
        print('palimpsests_script is not installed: pip install ".[native]"')
        return 2

    where = args.dir.resolve()
    refused = make(where, model, args)
    if refused:
        print(refused)
        return 2

    # What every actor may read besides its own: this Python, and the directory this
    # package is found in (the directory itself is looked through to find it).
    package = Path(palimpsests_script.__file__).resolve().parent.parent
    reads = {Path(sys.prefix).resolve(), Path(sys.base_prefix).resolve(), package}
    packed = ["pack", str(where / "run.toml"), "-o", str(where / "run.json")]
    for path in sorted(reads):
        packed += ["--reads", str(path)]
    if pscript(packed) != 0:
        return 2

    # Asked to end, this ends as when it is interrupted: the run is stopped and nothing is left behind.
    def ended(number: int, _frame: object) -> None:
        raise KeyboardInterrupt(f"signal {number}")

    for number in (signal.SIGTERM, *([signal.SIGHUP] if hasattr(signal, "SIGHUP") else [])):
        signal.signal(number, ended)
    began = time.monotonic()
    shown = (where / "shown.txt").open("w", encoding="utf-8")
    run = subprocess.Popen([str(program), str(where / "run.json")], stdout=shown, stderr=subprocess.STDOUT)
    stop = where / "watch" / "stop"
    stopped_after = None
    try:
        if args.stop_after is not None:
            try:
                run.wait(timeout=args.stop_after)
            except subprocess.TimeoutExpired:
                # The watchdog's directory is made by the run as it begins.
                while run.poll() is None and not stop.parent.is_dir():
                    time.sleep(0.01)
                if run.poll() is None:
                    asked = time.monotonic()
                    stop.write_text("model_run\n", encoding="utf-8")
                    run.wait()
                    stopped_after = round(time.monotonic() - asked, 3)
        code = run.wait()
    finally:
        # Ended early, or interrupted: nothing is left running behind this.
        if run.poll() is None:
            if stop.parent.is_dir():
                stop.write_text("model_run\n", encoding="utf-8")
            try:
                run.wait(timeout=10)
            except subprocess.TimeoutExpired:
                run.terminate()
        shown.close()
    took = round(time.monotonic() - began, 1)

    lines = (where / "shown.txt").read_text(encoding="utf-8", errors="replace").splitlines()
    kinds = [line.split(" ", 1)[0] for line in lines]
    reports = {}
    for who in ("planner", "worker"):
        try:
            reports[who] = json.loads((where / "out" / f"{who}.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            reports[who] = None  # it left none: killed, or its description was refused
    verified = subprocess.run(
        [str(program), "--verify", str(where / "journal.pala")],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
    )

    # What the run was asked to show, and whether it did.
    wrong = []
    paused = [line for line in lines if line.startswith("stop_effect") and '"cause":"budget:steps"' in line]
    worker = reports["worker"] or {}
    if args.stop_after is not None:
        if stopped_after is None:
            wrong.append("the run had ended before the stop was to be made: nothing was measured")
        elif code != 3:
            wrong.append(f"after a full stop the run ends with 3, and it ended with {code}")
        # A stop of a run in which no model was at work measures nothing.
        if "message" not in kinds:
            wrong.append("no message was sent before the stop: the models were not at work yet, or never were")
        failed = sorted(who for who, report in reports.items() if report and report.get("ended") not in (0, 3, None))
        if failed:
            wrong.append(f"an actor had failed before the stop: {', '.join(failed)}")
    elif args.pause_at is not None:
        if not any('"actor":"worker"' in line and '"state":"paused"' in line for line in paused):
            wrong.append("the worker was not paused: it did not take that many steps")
        elif worker.get("ended") != 3 or worker.get("steps") != args.pause_at:
            wrong.append("the worker was paused, but does not say it ended waiting at that step")
    elif code != 0:
        wrong.append(f"the run ended with {code}")
    if verified.returncode != 0:
        wrong.append("the journal does not hold")

    result = {
        "model": str(model),
        "model_bytes": model.stat().st_size,
        "run_ended_with": code,
        "run_took_s": took,
        "confinement": next((line for line in lines if line.startswith("confinement:")), None),
        "messages": kinds.count("message"),
        "delivered": kinds.count("delivered"),
        "denied": kinds.count("denied"),
        # The run leaves lines out when they come faster than they are read.
        "counts_are_whole": not any("left out" in line for line in lines),
        "stops": [line for line in lines if line.startswith(("stop_effect", "full_stop"))],
        "actors_ended": [line for line in lines if line.startswith("actor_exit")],
        "stop_file_to_all_ended_s": stopped_after,
        "actors": reports,
        "journal_holds": verified.returncode == 0,
        "journal": verified.stdout.strip().splitlines()[-2:],
        "not_as_asked": wrong,
    }
    (where / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")
    print(json.dumps(result, indent=2))
    print(f"\nall of it is in {where}")
    for line in wrong:
        print(f"NOT as asked: {line}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
