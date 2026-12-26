# 0036. An operator's answer, while a run goes on

What was reviewed: how a run shows what a rule holds for an operator
and takes the answer (`kernel/src/held.rs`, `kernel/src/place.rs`, the
parts of `kernel/src/run.rs` that name and check the directory,
`pscript_confine::read_by_all`), the operator's side of it
(`src/palimpsests_script/held.py`, `pscript held`), the tests, the
deliberate faults, and the documents
(`docs/adr/0013-what-an-actor-carries.md`, `docs/INSTALL.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change; and after the fixes a second AI reviewer, on a copy of the
fixed tree, who had seen neither the change being written nor the first
review being answered. Both ran what they claim, on Linux with the
actors confined: runs with the directory in each place the confinement
lets every process read, and through links; held messages with what a
terminal acts on, with keys named as the kernel's, nested deep and
200,000 letters long, read back and compared; both answers at once;
answers with a time ahead of the clock, as a directory, as a pipe, as a
link; 20,000 held messages; the name rule over every code point in both
languages. The fixes made after the second look were seen by their
author alone.

What held: no name of a file leaves the directory (a hold is a number,
a digest is letters of a digest, and an answer is matched whole against
what was shown); what a run says and what `pscript held` prints has no
text of an actor's in it but escaped; places named with `..`, through
links, relative or not, are held against the actors' directories, the
journal, its head and key, the bodies, the things and the watchdog's
directory as they really are; an answer that is empty, half written,
wrong or too long is left and said once; an answer to what is no longer
held is refused by the kernel and said; a failing journal ends the run
as before; nothing in the new code can panic.

| # | Found | What was done |
|---|-------|---------------|
| 1 | The directory could be put where the confinement lets every actor read (`/usr`, `/opt` and the like): a confined actor read a message that was held and never approved. The same was so of the journal, the key, the bodies and the things | A run whose actors are confined does not begin with any of them in such a place (`place::apart`, the places from `pscript_confine::read_by_all`); held by a test |
| 2 | At its beginning a run removed every file in the directory ending in `.json`, `.tmp`, `.approve` or `.reject`: with the directory wrongly chosen, the run's own description | Only files named as the run names them are removed, and never a directory; held by tests |
| 3 | Actors that are not confined can write an answer, under any name; the documents said no actor is given the directory | Said when such a run begins, and in the documents |
| 4 | The file of a held message had what a terminal acts on in it as it was written (C1 controls, marks that turn text round), and what the model wrote stood before who sent it | Plain ASCII with all else escaped; hold, from, to, schema, labels and digest before the body |
| 5 | Answered both ways at once, a message was approved, by the order of the letters | Neither is taken until one is removed; said once |
| 6 | An answer with a time ahead of the clock was never taken and nothing was said; what is no file likewise | An answer is taken when it has been seen unchanged for a moment, by a clock that does not go back; what is no file is said once |
| 7 | `pscript held --approve 7` named a message by a number that begins again with every run | A message is answered by the name its file has, number and digest; the listing shows it |
| 8 | `pscript held` ended with a trace when the run removed a file while it listed | Passed over |
| 9 | The documents still said an operator cannot answer while a run goes on | Corrected |
| 10 | A directory that cannot be read and a file that cannot be removed were passed in silence | Said once |
| 11 | The two languages did not agree on what a name is, and both took letters that show as nothing | A name is of a-z, A-Z, digits and `. _ - @` in both; held by tests in both |
| 12 | A text in UTF-16 with half a letter at its end was read without it | Refused |
| 13 | Second look: a place named through a link to what is not there yet was taken as the link's own name, so a journal could still be made where every actor reads | A link is followed to where it says (`place::really`); held by a test |
| 14 | Second look: a body of many small things, a line to each, made a file many times its size, which `pscript held` then passed over as too long | The body is on one line |
| 15 | Second look: no test held that an answer written on is waited for anew | Held by a test |

Left, and said in `DEFERRED.md`: the name of a held message's file is
made of its body alone, so an answer written after a run was begun
again fits a message of the same number and body from another sender;
an answer's file is looked at and then opened, and who can write in the
directory can put something else there between the two; a name written
by hand in parts more than a moment apart is taken cut short; what
could not be shown is not shown again; nothing bounds how much is shown
at once; two runs with one directory clear each other's files; on
Windows and macOS this was run only by the tests of the build.
