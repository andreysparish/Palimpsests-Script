# Review 0009 — an actor's exit, and processes for a new run

Scope: the `actor_exit` rule in both kernels with its scripts, and in
`kernel/src/broker.rs` the telling of an exit to the kernel and the starting
of processes, and of a watchdog, for a new run. Reviewer: an AI reviewer that
had not seen the code being written. It was given the intended rule and asked
for differences between the kernels, holes in the rule, and paths in the
broker where an exit is lost or made up. It ran both kernels on scripts of
its own (about 35,000 exits), ran its own actors against the broker, changed
the code to see which tests would notice, and changed no file of the
repository.

Result: 8 findings — 1 high, 7 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. After a start that failed, a stop made by the watchdog was neither recorded nor latched in the kernel, and the next start needed no reset | Fixed. The broker makes the watchdog's stop the kernel's whenever the kernel is not latched, whatever state it is in |
| 2 | After a start that failed, the first request of a newly started process ended the run again and with it every process, with nothing recorded | Fixed in the kernels: one that has been reset stays ready when a call reaches it before the next start. The processes stay and are used by the next start |
| 3 | A process that ended while something it had started held its pipes open was never seen to end | Fixed on Linux, where an ended process can be seen without collecting it. Elsewhere it is seen when the pipes close; stated |
| 4 | An exit after a full stop, or after the reset, was lost, and the process silently replaced | Fixed. It is recorded when the next run starts |
| 5 | A full stop reported an actor that had gone as left running, or as having reached its safe state | Fixed. An actor that is gone is in neither list |
| 6 | A fallback that had gone was still switched to | Fixed for what comes after: a stop that would switch to it pauses instead. An actor already switched to it stays so; what should follow is the owner's to decide |
| 7 | An actor that had gone could still be moved to killed, and the record said the kernel had ended it | Fixed. Stops on an actor that is gone are refused |
| 8 | `close` was not final: a later `start` brought every process back | Fixed. A closed broker starts nothing more |

Faults the tests did not notice: the order of late exits and late stops, an
exit lost when its record fails a second time, and a start that ignores a
closed broker now have scripts or tests, and are in `tools/faults.py`.

## Left open

- Not under test: that a start while running starts no process; that a
  fallback that is gone gets a process again at the next start; the reason
  given when an actor stops taking answers.
- That the watchdog's stop after a failed start becomes the kernel's
  (finding 1) has no test of its own.
- The fixes above have not had an independent pass.
