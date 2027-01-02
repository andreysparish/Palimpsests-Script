# 0033. Limits on Windows

What was reviewed: the limits a process is held to on Windows, through a
job (`confine/src/limits/job.rs`, new, and `confine/src/limits.rs`), what
a run says of them (`kernel/src/limits.rs`), the tests
(`kernel/tests/limits.rs`) and the words about them in the sources.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change. The fixes were seen by their author alone.

How: this code is built only for Windows, and the review was done on
Linux. The new file was built there in a crate of the reviewer's with
the same lints, which checks its types and its lints and not that it
links or runs; the structures were built and their sizes and the place
of every field printed, on x86-64, and reasoned for 64-bit ARM and
32-bit x86; the rest was read against the system's documentation as the
reviewer knew it, with no network. The tests were walked through by
hand for Windows and for macOS, and run on Linux. **Nothing here was
run on Windows by a reviewer**: that it builds and that the tests hold
there is what the build's Windows job says, and nothing more.

What held: the structures are laid out as the system's headers have
them (64 and 144 bytes on 64-bit, every field where it is); the numbers
of the flags and of the kind of information; the five calls as declared;
the handle is closed on every path, before the program is started, and
is not passed on; the error is read right after the call that failed; a
job lives on with its limits while a process is in it, and one cannot
leave it; what the launcher starts, confined or not, is in the job;
ending a process and what it started, as the watchdog does, is as it
was.

| # | Found | What was done |
|---|-------|---------------|
| 1 | The test of what a process starts went past its limit for about a second; the system looks at a job's seconds from time to time, and could miss it | Where processes are held together the test starts a dozen, one after another, each within the limit and all of them far past it |
| 2 | The new file with `unsafe` was not among those whose change takes a review | Added to `REVIEW-CRITICAL.txt` |
| 3 | On a 32-bit Windows a limit on memory above what is counted there became a lower limit than was asked | Refused: nothing is started |
| 4 | Words in the sources said what is true of Linux and macOS alone: that limits can be lowered afterwards, that all is on 64-bit only, that memory is address space, that each process is held by itself | Said for each system |
| 5 | A line of a comment in `kernel/src/limits.rs` began in the middle of a sentence | Its beginning put back |
| 6 | A failed process in a job was said to have nothing written of it; whether a machine set to keep images of failed programs still does was not known | Said only that nothing is shown |
| 7 | The bound on how soon a process is ended at its seconds left little room if the system looks rarely | The process is kept busy longer and the bound is wider |

Not known, and so not claimed: how often Windows looks at a job's
seconds; the code a process ends with at that limit; whether the
machines of the build put a process in a job of their own that refuses
another inside it. The test of converters under limits ran on Windows
to its end for the first time with this change.
