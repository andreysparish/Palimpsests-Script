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

The unit is for systemd, so for Linux. For Windows there is a task for
the Task Scheduler (`task`, and `ending_task` for what a unit's stop
command does). Both are written out, not installed: where they go, and
enabling them, is for whoever owns the machine.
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
        f"Description=Palimpsests Scriptor run {run_file.stem} ({here})",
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


# --- Windows: a task for the Task Scheduler ---------------------------------

_TASK_NS = "http://schemas.microsoft.com/windows/2004/02/mit/task"
# The record Windows makes when a shutdown or a restart is asked for.
_SHUTDOWN_ASKED = "*[System[Provider[@Name='User32'] and EventID=1074]]"


def _watch_of(run_file: Path) -> Path:
    """The watchdog's directory of a run as `pscript pack` writes it."""
    try:
        described = json.loads(run_file.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ScriptError(f"{run_file}: {error}") from error
    watchdog = described.get("watchdog") if isinstance(described, dict) else None
    if not isinstance(watchdog, dict) or not isinstance(watchdog.get("dir"), str) or not watchdog["dir"]:
        raise ScriptError(f"{run_file}: not a run as `pscript pack` writes it: no watchdog's directory in it")
    return (run_file.parent / watchdog["dir"]).resolve()


def _in_task(text: str, what: str) -> str:
    """A text as it stands inside a task's XML. What a command line reads otherwise is refused."""
    from xml.sax.saxutils import escape  # nosec B406 - writes XML, reads none

    if '"' in text or "%" in text or "$(" in text or not all(_printable(char) for char in text):
        raise ScriptError(f'{what} {text!r}: a " or a % or $( or a control character cannot be written into a task')
    return escape(text)


def _printable(char: str) -> bool:
    """Whether a character can stand in a task's XML and means only itself there."""
    return ord(char) >= 32 and not 0xD800 <= ord(char) <= 0xDFFF and ord(char) not in (0xFFFE, 0xFFFF)


def _task_user(user: str | None) -> str:
    """Who a task is carried out as, as it stands in the task's XML."""
    from xml.sax.saxutils import escape  # nosec B406 - writes XML, reads none

    if user is None:
        # On Windows the account with where it is from: a name alone may be another's.
        domain, name = os.environ.get("USERDOMAIN"), os.environ.get("USERNAME")
        user = f"{domain}\\{name}" if os.name == "nt" and domain and name else getpass.getuser()
    bare = user.rsplit("\\", 1)[-1].strip().upper()
    # The system's own accounts are not who a run is carried out as.
    system = bare in ("", "SYSTEM", "LOCAL SERVICE", "NETWORK SERVICE", "LOCALSYSTEM") or bare.startswith("S-1-")
    if system or any(char in user for char in '"<>%/[]:;|=,+*?') or not all(_printable(char) for char in user):
        raise ScriptError(f"user {user!r}: not a name a task takes")
    return escape(user)


def _task(description: str, trigger: str, principal: str, command: str, arguments: str, here: str) -> str:
    return "\n".join(
        [
            '<?xml version="1.0" encoding="UTF-16"?>',
            f'<Task version="1.2" xmlns="{_TASK_NS}">',
            "  <RegistrationInfo>",
            f"    <Description>{description}</Description>",
            "  </RegistrationInfo>",
            "  <Triggers>",
            trigger,
            "  </Triggers>",
            "  <Principals>",
            '    <Principal id="Author">',
            principal,
            "      <RunLevel>LeastPrivilege</RunLevel>",
            "    </Principal>",
            "  </Principals>",
            "  <Settings>",
            "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "    <AllowHardTerminate>true</AllowHardTerminate>",
            "    <StartWhenAvailable>false</StartWhenAvailable>",
            "    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>",
            "    <AllowStartOnDemand>true</AllowStartOnDemand>",
            "    <Enabled>true</Enabled>",
            "    <Hidden>false</Hidden>",
            "    <RunOnlyIfIdle>false</RunOnlyIfIdle>",
            "    <WakeToRun>false</WakeToRun>",
            "    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            # As any program is carried out: a task's own default is below that.
            "    <Priority>5</Priority>",
            "  </Settings>",
            '  <Actions Context="Author">',
            "    <Exec>",
            f"      <Command>{command}</Command>",
            f"      <Arguments>{arguments}</Arguments>",
            f"      <WorkingDirectory>{here}</WorkingDirectory>",
            "    </Exec>",
            "  </Actions>",
            "</Task>",
            "",
        ]
    )


def task(run_file: Path, program: Path | None = None, user: str | None = None, own: bool = False) -> str:
    """The XML of a task for the Windows Task Scheduler that begins the run in `run_file` as the machine starts.

    It holds to what the systemd unit holds to. The task begins the run
    when the machine starts (with `own`, when its user signs in) and when
    it is started by hand, and has nothing that begins it again: no
    restart after a failure, no making up for a start that was missed, no
    second run beside one that goes on, and no limit of time. `pscript-run`
    itself does not begin a run while `stop` or `running` is in the
    watchdog's directory.

    The Task Scheduler has nothing that is carried out as the machine shuts
    down. `ending_task` is the other half: a task that asks the run to end
    when a shutdown is asked for.
    """
    run_file = run_file.resolve()
    _watch_of(run_file)
    if program is None:
        found = shutil.which("pscript-run")
        if found is None:
            raise ScriptError("pscript-run is not among the programs found here: name it with --program")
        program = Path(found)
    program = program.resolve()
    if not program.is_file():
        raise ScriptError(f"{program}: not a file")
    user = _task_user(user)
    here = _in_task(str(run_file.parent), "the run's directory")
    if own:
        trigger = (
            f"    <LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>{user}</UserId>\n    </LogonTrigger>"
        )
        # As the user who signed in, with what that session has.
        logon = "InteractiveToken"
    else:
        trigger = "    <BootTrigger>\n      <Enabled>true</Enabled>\n    </BootTrigger>"
        # Whether or not the user is signed in, with no password kept and nothing reached over the network.
        logon = "S4U"
    principal = f"      <UserId>{user}</UserId>\n      <LogonType>{logon}</LogonType>"
    return _task(
        f"Palimpsests Scriptor run {_in_task(run_file.stem, 'the name of the run')} ({here}). "
        "Begun as the machine starts and by hand; nothing begins it again by itself.",
        trigger,
        principal,
        _in_task(str(program), "the program"),
        f'--quiet "{_in_task(str(run_file), "the run")}"',
        here,
    )


def ending_task(run_file: Path, user: str | None = None) -> str:
    """The XML of a task that asks the run in `run_file` to end when a shutdown of the machine is asked for.

    It makes the `end` file in the watchdog's directory, which a run takes
    as a wish to end in order. A run that has ended in order is begun again
    at the next start; one that Windows ended before it had, leaves
    `running`, and is held off until someone removes it.
    """
    run_file = run_file.resolve()
    end = _watch_of(run_file) / "end"
    user = _task_user(user)
    query = (
        f'<QueryList><Query Id="0" Path="System"><Select Path="System">{_SHUTDOWN_ASKED}</Select></Query></QueryList>'
    )
    from xml.sax.saxutils import escape  # nosec B406 - writes XML, reads none

    trigger = f"    <EventTrigger>\n      <Enabled>true</Enabled>\n      <Subscription>{escape(query)}</Subscription>\n    </EventTrigger>"
    principal = f"      <UserId>{user}</UserId>\n      <LogonType>S4U</LogonType>"
    here = _in_task(str(run_file.parent), "the run's directory")
    return _task(
        f"Asks the Palimpsests Scriptor run {_in_task(run_file.stem, 'the name of the run')} ({here}) "
        "to end in order when the machine is shut down.",
        trigger,
        principal,
        # The system's own, by where it is, with nothing in the command read as anything but itself.
        "%SystemRoot%\\System32\\cmd.exe",
        f'/d /v:off /c type nul &gt; "{_in_task(str(end), "the end file")}"',
        here,
    )
