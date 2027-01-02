"""Command line: check a policy, pack a run for the Rust kernel, or run the built-in demo."""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import sys
import threading
import time
from collections.abc import Sequence
from importlib import resources
from pathlib import Path

from . import __version__, weights
from .autostart import ending_task, task, unit
from .errors import PolicyDenied, ScriptError
from .journal import MemoryJournal
from .kernel import Kernel
from .model import Message, is_converter_name, load_manifest, parse_manifest
from .policy import StopLevel, check, load_policy, parse_policy

# How many exchanges a run that remembers keeps, unless told: as the starter has it.
REMEMBERS = 6


def _exchanges(said: str) -> int:
    """How many exchanges a run is to remember, as the command line says it: from 1 up."""
    count = int(said)
    if count < 1:
        raise argparse.ArgumentTypeError("a run remembers 1 exchange or more")
    return count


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


def _rules(args: argparse.Namespace) -> int:
    from . import rules

    asked = args.files != 1 or args.remember or args.ask_before_out
    if (args.run_file is None) == (args.profile is None):
        raise ScriptError("name a packed run (run.json), or a profile with --profile: one of the two")
    if args.profile is None and asked:
        raise ScriptError("--files, --remember and --ask-before-out go with --profile: a packed run carries its own")
    told = (
        rules.of_run(Path(args.run_file))
        if args.profile is None
        else rules.of_profile(args.profile, args.files, args.remember, args.ask_before_out)
    )
    # For a program: one line, in ASCII, whatever the policy names.
    print(json.dumps(told, ensure_ascii=True, sort_keys=True))
    return 0


def _marks(args: argparse.Namespace) -> int:
    from . import marks

    try:
        policy = load_policy(args.policy)
        manifests = [load_manifest(path) for path in args.actors]
    except OSError as exc:
        raise ScriptError(f"{exc.filename or 'a file'}: {exc.strerror or 'cannot be read'}") from exc
    except UnicodeDecodeError as exc:
        raise ScriptError(f"a policy and its manifests are text in UTF-8: {exc}") from exc
    named = [manifest.id for manifest in manifests]
    if len(set(named)) != len(named):
        raise ScriptError("an actor is given twice: each manifest once")
    # A name the terminal cannot write is written out, not a reason to end badly.
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="backslashreplace")
    # A policy that may not run is not worked out: what it would do is not what it says.
    findings = check(policy, manifests)
    if findings:
        raise ScriptError(f"{len(findings)} finding(s): the policy may not run as it is (pscript check)")
    result = marks.carried(policy, manifests)
    if args.json:
        ways = {actor: {label: list(way) for label, way in labels.items()} for actor, labels in result.marks.items()}
        print(json.dumps({"marks": ways, "closes": result.closes}, ensure_ascii=True, indent=2, sort_keys=True))
    else:
        print("\n".join(marks.told(result)))
    return 0


# The silence a watchdog may be given, as `pscript-run` has it.
SILENCE_MS = (100, 600_000)
# How long a converter may be given: what `pscript-run` takes.
CONVERTER_WAIT_MS = (100, 600_000)
# What an actor's or a converter's processes can be held to, and between what bounds each is said: megabytes
# of memory and of a file's length, seconds on a processor. As the program that begins a run reads them.
LIMITS = {"memory_mb": (16, 4 << 20), "cpu_s": (1, 366 * 24 * 60 * 60), "file_mb": (1, 4 << 20)}


_LIMITS_ARE = "a table of 'memory_mb' (16 to 4194304), 'cpu_s' (1 to 31622400) and 'file_mb' (1 to 4194304)"


def _limits(given: object) -> bool:
    """Whether this is what `limits` may be: some of the three, each a whole number within its bounds."""
    return isinstance(given, dict) and all(
        key in LIMITS and type(value) is int and LIMITS[key][0] <= value <= LIMITS[key][1]
        for key, value in given.items()
    )


def _pack(args: argparse.Namespace) -> int:
    """Turn a run written as TOML files into the one JSON table `pscript-run` takes.

    The policy and manifests are read and checked here first, and so is the
    shape of everything else, so a run that would be refused for what it
    says is refused before anything is written.

    Paths in a run are taken from where its file is, and `pscript-run` takes
    them from where the JSON is: the JSON belongs beside the run's file, and
    is written nowhere else.
    """
    import tomllib
    from pathlib import Path

    def read(path: Path) -> dict:
        try:
            return tomllib.loads(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as exc:
            raise ScriptError(f"{path}: {exc}") from exc

    def texts(value: object) -> bool:
        return isinstance(value, list) and all(isinstance(item, str) and "\0" not in item for item in value)

    def names(value: object) -> bool:
        return isinstance(value, dict) and all(
            name and "=" not in name and "\0" not in name and isinstance(text, str) and "\0" not in text
            for name, text in value.items()
        )

    source = Path(args.run_file)
    base = source.parent
    if args.output and Path(args.output).resolve().parent != base.resolve():
        raise ScriptError(f"{args.output}: the JSON is written beside {source}: its paths are taken from there")
    run = read(source)
    known = {
        "policy",
        "journal",
        "journal_head",
        "journal_key",
        "bodies",
        "things",
        "watchdog",
        "actor",
        "confine",
        "converters",
        "held",
        "knowledge",
        "embedder",
        "check_models",
    }
    unknown = set(run) - known
    if unknown:
        raise ScriptError(f"{source}: keys that are not known: {sorted(unknown)}")
    for key in ("policy", "journal", "watchdog", "actor"):
        if key not in run:
            raise ScriptError(f"{source}: needs {key!r}")
    if not isinstance(run["policy"], str) or not isinstance(run["actor"], list):
        raise ScriptError(f"{source}: 'policy' is a path, and each actor is an [[actor]] table")
    paths = ("journal", "journal_head", "journal_key")
    if not all(isinstance(run.get(key, "-"), str) and run.get(key, "-") for key in paths):
        raise ScriptError(f"{source}: 'journal', 'journal_head' and 'journal_key' are paths")
    if not isinstance(run.get("things", "-"), str) or not run.get("things", "-"):
        raise ScriptError(f"{source}: 'things' is a directory: where things are kept")
    if not isinstance(run.get("held", "-"), str) or not run.get("held", "-"):
        raise ScriptError(f"{source}: 'held' is a directory: where what is held for an operator is shown")
    if not isinstance(run.get("knowledge", "-"), str) or not run.get("knowledge", "-"):
        raise ScriptError(f"{source}: 'knowledge' is a directory: where the collections of texts to be read are")
    if "embedder" in run and not (isinstance(run["embedder"], dict) and "knowledge" in run):
        raise ScriptError(
            f"{source}: 'embedder' is a table ([embedder]: name, dims, program, index), and goes with 'knowledge': "
            "it says where the texts to be read lie"
        )
    if run.get("journal_head") == run["journal"]:
        raise ScriptError(f"{source}: 'journal_head' is the journal itself")
    if run.get("journal_key") in (run["journal"], run.get("journal_head", run["journal"] + ".head")):
        raise ScriptError(f"{source}: 'journal_key' is the journal or its head file")
    watchdog = run["watchdog"]
    if not isinstance(watchdog, dict) or set(watchdog) - {"dir", "silence_ms", "program"}:
        raise ScriptError(f"{source}: [watchdog] has 'dir' and 'silence_ms', and may have 'program'")
    if not all(isinstance(watchdog.get(key, "-"), str) and watchdog.get(key, "-") for key in ("dir", "program")):
        raise ScriptError(f"{source}: [watchdog] 'dir' and 'program' are paths")
    silence = watchdog.get("silence_ms")
    if "dir" not in watchdog or type(silence) is not int or not SILENCE_MS[0] <= silence <= SILENCE_MS[1]:
        raise ScriptError(
            f"{source}: [watchdog] needs 'dir', and 'silence_ms' as a whole number "
            f"from {SILENCE_MS[0]} to {SILENCE_MS[1]}"
        )
    raw_policy = read(base / run["policy"])
    known_models = getattr(args, "known_models", None)
    if known_models is None:
        known_models = dict(weights.known_of(given) for given in getattr(args, "model_digest", None) or [])
    # What every actor is to be able to read besides its own: where the
    # programs they are made of are installed, on this machine.
    everyone_reads = []
    for path in args.reads or []:
        if not Path(path).exists():
            raise ScriptError(f"--reads {path}: is not there")
        everyone_reads.append(str(Path(path).resolve()))
    if run.get("check_models", weights.CHECKS[0]) not in weights.CHECKS:
        raise ScriptError(
            f'{source}: \'check_models\' is "size-and-date" or "sha256": how the models\' files are held '
            "to what is said of them as the run begins"
        )
    # A file that several actors work from is read once.
    found: dict[Path, dict] = {}
    say = lambda line: print(line, file=sys.stderr)  # noqa: E731

    def said_of(file: Path) -> dict:
        if file.resolve() not in found:
            found[file.resolve()] = weights.said_of(file, known_models, say)
        return dict(found[file.resolve()])

    actors = []
    for actor in run["actor"]:
        allowed = {"manifest", "program", "args", "env", "reads", "writes", "limits", "models"}
        if not isinstance(actor, dict) or set(actor) - allowed:
            raise ScriptError(
                f"{source}: an actor has 'manifest', 'program', and may have 'args', 'env', 'reads', 'writes', "
                "'limits' and 'models'"
            )
        models = actor.get("models", [])
        if not texts(models) or not all(models) or len(models) > weights.MODELS_AT_MOST:
            raise ScriptError(
                f"{source}: an actor's 'models' is a list of at most {weights.MODELS_AT_MOST} paths: "
                "the models' files it works from"
            )
        if not _limits(actor.get("limits", {})):
            raise ScriptError(f"{source}: an actor's 'limits' is {_LIMITS_ARE}")
        if not isinstance(actor.get("manifest"), str) or not isinstance(actor.get("program"), str):
            raise ScriptError(f"{source}: an actor needs 'manifest' and 'program', as text")
        if not actor["program"] or not texts(actor.get("args", [])) or not names(actor.get("env", {})):
            raise ScriptError(f"{source}: an actor's 'args' is a list of texts, and its 'env' a table of texts")
        for key in ("reads", "writes"):
            paths = actor.get(key, [])
            if not texts(paths) or not all(paths):
                raise ScriptError(f"{source}: an actor's '{key}' is a list of paths")
        packed = {key: actor[key] for key in ("program", "args", "env", "reads", "writes", "limits") if key in actor}
        if everyone_reads:
            packed["reads"] = [*packed.get("reads", []), *everyone_reads]
        if models:
            # What each file is, found now: the kernel holds the file to it as the run begins.
            packed["models"] = [said_of(base / model) for model in models]
        actors.append({"manifest": read(base / actor["manifest"]), **packed})
    manifests = [parse_manifest(actor["manifest"]) for actor in actors]
    twice = sorted({one.id for n, one in enumerate(manifests) if any(one.id == other.id for other in manifests[:n])})
    if twice:
        raise ScriptError(f"{source}: there twice: {twice}")
    findings = check(parse_policy(raw_policy), manifests)
    for finding in findings:
        print(f"{finding.code}: {finding.text}", file=sys.stderr)
    if findings:
        print(f"{len(findings)} finding(s); this policy may not run", file=sys.stderr)
        return 1
    packed_run = {"policy": raw_policy, "actors": actors, "journal": run["journal"], "watchdog": run["watchdog"]}
    if "check_models" in run:
        packed_run["check_models"] = run["check_models"]
    for unused in sorted(set(known_models) - set(found)):
        say(f"--model-digest: {unused} is no model's file of this run, and what was said of it is not used")
    if run.get("confine", "none") not in ("required", "none"):
        raise ScriptError(f'{source}: \'confine\' is "required" or "none"')
    kept = run.get("bodies", True)
    if not isinstance(kept, (bool, str)) or kept in (
        "",
        run["journal"],
        run.get("journal_head"),
        run.get("journal_key"),
    ):
        raise ScriptError(
            f"{source}: 'bodies' is where what the journal names is kept: a directory, or false for nothing kept"
        )
    if raw_policy.get("allow", {}).get("thing") and "things" not in run:
        raise ScriptError(f"{source}: the policy lets actors have things kept: the run needs 'things', a directory")
    # The programs that make of a file something else before it comes in, by the names the policy has for them.
    converters = run.get("converters", {})
    sound = isinstance(converters, dict) and all(
        is_converter_name(name)
        and isinstance(one, dict)
        and not set(one) - {"program", "args", "wait_ms", "reads", "limits"}
        and _limits(one.get("limits", {}))
        and isinstance(one.get("program"), str)
        and one["program"]
        and texts(one.get("args", []))
        and texts(one.get("reads", []))
        and all(one.get("reads", []))
        and type(one.get("wait_ms", 1000)) is int
        and CONVERTER_WAIT_MS[0] <= one.get("wait_ms", 1000) <= CONVERTER_WAIT_MS[1]
        for name, one in converters.items()
    )
    if not sound:
        raise ScriptError(
            f"{source}: [converters.<name>] has 'program', and may have 'args', 'reads', 'wait_ms' "
            f"(from {CONVERTER_WAIT_MS[0]} to {CONVERTER_WAIT_MS[1]}) and 'limits' ({_LIMITS_ARE}); "
            "the name is a converter's: small letters, digits, '-' and '_'"
        )
    named = {rule.made[0] for rule in parse_policy(raw_policy).files_in if rule.made is not None}
    if named != set(converters):
        raise ScriptError(
            f"{source}: the policy has files made by {sorted(named)}, and the run has converters {sorted(converters)}: "
            "they are to be the same ones"
        )
    if named and "things" not in run:
        raise ScriptError(f"{source}: files that are made into something else need 'things', a directory")
    kept = ("journal_head", "journal_key", "confine", "bodies", "things", "converters", "held", "knowledge", "embedder")
    for key in kept:
        if key in run and (key != "converters" or converters):
            packed_run[key] = run[key]
    try:
        text = json.dumps(packed_run, indent=2, sort_keys=True, allow_nan=False) + "\n"
    except (TypeError, ValueError) as exc:
        raise ScriptError(f"{source}: holds something that cannot be written as JSON: {exc}") from exc
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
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


def _unit(args: argparse.Namespace) -> int:
    text = unit(
        Path(args.run_file),
        program=Path(args.program) if args.program else None,
        user=args.user,
        path=args.path,
        own=args.own,
    )
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 0


def _task(args: argparse.Namespace) -> int:
    run_file = Path(args.run_file)
    if args.ending and (args.own or args.program):
        raise ScriptError("--ending is the other task: it takes neither --own nor --program")
    if args.ending:
        text = ending_task(run_file, user=args.user)
    else:
        text = task(run_file, program=Path(args.program) if args.program else None, user=args.user, own=args.own)
    if args.output:
        # As the Task Scheduler reads a task's file: UTF-16, with its mark.
        Path(args.output).write_text(text, encoding="utf-16", newline="\r\n")
    else:
        print(text, end="")
    return 0


def _key(args: argparse.Namespace) -> int:
    from .keys import make_key

    made = make_key(Path(args.file))
    print(f"made {made}: name it as 'journal_key' in one run, and keep it where no actor is given anything")
    print("a key is for one journal: two journals kept with one key can be put in each other's place")
    return 0


def _check_models(args: argparse.Namespace) -> int:
    wrong = weights.checked(Path(args.run_file), print)
    if wrong:
        print(f"{wrong} model's file(s) are not what the run was made for: make the run again", file=sys.stderr)
    return 1 if wrong else 0


def _model_digest(args: argparse.Namespace) -> int:
    """What each of these models' files is, one line of JSON for each: what `--model-digest` takes back."""
    for file in args.files:
        said = weights.said_of(Path(file), None, lambda line: print(line, file=sys.stderr))
        said["known"] = f"{said['sha256']}:{said['bytes']}:{said['modified_ns']}"
        print(json.dumps(said, sort_keys=True, ensure_ascii=True), flush=True)
    return 0


def _input_ends() -> None:
    """Return when this program's input has ended. Read below Python's own reader of it,
    which a thread must not be holding when the program ends."""
    try:
        from_fd = sys.stdin.fileno()
    except (AttributeError, OSError, ValueError):
        return
    with contextlib.suppress(OSError):
        while os.read(from_fd, 4096):
            pass


def _fetch(args: argparse.Namespace) -> int:
    from . import fetch

    policy = fetch.read_policy(Path(args.policy) if args.policy else None)

    class ReaderGone(Exception):
        """Whoever followed the lines is no longer there."""

    def line(said: dict[str, object]) -> None:
        try:
            sys.stdout.write(json.dumps(said, ensure_ascii=True, sort_keys=True) + "\n")
            sys.stdout.flush()
        except BrokenPipeError:
            # Nothing more is said to it, and nothing is said of that as the program ends.
            sys.stdout = open(os.devnull, "w")  # noqa: SIM115 - for as long as the program lasts
            raise ReaderGone from None

    if args.show:
        if args.url is not None:
            raise ScriptError("--show says what the policy allows, and fetches nothing: give it no address")
        line({"is": "policy", **policy.shown()})
        return 0
    if args.url is None:
        raise ScriptError("an address to fetch from, or --show for what the policy allows")
    if args.to is None:
        raise ScriptError("--to: the directory the file is fetched into")
    last = [0.0]
    # A program that follows the fetch keeps this one's input open for as long as it wants
    # the file: when the input ends, the fetch ends, and leaves nothing half-written.
    unwanted = threading.Event()
    if args.until_input_ends:

        def watch() -> None:
            _input_ends()
            unwanted.set()

        threading.Thread(target=watch, daemon=True).start()

    def told(count: int, length: int | None) -> None:
        if unwanted.is_set():
            raise ReaderGone
        # For a program to follow: no more than twice a second.
        now = time.monotonic()
        if args.json and now - last[0] >= 0.5:
            last[0] = now
            line({"is": "coming", "bytes": count, "of": length})

    try:
        fetched = fetch.fetch(
            args.url,
            Path(args.to),
            policy,
            sha256=args.sha256,
            name=args.name,
            log=Path(args.log) if args.log else None,
            told=told,
        )
    except ReaderGone:
        # The fetch ends with its follower, and leaves nothing half-written.
        if args.json:
            with contextlib.suppress(ReaderGone):
                line({"is": "stopped"})
        return 2
    except fetch.FetchRefused as refused:
        if not args.json:
            raise
        with contextlib.suppress(ReaderGone):
            line({"is": "refused", "why": str(refused)})
        return 2
    if args.json:
        with contextlib.suppress(ReaderGone):
            line({"is": "fetched", "file": str(fetched.file), **fetched.origin()})
        return 0
    print(f"fetched {fetched.file}: {fetched.size} bytes, SHA-256 {fetched.sha256}")
    if not fetched.pinned:
        print("its SHA-256 was not given beforehand: what came was held against nothing")
    print(f"where it came from is in {fetch.origin_file(fetched.file)}")
    return 0


def _profiles(args: argparse.Namespace) -> int:
    from . import starter

    # For a program to read: one line of JSON, with letters as themselves.
    sys.stdout.write(json.dumps({"profiles": starter.listed()}, ensure_ascii=True, sort_keys=True) + "\n")
    return 0


def _init(args: argparse.Namespace) -> int:
    import shutil
    import subprocess  # nosec B404

    from . import starter

    profile, model = args.profile, Path(args.model) if args.model else None
    if (args.vision_model is None) != (args.mmproj is None):
        raise ScriptError("a model that takes pictures is two files: name both, with --vision-model and --mmproj")
    if profile is None:
        if not sys.stdin.isatty():
            raise ScriptError(f"which profile? Name one with --profile: {sorted(starter.profiles())}")
        try:
            profile, asked = starter.choose(model_given=model is not None)
        except EOFError as error:
            raise ScriptError("nothing was chosen") from error
        model = model if model is not None else asked
    program = args.program or shutil.which("pscript-run")
    if args.start and program is None:
        raise ScriptError("pscript-run is not among the programs found here: name it with --program")
    # What a profile needs besides `pscript-run` is looked for where that is, first.
    beside = Path(program).resolve().parent if program is not None else None
    eye = (Path(args.vision_model), Path(args.mmproj)) if args.vision_model else None
    ear = Path(args.speech_model) if args.speech_model else None
    own: dict[str, Path] = {}
    for given in args.model_for or []:
        actor, equals, file = given.partition("=")
        if not actor or not equals or not file or actor in own:
            raise ScriptError(f"--model-for {given}: it is an actor's name, `=`, and a model's file; once for an actor")
        own[actor] = Path(file)
    known = dict(weights.known_of(given) for given in args.model_digest or [])
    packed = starter.make(
        Path(args.directory),
        profile,
        model,
        args.n_ctx,
        beside,
        eye,
        ear,
        own,
        args.files,
        known,
        args.check_models,
        args.remember,
        args.ask_before_out,
    )
    others = "the toy model" if model is None else str(model)
    print(
        f"made {packed.parent}: the {profile} profile, {others if not own else others + ' for those not named below'}"
    )
    for actor, file in own.items():
        print(f"{actor} has a model of its own: {file.resolve()}")
    if args.files > 1:
        print(
            f"it takes up to {args.files} files, one after another: it ends when it has answered them all, or is asked to"
        )
    if args.remember:
        who = starter.remembering(profile, starter.profiles()[profile])
        print(
            f"it remembers: before it answers, {who} is given again what was said before in the run, up to "
            f"{args.remember} exchange(s) of it, which the kernel keeps on its board"
        )
    if args.ask_before_out:
        print(
            f"it asks before it writes out: each file waits in {packed.parent / starter.HELD} for a person to let it "
            "through or not (pscript held), and a file that still waits when the run ends is never written: the run "
            "ends when it has answered the last file it takes, so have it take more than it will be given"
        )
    if eye is not None:
        print(f"what looks is {eye[0]}, with {eye[1]}")
    if ear is not None:
        print(f"what listens is {ear}")
    print("read and change policy.toml and what each actor is told; then pack the run again (see run.toml)")
    if then := starter.profiles()[profile].get("then"):
        print(then)
    print(
        f"the journal is kept with the key in {starter.KEY}: without that file it is not continued, nor checked in full"
    )
    if not args.start:
        print(f"begin it with: {program or 'pscript-run'} {packed}")
        return 0
    # What the run ended with is what this ends with.
    # The program is the one the user named or the one found here, and is given the file made here.
    return subprocess.run([program, str(packed)], check=False).returncode  # noqa: S603 # nosec B603


def _held(args: argparse.Namespace) -> int:
    from . import held

    directory = Path(args.dir)
    given = {"approve": args.approve, "reject": args.reject, "replace": args.replace, "vouch": args.vouch}
    how, hold = next(((how, hold) for how, hold in given.items() if hold is not None), (None, None))
    if (how == "replace") != (args.body is not None):
        raise ScriptError("--replace goes with --body, the file that holds the body to put in the message's place")
    if (how == "vouch") != (args.off is not None):
        raise ScriptError("--vouch goes with --off, the marks to take off what is let go")
    if args.json and hold is not None:
        raise ScriptError("--json lists what is held: it does not go with an answer")
    if hold is None:
        if args.name is not None:
            raise ScriptError("--as goes with --approve, --reject, --replace or --vouch")
        if args.json:
            # For a program: one line, in ASCII, whatever the held things say.
            print(json.dumps(held.listed(directory), ensure_ascii=True, sort_keys=True))
            return 0
        print("\n".join(held.told(directory)))
        return 0
    if args.name is None:
        raise ScriptError("an answer needs --as, the name to answer under")
    body = None
    if how == "replace":
        # The body as a file of JSON: a table, as the message's schema has it.
        body = held.read_body(Path(args.body))
    written = held.answer(directory, hold, how, args.name, body, args.off)
    print(f"{written.name}: the run takes it within a second or so, and removes it when it has")
    return 0


def _shelf(args: argparse.Namespace) -> int:
    from . import shelf
    from .convert._text import printed

    # A name the terminal cannot write is written out, not a reason to end after the text was put there.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")
    collection = Path(args.collection)
    documents = [Path(document) for document in args.documents]
    names = [shelf.name_of(document) for document in documents]
    twice = sorted({name for name in names if names.count(name) > 1})
    if twice:
        raise ScriptError(f"two of these would be the same text of the collection: {printed(', '.join(twice))}")
    put = failed = 0
    for document in documents:
        # Each is tried: one that cannot be put there does not keep the others out.
        try:
            made, digest, new, said = shelf.add(collection, document, replace=args.replace)
        except ScriptError as error:
            failed += 1
            print(f"error: {error}", file=sys.stderr)
            continue
        put += 1
        how = "put there" if new else "was there already, the same"
        print(f"{printed(str(made))}: {how}; {made.stat().st_size} byte(s), sha256 {digest}")
        if said:
            print(f"  the converter said: {printed(said)}")
    if put:
        print("a run reads it when it begins: one that is going does not see it")
    if failed:
        print(f"error: {failed} of {len(documents)} document(s) were not put there", file=sys.stderr)
        return 2
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="pscript", description=__doc__)
    parser.add_argument("--version", action="version", version=__version__)
    commands = parser.add_subparsers(dest="command", required=True)

    check_cmd = commands.add_parser("check", help="check a policy against actor manifests")
    check_cmd.add_argument("policy")
    check_cmd.add_argument("actors", nargs="+")
    check_cmd.set_defaults(run=_check)

    rules_cmd = commands.add_parser(
        "rules",
        help="say what the policy a packed run carries lets, or the one a run of a profile would, rule by rule, "
        "as JSON for a program to show",
    )
    rules_cmd.add_argument("run_file", nargs="?", help="the run as it was packed (run.json)")
    rules_cmd.add_argument(
        "--profile", help="in the place of a run: the profile a run would be made of, and nothing is made"
    )
    rules_cmd.add_argument("--files", type=int, default=1, help="with --profile: as for a run made to take so many")
    rules_cmd.add_argument(
        "--remember",
        type=_exchanges,
        nargs="?",
        const=REMEMBERS,
        default=0,
        metavar="N",
        help="with --profile: as for a run made to remember",
    )
    rules_cmd.add_argument(
        "--ask-before-out", action="store_true", help="with --profile: as for a run made to ask before it writes out"
    )
    rules_cmd.set_defaults(run=_rules)

    marks_cmd = commands.add_parser(
        "marks", help="before a run: which marks each actor can come to carry, and what the rules then close to it"
    )
    marks_cmd.add_argument("policy")
    marks_cmd.add_argument("actors", nargs="+")
    marks_cmd.add_argument("--json", action="store_true", help="as JSON")
    marks_cmd.set_defaults(run=_marks)

    pack_cmd = commands.add_parser("pack", help="turn a run written as TOML into the JSON that pscript-run takes")
    pack_cmd.add_argument("run_file", help="the run, as TOML")
    pack_cmd.add_argument("-o", "--output", help="where to write the JSON (default: standard output)")
    pack_cmd.add_argument(
        "--reads",
        action="append",
        metavar="PATH",
        help="a path every actor may read besides its own, such as where Python packages are installed here "
        "(may be given more than once)",
    )
    pack_cmd.add_argument(
        "--model-digest",
        action="append",
        metavar="SHA256:BYTES:MODIFIED_NS=FILE",
        help="what is known of a model's file already: it is not read whole again if it is still that long and that old",
    )
    pack_cmd.set_defaults(run=_pack)

    models_cmd = commands.add_parser(
        "check-models",
        help="read whole every model's file a packed run names, and say whether each is the one the run was made for",
    )
    models_cmd.add_argument("run_file", help="the run, as the JSON that pscript-run takes")
    models_cmd.set_defaults(run=_check_models)

    digest_cmd = commands.add_parser(
        "model-digest",
        help="read a model's file whole and say what it is (its SHA-256, its length, when it was written), as a "
        "line of JSON: `known` in it, with `=` and the file's path after it, is what --model-digest takes",
    )
    digest_cmd.add_argument("files", nargs="+", metavar="FILE", help="a model's file")
    digest_cmd.set_defaults(run=_model_digest)

    unit_cmd = commands.add_parser(
        "unit", help="write out a systemd unit that begins a run as the machine starts, and never again by itself"
    )
    unit_cmd.add_argument("run_file", help="the run, as `pscript pack` wrote it")
    unit_cmd.add_argument("-o", "--output", help="where to write the unit (default: standard output)")
    unit_cmd.add_argument("--program", help="pscript-run (default: the one found among the programs here)")
    unit_cmd.add_argument("--user", help="who the run is carried out as (default: whoever asks)")
    unit_cmd.add_argument("--path", help="where the run's programs are looked for (default: as it is now)")
    unit_cmd.add_argument("--own", action="store_true", help="a unit of a user's own, for `systemctl --user`")
    unit_cmd.set_defaults(run=_unit)

    task_cmd = commands.add_parser(
        "task",
        help="write out a task for the Windows Task Scheduler that begins a run as the machine starts, "
        "and never again by itself",
    )
    task_cmd.add_argument("run_file", help="the run, as `pscript pack` wrote it")
    task_cmd.add_argument("-o", "--output", help="where to write the task (default: standard output)")
    task_cmd.add_argument("--program", help="pscript-run (default: the one found among the programs here)")
    task_cmd.add_argument("--user", help="who the run is carried out as (default: whoever asks)")
    task_cmd.add_argument("--own", action="store_true", help="begun when that user signs in, not as the machine starts")
    task_cmd.add_argument(
        "--ending",
        action="store_true",
        help="the other task instead: one that asks the run to end when the machine is shut down",
    )
    task_cmd.set_defaults(run=_task)

    init_cmd = commands.add_parser(
        "init", help="make a run ready to begin from a profile: a policy, its actors, and a model for them"
    )
    init_cmd.add_argument("directory", help="where the run is made: not there yet, or empty")
    init_cmd.add_argument("--profile", help="which profile (asked for if not given and someone is there to ask)")
    init_cmd.add_argument("--model", help="a model in a GGUF file, for every actor (default: the toy model)")
    init_cmd.add_argument(
        "--model-for",
        action="append",
        metavar="ACTOR=FILE",
        help="a model in a GGUF file for one actor that writes, in place of --model; may be given for several",
    )
    init_cmd.add_argument(
        "--files",
        type=int,
        default=1,
        metavar="N",
        help="how many files the run takes in, one after another, in a profile that takes files (1 unless said)",
    )
    init_cmd.add_argument(
        "--ask-before-out",
        action="store_true",
        help="have every file an actor would write out wait for a person to let it through or not (pscript held), "
        "in a run of 2 files or more",
    )
    init_cmd.add_argument(
        "--remember",
        type=_exchanges,
        nargs="?",
        const=REMEMBERS,
        default=0,
        metavar="N",
        help="have the actor that answers given again what was said before in the run, up to N exchanges of it "
        f"({REMEMBERS} unless said): each file is answered by itself unless this is said",
    )
    init_cmd.add_argument("--n-ctx", type=int, default=4096, help="how many tokens the model holds at once")
    init_cmd.add_argument(
        "--model-digest",
        action="append",
        metavar="SHA256:BYTES:MODIFIED_NS=FILE",
        help="what is known of a model's file already: it is not read whole again if it is still that long and that old",
    )
    init_cmd.add_argument(
        "--check-models",
        choices=weights.CHECKS,
        help="how the run holds its models' files to their SHA-256 as it begins: by their length and date "
        "(size-and-date, quick, and what a run does unless told), or by reading them whole (sha256)",
    )
    init_cmd.add_argument("--vision-model", help="a model that takes pictures, in a GGUF file, for an actor that looks")
    init_cmd.add_argument("--mmproj", help="the file that goes with --vision-model (its mmproj GGUF file)")
    init_cmd.add_argument(
        "--speech-model", help="a model that writes down speech, in a whisper.cpp file, for an actor that listens"
    )
    init_cmd.add_argument("--start", action="store_true", help="begin the run when it is made")
    init_cmd.add_argument("--program", help="pscript-run (default: the one found among the programs here)")
    init_cmd.set_defaults(run=_init)
    profiles_cmd = commands.add_parser(
        "profiles", help="the profiles a run can be made from, as JSON, for a program that offers them"
    )
    profiles_cmd.set_defaults(run=_profiles)

    fetch_cmd = commands.add_parser(
        "fetch",
        help="fetch a model's file from the network, if a fetch policy allows it: no run reaches the network",
    )
    fetch_cmd.add_argument("url", nargs="?", help="the https address of the file")
    fetch_cmd.add_argument("--policy", help="the fetch policy; without one nothing is fetched")
    fetch_cmd.add_argument("--to", help="the directory the file is fetched into")
    fetch_cmd.add_argument("--sha256", help="the file's SHA-256: what comes is held against it")
    fetch_cmd.add_argument("--name", help="what the file is called here, if not as the address ends")
    fetch_cmd.add_argument("--log", help="where what was fetched or refused is written (fetched.jsonl beside the file)")
    fetch_cmd.add_argument("--json", action="store_true", help="say what happens as lines of JSON, for a program")
    fetch_cmd.add_argument(
        "--until-input-ends",
        action="store_true",
        help="end the fetch, keeping nothing, when this program's input ends: for a program that follows it",
    )
    fetch_cmd.add_argument("--show", action="store_true", help="with no address: what the policy allows, as JSON")
    fetch_cmd.set_defaults(run=_fetch)

    held_cmd = commands.add_parser(
        "held",
        help="what a run holds for an operator: show it, or answer one of them (--approve, --reject, --replace, --vouch)",
    )
    held_cmd.add_argument("dir", help="the run's directory for what is held ('held' in run.toml)")
    how = held_cmd.add_mutually_exclusive_group()
    how.add_argument("--approve", metavar="NAME", help="let this one through: named as it is listed, 7-3fa9c2d1")
    how.add_argument("--reject", metavar="NAME", help="do not let this one through")
    how.add_argument("--replace", metavar="NAME", help="let this message through with another body (--body)")
    held_cmd.add_argument("--body", metavar="FILE", help="with --replace: a file of JSON, the body to put in its place")
    how.add_argument("--vouch", metavar="NAME", help="let this one through with marks taken off it (--off)")
    held_cmd.add_argument("--off", metavar="MARK", nargs="+", help="with --vouch: the marks to take off, as shown")
    held_cmd.add_argument("--as", dest="name", help="the name to answer under: recorded with the answer")
    held_cmd.add_argument("--json", action="store_true", help="list what is held as JSON, for a program to read")
    held_cmd.set_defaults(run=_held)

    shelf_cmd = commands.add_parser(
        "shelf", help="put documents into a collection of what a run keeps to be read, each as a text"
    )
    shelf_cmd.add_argument("collection", help="the collection's directory, as in knowledge/laws")
    shelf_cmd.add_argument("documents", nargs="+", metavar="document", help="a .pdf, .docx, .xlsx, .txt or .md file")
    shelf_cmd.add_argument("--replace", action="store_true", help="put it in the place of another text of its name")
    shelf_cmd.set_defaults(run=_shelf)

    key_cmd = commands.add_parser("key", help="make a key for a journal's head file: a new file, its owner's alone")
    key_cmd.add_argument("file", help="where the key is written: not there yet")
    key_cmd.set_defaults(run=_key)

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
