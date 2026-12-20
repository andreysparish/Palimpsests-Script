# Review 0006 — the process boundary

Scope: `kernel/src/wire.rs` and `kernel/src/broker.rs` as first written, with
the two small additions to the kernel they use. Until now callers named
themselves; the boundary is what makes a caller whoever its channel belongs
to. Reviewer: an AI reviewer that had not seen the code being written. It was
given six claims the code makes — no call as another actor, no operator
action from the wire, unreadable requests denied and bounded, no actor able
to hold up the kernel or the others, processes following the kernel, no
panic or unbounded memory — and asked to break each. It ran its own actors
against the broker and changed no file.

Result: 10 findings — 3 high, 7 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A message as large as a frame may be could be sent, but the answer carrying it to the receiver was a few bytes too large to write: recorded as delivered, never received, and the receiver's channel silently dead | Fixed. A request may be 256 KiB; an answer has four times that. A channel whose answer cannot be written is closed and seen as closed |
| 2 | High. An actor could attach a label of its own to a message, and with a made-up "outside data" label take from its receiver the power to have anyone stopped | Fixed. There are no labels on the wire: a message carries the labels the kernel gives it |
| 3 | High. An actor that sent many requests at once and read every answer was still killed, depending on how threads were scheduled | Fixed. Each actor has sixteen places for requests not yet answered and read; one more waits. An actor that does not read stalls itself and is not killed |
| 4 | A full stop left processes running when the kernel held no state for their actor: before a start, or for a process given a name the kernel does not know | Fixed. A full stop ends every process but those of fallback and operator actors, whatever their state; a process may only be given to an actor of the kernel, and one each |
| 5 | Ending an actor's process left what that process had started | Fixed where the system has process groups: each actor leads a group, and the group is ended. Not on Windows |
| 6 | An actor's process inherited the broker's environment and error output | Fixed. It starts with an empty environment plus what is given for it; its error output goes nowhere |
| 7 | Processes followed the kernel only when a request came in; operator calls made straight on the kernel left processes behind, and a new run could start with no processes | Fixed. Operator calls go through the broker, which makes the processes follow at once; the kernel can be looked at, not changed, from outside; a start is refused once any process is gone |
| 8 | What an actor sent just before it exited is still acted on | Kept, and stated: it was sent by that actor, in that order. What was waiting when the kernel ended an actor is dropped |
| 9 | One test rested on a sleep, and the stub actor could give up silently | Fixed |
| 10 | Ten faults in the two modules passed the tests | Fixed for eight, which are in `tools/faults.py` with seventeen more. Two are not tested: that an ended process is collected, and how many requests may wait in all |

## Left open

- The fixes above have not had an independent pass.
- Ending a process group is done by running the system's `kill`; if that
  cannot be run, only the actor's own process is ended.
- Nothing here confines a process. The boundary settles who is calling, not
  what a process can do outside its pipe.
- The tests run real processes and depend on timing only through generous
  limits; they have been run repeatedly on one machine, not under every load.
