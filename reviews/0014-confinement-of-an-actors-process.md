# Review 0014 — confinement of an actor's process

Scope: the crate `confine/` (Landlock, the filter of system calls, every
`unsafe` block), and its use in `kernel/src/bin/pscript-launch.rs`,
`kernel/src/broker.rs` and `kernel/src/run.rs`. Reviewer: an AI reviewer
that had not seen the code being written. It read the crate against the
kernel's headers, checked the filter by hand, built the programs, and tried
from inside a confined process, as root and as an unprivileged user, to
reach files, the network, other processes and the run's own files. It
changed no file of the repository. Part of the trying was cut short; what
was not tried is listed below.

Result: 10 findings — 2 high, 4 medium, the rest low. No way was found to
open a file that was not given, or to reach the network.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A confined actor could end or cripple a process outside: `prlimit64` on another process of its user set its processor-time limit to nothing, and the process was killed; priority and scheduling could be changed the same way. Signals were stopped, these were not | Fixed. `prlimit64`, `setpriority`, `sched_setscheduler`, `sched_setattr`, `sched_setaffinity`, `ioprio_set` and `move_pages` are refused unless made on the caller itself; `process_madvise`, `process_mrelease` and `migrate_pages` are refused. Tried from inside an actor |
| 2 | High. The mode, owner, times and attributes of any file of the user could be changed by name. An actor took all access from the watchdog's directory: the operator could no longer make the `stop` file, and the run went on | Fixed. Changing them by name is refused; a file that is open can still be changed through its descriptor. Tried from inside an actor. And a `stop` file that cannot be looked at now counts as a stop |
| 3 | Medium. Below version 3 of Landlock a file could be cut short by its name, and the documents said 5.13 was enough | Fixed. Version 3 (Linux 6.2) is required |
| 4 | Medium. Paths were checked when the run was read and opened, through links, when each process started: an actor with a directory to write could put a link where a later actor's path was, and that actor was given what the link led to | Fixed. A path is made real when the run is read and passed on so; the launcher refuses a path that is not what it opened |
| 5 | Medium. A file given under a second name of the journal passed the check; and the programs of the run could be given to write | Fixed. The journal and its head file are known by what they are, not by name alone; a path to write may not take in the kernel's, the watchdog's, the launcher's or an actor's program. The description itself is not covered |
| 6 | Medium. `clone` with namespaces of its own went through while `unshare` was refused, and the newer way to mount was not on the list. Landlock held behind it; no way out was found | Fixed. `clone` asking for a namespace is refused, `clone3` is answered as not there, the newer mount calls are refused |
| 7 | Low. Not confined and not said: memory and queues shared by name; watching, and seeing without opening, files not given; running code that is in no file given; every installed program readable | Partly fixed. Shared memory and queues by name are refused. The rest is said in `confine/src/lib.rs`, the README and decision 0003 |
| 8 | Low. The numbers of the calls were tested against their own table; several refusals had no test from inside; some tests pass for the wrong reason if a program is missing | Partly fixed. The tables are checked against the system's headers where they are there. The refusals added here are tried from inside, and the same tries are made unconfined and must succeed. Not tried from inside: tracing, mounting, loading into the kernel, a program that carries privileges |
| 9 | Low. Documents: the broker still said nothing is confined; "does not reach other processes" and "nothing else of the file system" said more than was true; 5.13 | Fixed |
| 10 | Note. The launcher took a bare program name as a path from where it stood; a program reached through a link started as another | Fixed. The launcher takes the program where it really is |

Not checked by the reviewer: findings 4 and 5 by running them; anything on
a kernel with Landlock 1 to 5 or without it; 64-bit ARM; the faults tool.

Left as they are, and said: a list of refused calls is never complete; a
program that sets the scheduling of its own threads by their ids, or the
mode of its own files by name, is refused that; nothing limits memory,
processor time or the number of processes; a path given to two actors is a
way between them outside the kernel.

The fixes have not had an independent pass of their own. One is due within
three steps.
