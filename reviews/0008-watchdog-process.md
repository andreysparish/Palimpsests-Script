# Review 0008 — the watchdog as a process of its own

Scope: `kernel/src/watch.rs` and `kernel/src/bin/pscript-watchdog.rs` as
first written, with the changes to `kernel/src/broker.rs` that use them.
Reviewer: an AI reviewer that had not seen the code being written. It was
given what the module claims — a full stop that works when the kernel hangs,
dies or sends rubbish; a latch that outlives every process; a kernel that
stops itself when the watchdog is lost; a process id that cannot come to mean
another process — and asked to break each. It ran its own experiments on a
copy, changed the code to see which tests would notice, and changed no file
of the repository.

Result: 9 findings — 3 high, 6 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A `stop` that was a named pipe hung the watchdog for good while it read the operator's name: no stop by file, by silence or by loss of the kernel | Fixed. Every process is signalled first; the name is read after, aside, with a limit of time, and only from a regular file |
| 2 | High. A watchdog that hung was never found: the kernel sent beats and expected nothing back | Fixed. Every beat is answered; a beat unanswered for the agreed silence is a lost watchdog, and the kernel stops everything |
| 3 | High. Whether a process could be signalled was not looked at, and the report said "killed" when nothing was — as when an actor has filled the process table and the signalling program cannot be started | Fixed in part. The report tells what was signalled from what was not, and what could not be tried is tried again for as long as the watchdog runs. Ending a process still needs one to be started; stated as a limit |
| 4 | After a stop and a reset in the kernel, the same broker could start again, under the latch and with no working watchdog | Fixed. A broker that was stopped with its watchdog does not start again |
| 5 | What left an actor's process group — a session of its own — outlived the stop, while the text promised "with what it started" | Stated. The text says process group; the rest comes with confinement |
| 6 | Once the kernel process is gone, nothing holds the ids of the actors' processes, and an id could come to mean another process before the watchdog signals it | Fixed on Linux: an id that has come to mean a later process is left alone. Stated as a limit elsewhere |
| 7 | A full stop made because the watchdog was lost left no latch | Fixed. The kernel's side writes the `stop` file itself, also on its own full stop, at once |
| 8 | A latch or a report that could not be written was not noticed | Fixed. The report and the notice to the kernel say whether the latch was written, the notice whether the report was; the kernel's side sets the latch when the watchdog could not; both files are made durable |
| 9 | Waiting for an answer from the watchdog had no real limit while other answers kept coming | Fixed |

Faults the tests did not notice were turned into tests where a test can show
them: a start after a stop and reset, a stop made before the start, waits
longer than the silence, the `stop` file seen under a stream of frames, a
hung watchdog, a `stop` that cannot be read. Faults for the two modules
are in `tools/faults.py`.

## Left open

- Not under test: that an ended process is collected only after the
  watchdog has confirmed forgetting it; that a lost watchdog is ended for
  certain.
- Nothing here has been run on Windows by hand; the tests run there in CI.
- The fixes above have not had an independent pass.
