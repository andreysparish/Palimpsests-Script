"""A run begun by the machine as it starts: the unit file for systemd.

What it has to hold to is this: a run is begun when the machine starts,
and when someone starts it; and nothing begins it again by itself after
it went wrong. Two files in the watchdog's directory hold a run off, and
the unit is not started while either is there: `stop`, after a full stop;
and `running`, which `pscript-run` makes before it starts any actor and
removes only when the run has ended in order. So it is there after the
journal failed, after the run's program was ended or failed, and after
the machine lost power in the middle of a run. When the machine is shut
down the run is asked to end in order, by the `end` file, and is begun
again at the next start; so is a run that came to its own end.

Only systemd, so only Linux. The unit is written out, not installed: where
it goes, and enabling it, is for whoever owns the machine.
"""

from __future__ import annotations

import getpass
import json
import os
import re
import shutil
from pathlib import Path

from .errors import ScriptError

# What a path may be made of to be written into a unit file as it is. A unit
# file has its own meanings for spaces, quotes, `%`, `$` and `\`; a path
# with any of them is refused rather than escaped.
_PLAIN = re.compile(r"[A-Za-z0-9_@./+,=-]+")
_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_.-]*|[0-9]+")


def _plain(path: Path, what: str) -> str:
    text = str(path)
    if not _PLAIN.fullmatch(text):
        raise ScriptError(f"{what} {text!r}: only letters, digits and _ @ . / + , = - can be written into a unit file")
    return text


def unit(
    run_file: Path,
    program: Path | None = None,
    user: str | None = None,
    path: str | None = None,
    own: bool = False,
) -> str:
    """The text of a unit file that begins the run in `run_file` as the machine starts.

    `program` is `pscript-run` (looked for where programs are found if not
    given); `user` is who the run is carried out as (whoever asks, if not
    given); `path` is where the run's own programs are looked for (as it is
    now, if not given). With `own` the unit is one of a user's own, begun
    when that user's session is.
    """
    run_file = run_file.resolve()
    try:
        described = json.loads(run_file.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ScriptError(f"{run_file}: {error}") from error
    watchdog = described.get("watchdog") if isinstance(described, dict) else None
    if not isinstance(watchdog, dict) or not isinstance(watchdog.get("dir"), str) or not watchdog["dir"]:
        raise ScriptError(f"{run_file}: not a run as `pscript pack` writes it: no watchdog's directory in it")
    watch = (run_file.parent / watchdog["dir"]).resolve()
    if program is None:
        found = shutil.which("pscript-run")
        if found is None:
            raise ScriptError("pscript-run is not among the programs found here: name it with --program")
        program = Path(found)
    program = program.resolve()
    if not program.is_file():
        raise ScriptError(f"{program}: not a file")
    user = getpass.getuser() if user is None else user
    if not _NAME.fullmatch(user):
        raise ScriptError(f"user {user!r}: not a name a unit file takes")
    path = os.environ.get("PATH", "") if path is None else path
    if not path:
        raise ScriptError("nowhere to look for the run's programs: name the directories with --path")
    for part in path.split(":"):
        if not part.startswith("/"):
            raise ScriptError(f"a directory of programs {part!r}: it is named whole, from the root")
        _plain(Path(part), "a directory of programs")
    # The stop command waits by `sleep`, looked for where the run's programs are.
    if shutil.which("sleep", path=path) is None:
        raise ScriptError("no `sleep` among the run's programs: the unit's stop command needs one (see --path)")
    here, run, stop, end, running = (
        _plain(run_file.parent, "the run's directory"),
        _plain(run_file, "the run"),
        _plain(watch / "stop", "the stop file"),
        _plain(watch / "end", "the end file"),
        _plain(watch / "running", "the run's mark"),
    )
    # Asked to end for as long as the run goes on: a wish made in the moment a run
    # begins is taken for one left from before, and is made again.
    stopping = ': > "$$1" || exit 1; sleep 1'
    stop_command = f"/bin/sh -c 'while kill -0 \"$$2\" 2>/dev/null; do {stopping}; done' sh {end} $MAINPID"
    lines = [
        f"# Made by `pscript unit` for {run}.",
        "#",
        "# The run is begun as the machine starts, and by `systemctl start`. Nothing",
        "# begins it again by itself: not after it ended, and not after it failed.",
        "",
        "[Unit]",
        f"Description=Palimpsests Script run {run_file.stem} ({here})",
        "# What the run is in has to be there before it is looked at.",
        f"RequiresMountsFor={here} {_plain(watch, 'the watchdog directory')} {_plain(program, 'the program')}",
        "# While either file is there the run is not begun, and that is no failure.",
        "# `stop` is there after a full stop. `running` is there when a run did not",
        "# end in order: the journal failed, the program was ended or failed, the",
        "# machine lost power. An operator looks at what happened and removes it.",
        f"ConditionPathExists=!{stop}",
        f"ConditionPathExists=!{running}",
        "",
        "[Service]",
        "Type=exec",
        *([] if own else [f"User={user}"]),
        f"WorkingDirectory={here}",
        f"Environment=PATH={path}",
        f"ExecStart={_plain(program, 'the program')} --quiet {run}",
        "# Stopping it, as when the machine is shut down, asks the run to end in",
        "# order: every actor is stopped on the record and nothing holds the next",
        "# run off. A run that does not end in the time given is ended by systemd,",
        "# and then `running` is left. A full stop is the stop file.",
        f"ExecStop={stop_command}",
        "TimeoutStopSec=30",
        "Restart=no",
        "# 6: the run was asked to end, and did.",
        "SuccessExitStatus=6",
        "",
        "[Install]",
        f"WantedBy={'default.target' if own else 'multi-user.target'}",
        "",
    ]
    return "\n".join(lines)
