# 0032. Limits on a process

What was reviewed: the limits a process is held to
(`confine/src/limits.rs`, `confine/src/limits/sys.rs`), the launcher
taking them (`kernel/src/bin/pscript-launch.rs`), a run reading them for
its actors and its converters (`kernel/src/limits.rs`, `run.rs`,
`intake.rs`, `broker.rs`), `pscript pack` passing them on, the tests,
the deliberate faults and the documents
(`docs/adr/0011-limits-on-a-process.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change; then a second, on the fixes. Each ran what it claims unless
the row says "read": the launcher under a trace of its system calls,
runs of its own making with actors and converters that take memory,
keep a processor busy, write long files, will not be told and fail in
other ways; the shipped converters under the limits a converter has;
mutations of the source against the tests. On Linux, x86-64, as a user
who cannot raise limits by privilege. Nothing was run on macOS or
Windows, with another C library, or as a user who can raise limits.

The fixes to the second look's findings were seen by their author
alone.

What held from the first: the layout the system is given is its own on
64-bit Linux and macOS (read for the latter); the launcher sets the
limits after it is told to start and before it confines itself and
before the program; a limit too low for the program fails it, confined
all the same; limits are kept through every process started; a limit a
process is under already, and lower, stays; a run with a process ended
by a limit ends with 5, and does not hang; what the two programs that
read `limits` take and refuse is the same.

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. A converter's seconds on a processor were those it is given to end in, cut to a whole number, and the seconds of all threads count together: one working in two threads for six seconds of ten was ended | Four times the seconds it is given, a whole one for any part of one |
| 2 | Medium. A converter's files were held to 64 MiB though its rule let it make more: it failed, and nothing said why | Held to what its rule lets it make and a little over, if that is more |
| 3 | Medium. "A process cannot raise them again" does not hold for a run begun by the system's administrator: nothing takes the privilege to raise limits from a process (read; the reviewer's user had no such privilege) | Said in the code, the decision record and the notes on installing. The test of it is not run by a user who has the privilege. Taking the privilege away is in `DEFERRED.md` |
| 4 | Medium. Fifteen of sixteen mutations were let through: converters were tried only unconfined; no test of a limit under which a process already is; none of the image of memory; none that a broker without a watchdog refuses limits; and what happens where nothing can be limited could only fail on such a system | Tests added: converters confined as well; the limits a process finds itself under, read back by a shell; one already lower; the image of memory with one limit and with none; the broker's two refusals; and what a system holds a process to is now given to the code that reads limits, so that a system that holds it to nothing, or to some, is tried on any |
| 5 | Low. The launcher took as a limit the number a system reads as "none" | A limit is from 1 to 2^62 |
| 6 | Low. A converter the launcher could not limit was said to be one it could not confine | Said as either |
| 7 | Low. Where a converter's unsaid limits were left out in part, the line a run says did not say so | It says what cannot be limited on the system |
| 8 | Low. The number address space goes by was taken to be the same on every 64-bit Linux, and is not (read) | Memory is offered on x86-64 and 64-bit ARM only |
| 9 | Low. Said and not so: that it holds on 32-bit systems; that a converter is held "whatever the run says" where nothing can be; that a run cannot say numbers so large as to be none; that the system ends a process at its limit, where one that will not be told has a second more; that no image of memory is left, where the system hands such images to a program of its own | The documents corrected |
| 10 | Low. Some programs set aside more than a converter's memory before they begin (a Java machine); a file a process was started with as its output counts against its files | Said in the notes on installing |
| 11 | Second look. The check by which the test of raising a limit knows a user who can raise limits never found one: it asked the shell for what no user is let do | Fixed; the test is also not run where it is itself under limits lower than those it asks for |
| 12 | Second look, low. A test of the crate took memory to be held on every 64-bit Linux (read); a converter given an endless time, or let make an endless file, made a number that is no limit (not reachable from a run); what a run says where two kinds cannot be limited was not tried; a converter in two rules was not tried | Fixed, with tests |
| 13 | Second look. Still let through: a launcher that goes on when it could not set a limit, and a converter whose launcher failed taken as one that did well. Neither can be made to happen on a system that holds a process to all three | `DEFERRED.md` |
| 14 | Not held by a test: that limits are set after the launcher is told to start, and before it confines itself. Either order holds the process to them, and no test tells them apart | `DEFERRED.md` |

On CI afterwards: on Windows, where nothing is limited, the tests pass
(a run that says limits does not begin; converters run without). On
macOS the tests that a process is held to its seconds and to the length
of its files pass; the test that it cannot lift them did not, and is
run on Linux only until it is known why (`DEFERRED.md`).

What was run at the end: both crates' tests and the Python tests, the
pinned vectors and the profile check (the kernel's rules are not
changed), the deliberate faults for this change, and the `documents`
profile from end to end, confined, with its converters held to their
limits. A Word document made to take memory, which took 1.5 GB without
a limit, ends as a converter that failed with one.
