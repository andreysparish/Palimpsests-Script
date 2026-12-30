# 0055. The window's catalog knows its models by their SHA-256

What was reviewed: the window having each model's file of its catalog
read whole once, away from the page, and handing what was found to
`pscript init` when a run is made: `pscript model-digest`
(`src/palimpsests_script/cli.py`), the core (`gui/core/src/models.rs`,
`make.rs`, `examples/walk.rs`), the shell (`gui/src-tauri/src/lib.rs`),
the page, the job `walk` of the checks, and the documents. None of it
is among the files whose every change is reviewed as critical; it was
reviewed all the same, as the window's steps are.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer ran the core's tests and the packer's, packed
runs with the real programs and files changed under them, and read the
shell and the page, which cannot be built or opened where the review
was made. The fixes were seen by their author alone.

What held: nothing was found by which the new code puts a wrong
SHA-256 to a file whose length or date changed. A file written while
it is read is found out three times over (by the program that reads
it, by the shell's look before and after, and by the packer when the
run is made). The window's reading of a file's date and the packer's
are never held against each other. The same path goes to `--model` and
to `--model-digest`. A file that cannot be read is not tried without
end. A catalog kept by an earlier version is read as one with nothing
found yet.

## What was found, and what was done

1. **The catalog's file could be spoilt, and the catalog then lost at
   the next start** (to be mended before the change could stand). The
   shell wrote `models.json` from several places after letting the
   catalog go, and now a writer runs unasked beside them: two writings
   at once could leave a file that is not JSON, which is read as an
   empty catalog. The file is now written with the catalog held, and
   beside itself and put in its place whole.
2. **An answer that came late could undo news on the page**: the
   catalog as it was before a file was read, arriving after the news
   that it was read, left the page saying "not known yet" for good; and
   old news could bring back a model that was taken out. Each state of
   the catalog the shell tells now has a number, and the page keeps the
   latest by it (`gui/src/backend/latest.ts`, with a test).
3. **A wrong or old `pscript` left every model unread until the window
   was opened again.** Choosing the program, or looking for it again,
   now has the files tried again.
4. **The page said a file "is being read, or is waiting its turn"**
   when it was neither (no `pscript`; a reading that failed). It says
   "not known yet", and the note under the list says when nothing is
   read. That a reading failed is still not shown: in `DEFERRED.md`.
5. **A known file replaced since the catalog last looked was waited
   for two minutes only**, while the packer read it whole. As a run is
   made the files are looked at again: of one that changed nothing is
   said to the packer, and it is waited for by its length.
6. **What was found of a file was checked as the program printed it,
   and not as it was read back from the catalog's file.** A hand-written
   entry was kept, and making a run then failed for good. It is checked
   wherever it is used. (Nothing could be passed to the packer as an
   option by it: tried, and refused by the packer.)
7. **The window weakens what a run's record shows, and did not say
   so.** Before, a run made in the window read the file; now it rests
   on a reading that may be days old, for as long as the file's length
   and date stand. That is the purpose of the change. The page, the
   install guide and the decision record now say it, and say what does
   read the file (`check_models = "sha256"`, `pscript check-models`).
8. **The job `walk` did not run when only the packer's `weights.py`
   changed.** It does.

Smaller things done: a date of twenty digits is not taken (the packer
takes nineteen); the reader's flag is taken down whatever ends the
reading; the stand-in program of a test sets a file's date in a way
BSD's `touch` takes too; the walk stops if a run was not made as it
should be, where it only printed so; the merging of the catalog after
a look is in the core, with a test; the Ukrainian of one sentence.

## What is left

In `DEFERRED.md`: the reading is not stopped when the window closes;
it is not held back while a run goes on; a file can be read twice at
once (by the window and by a run being made of it); a failed reading
is not shown; while a run is made of an unknown model the page says
only that it is being made; no button to have a file read again; the
SHA-256 the fetch program found is not taken over. The shell has no
tests of its own, by its nature. By hand, in a window, by whoever
opens one: close it during a reading; choose `pscript` after starting
without it; take a model out while it is read; replace a large known
file and make a run at once; open the window again and see the
SHA-256 still there. Windows and macOS: not tried.
