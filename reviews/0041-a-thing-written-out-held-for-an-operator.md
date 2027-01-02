# 0041. A thing written out, held for an operator

What was reviewed: `hold` on a rule for files written out, in both
kernels (`kernel/src/kernel/files.rs`, `kernel/src/kernel.rs`,
`kernel/src/kernel/things.rs`, `kernel/src/policy.rs`,
`kernel/src/policy/search.rs`, `kernel/src/wire.rs`,
`kernel/src/script.rs`, `kernel/src/journal.rs`;
`src/palimpsests_script/_files.py`, `kernel.py`, `policy.py`,
`script.py`), how what is held is shown and answered
(`kernel/src/held.rs`, `kernel/src/broker.rs`, `kernel/src/store.rs`,
`src/palimpsests_script/held.py`), a language actor told that its file
waits (`src/palimpsests_script/language/actor.py`), the three events in
the profile, the vectors, the deliberate faults, the fuzzer, and the
documents (`docs/adr/0013-what-an-actor-carries.md`, `docs/INSTALL.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change, and ran what is claimed: both kernels against the vectors
and against each other on 2000 scripts made at random, the tests of the
kernel's interface and of the held directory, a whole run made to lose
a waiting thing, and 17 changes of single lines against the tests. The
fixes were seen by their author alone, who ran the faults again.

What held: nothing was found to leave without an operator's approval;
both kernels do the same in the same order, with the marks and the rule
of the moment the thing was asked for; a new run begins with nothing
waiting, and after a full stop, a reset or a failed journal no answer is
taken; holds of messages and of things share their numbers without
being taken for each other; what is held is not made ready to leave,
and what was made ready is given up on every way out of an answer; the
bytes that leave are held against the digest that was approved; a
policy that holds nothing written out has the digest it had.

What was found, and what was done:

1. **Blocker.** A thing that waited was held by no one once its actor
   let go of it. A file of the same bytes coming in to be made into
   something else was then forgotten by the store, the waiting thing
   with it; approved, it could not be written, which was taken for the
   journal failing, and the run ended. *What waits is held by the run:
   both kernels say so when asked whether a thing is held. A test of
   the kernel's interface, a test of the reference kernel, a fault.*
2. A held thing that could not be written out when it was let go ended
   the run, as an actor's own does. *It is recorded as not let out, with
   why and by whom it was let go, it is held no longer, and the run
   goes on. The test journals of both kernels can refuse a thing while
   staying well; a script in the vectors.*
3. A rule that holds could be gone round by size: a later rule that
   takes larger things let the same thing out unheld once it was made
   larger, and no check said so. *Found before a run, in both kernels,
   as a mark being a way out is; vectors, and a test of its words.*
4. The fuzzer hardly reached what was changed. *In one script in a few
   the worker is handed a thing and asks for it out under a name a file
   can have; answers go to more of the numbers given; the journal is
   made to fail at the three new events, and the place to refuse.
   Counted over 1500 scripts after: 453 held, 85 let go, 103 not.*
5. The two kernels gave their findings in another order (the harness
   sorts them, so no vector saw it). *The same order.*
6. An operator's name not looked at when a thing was let go was caught
   by no test. *Tests in both kernels, a fault.*
7. Words: what is let go may be written under the name beside the one
   asked for; a journal that fails as a thing is let go; `pscript-run`
   ends when its journal does; the held module and command spoke of
   messages alone; the list of what is not done still named this. *Said
   as it is.*

Left as it is, and listed as not done: no test holds that what was made
ready for a thing is given up when its approval then fails (the kernel
does it; a change of that line was not caught); a rule for files
written out that is never come to after one that holds all the same is
not said before a run; the path shown for a held thing is as the system
gives it, and was not tried on Windows; the kernel's interface has no
test of an unheld `file_out` of its own (the vectors and the whole-run
tests hold it).
