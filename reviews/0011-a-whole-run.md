# Review 0011 — a whole run as one program

Scope: `kernel/src/run.rs`, `kernel/src/bin/pscript-run.rs`, `pscript pack`
and `examples/hello`, with the broker and the watchdog as a run uses them.
Reviewer: an AI reviewer that had not seen the code being written. It ran
the built programs: ended the run's program at chosen moments with up to 150
actors, made the journal fail by limiting its size, gave the run a reader
that does not read, started two runs at once, compared the two policy checks
on generated policies, changed the code to see which tests would notice, and
changed no file of the repository.

Result: 10 findings — 2 high, 8 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A fallback or operator actor outlived the run: when the run's program was ended the watchdog left it running with no kernel, and after a full stop the run could only be ended by ending its program, which orphaned it | Fixed. The watchdog leaves such processes running only on a stop that was asked for while the kernel is there. When the kernel is gone, broken or silent it ends everything, and after a full stop it ends what that stop left, with a report of its own |
| 2 | High. A run's program ended during the start could leave one actor's program running that the watchdog did not hold yet | Fixed. Every actor's program is started through `pscript-launch`, which begins it only on a word sent after the watchdog has taken the process, and ends if the kernel is gone before |
| 3 | A run in which every actor's program failed ended as done, and the example's check in CI passed for it | Fixed. How a process ended is in the record of its exit; a run whose actor ended by itself with a failure ends with 5. An actor's process starts in the description's directory. CI looks for the exchange in what the run shows |
| 4 | The example waited for ever when one of its actors failed | Fixed in the example. A run still has no limit of time: left open |
| 5 | A reader of the run's output that did not read stopped the run: the kernel waited on the output and was taken for silent | Fixed. Lines are written out by a thread of their own; a line there is no room for is left out, and the number is said |
| 6 | A stop made while a run was starting was said as a refusal | Fixed. A start that fails with the `stop` file there ends as a full stop |
| 7 | Some refusals came after the journal had been opened, each leaving an opening in it | Fixed for what can be known beforehand: the silence, an actor given twice, every program being there, texts a process cannot be handed. A start that fails later still leaves an opening, and the description says so |
| 8 | An actor's program was not looked for on the operator's `PATH`, and an actor's own `PATH` could redirect it | Fixed. A bare name is looked for once, before anything starts, on the `PATH` of whoever starts the run |
| 9 | `pscript pack -o` into another directory moved the journal and the `stop` file; it passed on shapes the run then refused | Fixed. The JSON is written only beside the run's file; the shapes are checked |
| 10 | A test of the run was not sound under load | Fixed. It waits for every actor to be started, and for the report |

## Checked and found sound

A journal that fails mid-run (the run ends with 4, every process ended, the
journal sound and continued by the next run); output that is closed or
full; two runs on one journal, and on one watchdog directory; odd journal
paths; descriptions of the wrong shape refused before anything is made; the
two policy checks agreeing on 36 policies.

## Left open

- Not run: Windows paths; descriptions that are not UTF-8 or very large; a
  wall clock that steps during a run.
- Not under test: the run's ending when the journal fails; that an event is
  shown only after it is kept; what goes into the id of an opening; a stop
  made in the moment of starting; an actor registered after a stop.
- These fixes have had no independent pass.
