# Review 0003 — the kernel in Rust, against the reference

Scope: the new crate `kernel/` (`canon`, `model`, `policy`, `journal`,
`watchdog`, `kernel`, `script`, the replay program and the vector test), and
on the Python side what was changed so that both kernels write the same
records: integers only, bounded nesting, fixed refusal words, the script
runner. Reviewer: an AI reviewer that had not seen the code being written. It
was given the rules, the limits already accepted, and both kernels; it was
asked for differences between the two, broken rules, panics reachable from a
caller, and faults in the Rust kernel that the tests would not notice. It ran
both kernels and did not change any file.

Result: 14 findings — 3 high, 11 medium. All but the last part of one were
shown by running code.

## High

| # | Finding | Outcome |
|---|---|---|
| 1 | A budget window written as a fraction was read as two slightly different numbers by the two kernels: different policy digests, and a budget that fired in one and not the other | Fixed at the root. A window is now whole milliseconds (`window_ms`); no fraction is left anywhere in a policy |
| 2 | The Rust script runner replaced a mis-typed optional argument with its default and went ahead: a stop request with `why: 5` stopped the actor in Rust and was denied in Python; a full stop with a mis-typed operator stopped nothing in Rust | Fixed. Both runners check how every call is written before the kernel is called; a call written the wrong way is not made. In the kernels a full stop is never refused over a name: one that cannot be recorded is replaced with `(not text)` |
| 3 | Python: `true` was taken for call or hold number 1, and any value given as a call id went into the denial record unchecked — with the file journal, a way for an actor to take the journal down | Fixed. An id is a whole number from zero up and nothing else; a value that cannot name a call is recorded as `null` |

## Medium

| # | Finding | Outcome |
|---|---|---|
| 4 | Python: a full stop given an operator that cannot be recorded left a report that could never be written, so no later start succeeded; `recover_journal` did not check its operator | Fixed, with 2 |
| 5 | Other mis-typed arguments: Python recorded a denial or raised, Rust returned an error | Fixed, with 2. In the Python kernel a message's labels must be a set or list, and a patch or arguments a table |
| 6 | `-0` is the integer 0 to one reader and a fraction to the other | Fixed. The strict reader of script files refuses it, as the Rust one does |
| 7 | Integers Python accepts and Rust cannot hold: a policy version or a call time beyond 64 bits | Fixed. A version is 0 to 2^63 - 1; a call time that is not a 64-bit integer makes the script invalid in both |
| 8 | Rust: clock arithmetic could overflow at the far ends of the range — a silent miss of a budget in a release build, a panic in a debug build | Fixed. Both kernels keep a clock reading within 0 to 2^63 - 1 |
| 9 | Rust: the full stop read the clock before it latched, so a failing clock could leave the system unlatched | Fixed. The clock is read after everything is stopped; if it fails the time is -1 and the record waits |
| 10 | Rust: public methods let a caller release the latch and rewrite the journal with no record | Fixed. They exist only under the `harness` feature, which the tests and the replay program use and nothing else should |
| 11 | Both: a full stop during a journal outage threw away the outage's unrecorded moves and the stops that were owed | Fixed. They are kept and written when the next run starts: the moves as they happened, the owed stops as refused because the run ended first |
| 12 | Files the Rust reader refuses whole — a lone surrogate, a number out of range, nesting past its limit — were run by Python | Fixed. `load_scripts` refuses the same files; the nesting limit of a script file is stated |
| 13 | Twenty-odd deliberate faults in the Rust kernel passed every test: budget boundaries, the nesting and text limits, numeric limits, the rank of holding against switched, a label added before its record, operator checks, null-valued keys, and several orders of record and effect | Fixed. Fifteen scripts and a set of boundary policies were added. `tools/faults.py` then put 49 deliberate faults into the Rust kernel one at a time, and the tests catch every one. A fiftieth was dropped from the list because it changes nothing that can be observed (a stopped actor's queue is never read again). The random comparison now compares text, not values that Python counts as equal |
| 14 | Both: a call from an actor that is not running was refused with nothing recorded | Fixed in part, on purpose. The first such call after the actor was stopped is recorded; its repeats are not, until an operator resumes it, so that a stopped actor cannot fill the journal |

## Left open

- The fixes above had their own independent pass: review 0004.
- The limits carried over from 0002 stand: loops through the board, callers
  naming themselves, a late-recorded full stop out of time order.
