"""Command line: check a policy, or run the built-in demo."""

from __future__ import annotations

import argparse
import contextlib
import json
import sys
from collections.abc import Sequence
from importlib import resources

from . import __version__
from .errors import PolicyDenied, ScriptError
from .journal import MemoryJournal
from .kernel import Kernel
from .model import Message, load_manifest, parse_manifest
from .policy import StopLevel, check, load_policy, parse_policy


def _check(args: argparse.Namespace) -> int:
    policy = load_policy(args.policy)
    manifests = [load_manifest(path) for path in args.actors]
    findings = check(policy, manifests)
    for finding in findings:
        print(f"{finding.code}: {finding.text}")
    if findings:
        print(f"{len(findings)} finding(s); this policy may not run")
        return 1
    print(f"ok: policy {policy.digest()[:16]} with {len(manifests)} actor(s)")
    return 0


def _demo_files() -> tuple[dict, list[dict]]:
    import tomllib

    root = resources.files("palimpsests_script") / "demo"
    policy = tomllib.loads((root / "policy.toml").read_text(encoding="utf-8"))
    actors = [
        tomllib.loads((root / name).read_text(encoding="utf-8"))
        for name in ("planner.toml", "worker.toml", "reader.toml")
    ]
    return policy, actors


def _demo(args: argparse.Namespace) -> int:
    """Three stub actors, no models: an exchange, a label, two denials, two stop requests."""
    raw_policy, raw_actors = _demo_files()
    journal = MemoryJournal()
    ticks = iter(range(1_000_000))
    kernel = Kernel(
        parse_policy(raw_policy), [parse_manifest(a) for a in raw_actors], journal, clock=lambda: next(ticks)
    )
    kernel.start()

    kernel.send(Message("planner", "worker", "task/1", {"text": "summarise the findings"}))
    kernel.recv("worker")
    call = kernel.tool_call("worker", "search", {"query": "findings"})

    # What a search hands back is outside data. From here on the worker carries
    # its label: its report is marked, and its tool calls are refused.
    kernel.tool_result("worker", call, ["a page from outside"])
    kernel.send(Message("worker", "planner", "report/1", {"text": "done"}))
    for attempt in (
        lambda: kernel.tool_call("worker", "search", {"query": "from the page"}),
        lambda: kernel.send(Message("worker", "reader", "task/1", {"text": "not allowed"})),
    ):
        with contextlib.suppress(PolicyDenied):
            attempt()

    # Only the kernel stops actors. The worker may not ask; the planner may.
    kernel.request_stop("worker", "planner", StopLevel.PAUSE, "not its place")
    kernel.request_stop("planner", "worker", StopLevel.PAUSE, "carries outside data")

    for event in journal.events:
        if args.json:
            print(json.dumps(event.as_dict(), sort_keys=True))
        else:
            fields = " ".join(f"{k}={v}" for k, v in event.fields.items() if v not in (None, [], ""))
            print(f"{event.seq:>3} {event.kind:<16} {fields}")
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="pscript", description=__doc__)
    parser.add_argument("--version", action="version", version=__version__)
    commands = parser.add_subparsers(dest="command", required=True)

    check_cmd = commands.add_parser("check", help="check a policy against actor manifests")
    check_cmd.add_argument("policy")
    check_cmd.add_argument("actors", nargs="+")
    check_cmd.set_defaults(run=_check)

    demo_cmd = commands.add_parser("demo", help="run three stub actors and print the journal")
    demo_cmd.add_argument("--json", action="store_true", help="print events as JSON lines")
    demo_cmd.set_defaults(run=_demo)

    args = parser.parse_args(argv)
    try:
        return int(args.run(args))
    except ScriptError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
