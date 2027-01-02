# 0030. Journals of the Palimpsests library read; a run that looks into a journal

What was reviewed: the reading of records the Palimpsests library writes
(`kernel/src/library.rs`), what `pscript-journal-text` says of a journal
that holds them or anything else besides a run's own events
(`kernel/src/telling.rs`, `kernel/src/bin/pscript-journal-text.rs`); and
the language actor reading things and writing its replies out as files
(`src/palimpsests_script/language/actor.py`), the `investigation`
profile, and `pscript init` making a run from it
(`src/palimpsests_script/starter.py`, `cli.py`), with their tests, the
CI step and the documents.

Who reviewed: two AI reviewers the first time and two the second, each
on a copy of the tree, none of whom wrote the change. Each ran what it
claims unless the row says "read": journals of their own making against
the built program (the second reader also 9,000 random and mutated
journals, with no panic, no text over its limit and no broken fence),
mutations of the source against the tests, the profile from end to end
against the built kernel with the toy model. The tables of names and
widths were compared with the library at 0.16.1 and agree. Nothing was
run on Windows or macOS, and nothing with a model that has learned
weights.

The fixes to the second look's findings were seen by their author
alone.

## Reading a journal of the library

| # | Finding | What was done |
|---|---|---|
| 1 | High. A key number in a header made an event that names no profile disappear from the line with the verdict | Fixed. An event whose header says it is sealed is counted as that, said in the verdict, and is not an event of the library |
| 2 | High. Events that looked like the library's were taken from the count of events that name no profile by the smaller of the two numbers: a run's unnamed events could hide behind them | Fixed. Counted record by record |
| 3 | Medium. Memory of about twenty times the file | Fixed for items (lazy reading, bounds on what is shown of a record). Second look: about fifty times for a table. Fixed: a body is found to be a table without keeping any of it, and one of more than 1 MiB is not read to be shown. 50 MB cases now take under 200 MB |
| 4 | Medium. Items of the header and of the body could not be told apart; an item there twice was not marked, though the library takes the first | Fixed |
| 5 | Medium. Widths were not held: a value of the wrong width was shown as if it were right | Fixed: said to be not as it is to be, with its length |
| 6 | Medium. Records of the library's kinds in a run's journal left the verdict clean | Fixed where a run's events stand beside them. A journal of the library alone has a clean verdict on purpose (see 9) |
| 7 | Low. An unknown format read as the first; "sealed" said as a fact; names that misled; no word on what the counts over a window are under another profile; a later part of a cut journal | Fixed. Second look: the paragraph on a later part explained away any damage. Reworded: it explains the missing beginning and nothing else |
| 8 | The tests did not hold the tables | A table of every item, value, kind and type, written apart from the code; deliberate faults |
| 9 | Second look, medium. Records of the library's kinds that were not read (sealed, or not items) left the verdict clean, and the count said they were read | Fixed: counted, and said in the verdict |
| 10 | Second look, medium. An event of more than 16 MiB was counted twice, and taken from the events that name no profile | Fixed: counted as the check of the chain counts it |
| 11 | Second look, medium. Time went with the square of the number of wrong bodies: 19 s for 400,000 | Fixed: 0.2 s |
| 12 | Second look, low. A table event of an unknown format was shown as a checked one; a wrong body was not said on its line | Fixed |
| 13 | Second look, low. A long record lost what is said of it in brackets | Fixed: that is written after the cut |
| 14 | Second look, low. A kind, or a profile's name, could hold what this program says of a record | Fixed: in quotation marks unless it is made of what names are made of |
| 15 | Second look, low. A small `--at-most` cut the verdict with no mark | The least that can be asked for is 4,000 |
| 16 | Second look, low. A run's event with a header of someone else's, or one that says the body is sealed, and an opening record with a body, were shown as any other | Marked, and said in the verdict. The header of an opening record is not shown: `DEFERRED.md` |
| 17 | Second look, low. Small things: where a header fills what is shown; a cut inside an escape; a defective record not marked on its line; WITNESS widths | `DEFERRED.md` |

## The actor, the profile and the starter

| # | Finding | What was done |
|---|---|---|
| 18 | High. A journal's text that did not fit the model left both actors waiting an hour, and the run's end did not say why. Whoever wrote the journal could bring that about | Fixed. Less of the thing is read, by halves down to 64 letters; a message that still cannot be answered ends the actor at once with 4 and the reason in its report. The reviewer is not told and waits its time out: `DEFERRED.md` |
| 19 | High. The analyst wrote a second finding without the journal before it | Fixed. One turn; then it hears the reviewer |
| 20 | Medium. A thing that could not be read was passed over; a reply held for a person was written out all the same; the reviewer's wait began with the run; the CI step could hang | Fixed |
| 21 | Low. The end of a thing in the prompt could be forged by the thing; any text of 64 hex digits was taken for a thing; the name of what is written out was tried with one number only; a reply not written out ended with 0 and left its file; answers of the kernel's that were none were passed over; `pscript init` did not find the converter beside `--program`; unknown keys of a profile's run were passed over | Fixed. The actor is told where its things are by the kernel, not by its description |
| 22 | Second look, high. A second journal, come while the analyst wrote, was taken for the reviewer's word: the analyst ended, the reviewer's reply was refused, no verdict was written, and every process ended with 0 | Fixed. What comes from outside the run is not the word an actor waits to hear. The documents said a second journal did no harm, and now it does none |
| 23 | Second look, medium. A reply the kernel refused to send was not a failure: the actor waited its whole time for an answer to it | Fixed: it ends at once with 4, and says so |
| 24 | Second look, medium. Mutations the tests let through: the end after an unanswered message with one turn, the exit with 5, what the report says | Tests added |
| 25 | Second look, low. Reading less began from what could have been read, not from what was: the same prompt up to fourteen times. Nothing less was tried below 128 letters | Fixed |
| 26 | Second look, low. With several things in one message, one can hold the lines that stand around another | The documents say so. The profile has one thing a message |
| 27 | Second look, low. A file left where the kernel takes it from on other failures; a message that is none ended with a bare error; `file_out` answered with nothing counted as written | Fixed |
| 28 | Second look, low. An empty finding ends with 0 and writes no file; a decision record still said an actor goes on after a message it cannot answer | The documents say so |

## What was run

- Both kernels' tests, the pinned vectors, the profile check (none of
  this changes the kernel's rules: no vector changed).
- Deliberate faults in the new code: every one is caught by a test.
- The profile from end to end, confined, on Linux, with the toy model:
  the journal is made into text, the finding and the verdict are written
  out, nothing is left where the converter worked.
- The journals of real runs, and one written by the library at 0.16.1,
  read with a clean verdict; the reviewers' own journals read with the
  verdicts intended.
