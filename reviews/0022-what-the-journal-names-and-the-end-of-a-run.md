# Review 0022 — what the journal names kept beside it, a run's last record, and nothing left running after a full stop

Scope: keeping what a record names by its digest (`Journal::keep`, the five
places in each kernel that record a digest, `kernel/src/bodies.rs`, the
`bodies` key and `--kept` in `kernel/src/run.rs`); `end_run` in both
kernels and the record `run_ended`; a run ending every actor's process
after a full stop; the script runners, vectors, fuzzer, tests and texts
that go with them. Reviewer: an AI reviewer that had not seen the code
being written.

How it was done: scripts were put through both kernels by hand and by the
fuzzer (9,000 random scripts); runs with stand-in actors were carried out
confined, with an actor given what it should not have, with the `stop`
and `end` files in every order, with the journal torn and with a bit of
it flipped; what was left in the directories and of the processes was
looked at after each. Eleven changes of the new lines were tried against
the tests.

Result: 10 findings — 1 high, 4 medium. No difference between the two
kernels was found.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A run could give an actor the directory in which what the journal names is kept: it was not among what no actor is given. A file already there under a digest was left without being read. So an actor given the directory to write could put its own text under the digest of a body another actor was about to send: the record named the digest, the file held the actor's text, and what was sent was never kept. It could also read and remove what others had said. The directory could be the watchdog's, the journal's own, or an actor's | Fixed. The directory, anything in it and anything it is in are given to no actor; it may not be, hold or lie in the journal's place or the watchdog's; a name that leads there is that place. What stands under a digest is left only if it is what the digest is of, and is written over if not |
| 2 | Medium. `end_run` did not take up a full stop made through the watchdog alone, as every other call does: a run so stopped was recorded as ended in order, and the stop was recorded only at the next start, after it. Both kernels. Not reachable through `pscript-run` | Fixed in both. The stop is taken up first, its record comes before the run's last one, and the run is not ended in order |
| 3 | Medium. `--kept` did not look at whether the journal holds: one torn in the middle of a record, one that was no journal, and one with a digest changed in it were read as far as they went and passed | Fixed. A journal that does not hold is not gone by, and that is what `--kept` then says |
| 4 | Medium. After a full stop the record of the stop and the watchdog's report say which actors were left running, the run then ended them, and nothing recorded that | Fixed. A run's last record says who was still there and was ended with it: after a full stop, those the stop spared |
| 5 | Medium. Six wrong versions of the new lines that no test noticed: no last record for a run asked to end or one whose actor failed; a failed last record not making the run one whose journal failed; `--kept` not looking under most kinds of record; a kernel keeping nothing under a tool's arguments or result. What the kernels kept was compared by digest alone | Fixed but for one. A journal used in tests refuses to keep under a digest what is not it, in both languages; runs asked to end and with a failed actor are tested for their last record; `--kept` is tested over a patch, a tool's arguments and its result. A run whose journal fails on its last record is not tested: in `DEFERRED.md` |
| 6 | Low. For a file that was there already the directory was not written through: a run cut off before that left a name that might not survive, and the next run took the file as kept | Fixed |
| 7 | Low. When something could not be kept the run said only that the journal could not be written | Fixed. What could not be kept, where and why, is said |
| 8 | Low. A run that a full stop had ended stayed open after the stop was reset: its end could be recorded after a second stop with no run begun between. Both kernels | Fixed in both. A reset ends what the stop ended |
| 9 | Low. An actor's exit told after a run's last record was written down at the next start, after that record. Both kernels | Fixed in both. Nothing of a run is recorded after its last record |
| 10 | Low. Texts that were not true: that actors are not given the directory, that no record names what was never kept (finding 1); that every message costs two more writes (so does everything else that is named, and only the first time) | True now, or rewritten |

Checked and found right: no actor's process, and nothing an actor had
started, outlives a full stop, with `stop` alone, with `end` before it
and after it, confined and not; the run ends with 3, the `stop` file
stays and the run's mark is removed. Asked to end alone, a run ends with
6 and leaves nothing. `end_run` is the same in both kernels before a
start, twice, after a reset, with the journal failing on the record or on
the stop's record that was owed, and cannot be reached by an actor. In
all five places a thing is kept after every check that can refuse the
call and directly before the record; what is refused is not kept. A
symlink under a digest is written over; a directory there fails the
keeping and the run ends with 4, its mark left.

Not done: the fixes have been seen by their author alone.
