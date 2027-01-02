# 0056. Budgets that fit a run of many files

What was reviewed: `pscript init --files N` writing into the run's
`policy.toml` budgets that fit as many files
(`src/palimpsests_script/starter.py`, `budgets_for`), its tests, a run
of thirty long documents added to the checks, and the documents. No
file whose every change is reviewed as critical is touched: the
kernels count as they did, and only the numbers a made run begins
with are other.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer made and ran real runs with both the code
before and the code after, and put a program in an actor's place that
does nothing but send, and another that does nothing but ask for
steps. The fixes were seen by their author alone.

## What was seen

With the code before, thirty files there as the run began: short
ones, the reader paused at its twenty-first message
(`budget:messages`); long ones, paused after seventeen (`budget:
steps`). The run then waited for a person, for no fault.

With the change, every run tried went to its end with no actor
stopped and nothing denied: documents with 2, 21, 30, 100 long files
and 100 and 1000 short ones; pictures, sound and investigation with
30. A run of one file has the profile's policy to the byte. Runs of
2, 166, 167 and 1000 files are made and packed in all four profiles.

Messages are counted for each actor that sends, and only when it
sends. In the four profiles an actor sends one for a file. An actor
that only sends was paused at exactly the number written (1019, in a
run made for 1000).

Steps: a program that only asks for steps reached some 320,000 in a
minute on the machine of the review, and was not paused under the
most a budget can be (1,000,000). So the most does not bring the
pause back; and from some fifty files on, the budget on the reader's
steps stops nothing there. The documents say so.

Nothing else sized for one file was met, up to 1000 documents.

## What was found, and what was done

Nothing that had to be mended before the change could stand. Three
things were to be mended, and were:

1. **The new check held that sixty files left the run.** The toy
   model's reply can have nothing in it and is then not written out
   (one or two in a hundred, in the reviewer's runs); thirty files
   happen to give sixty today. It now holds what the checks beside it
   hold: that each file that left the run is on the record.
2. **"That is all such a run can rightly send … an actor that sends
   more is still paused"** was not exact: the profile's own room stays
   (nineteen messages), and the count is within a minute. Said as it
   is.
3. **The decision record of runs of many files** (`docs/adr/0019`)
   still said the budgets are for one file and that a paused run
   cannot be set going. It says what is so now.

Smaller: a test's case that was no policy at all, and so showed
nothing, is replaced by four that are policies written otherwise; two
budgets written alike are tested; the new check shows the end of what
the run printed; the changelog and the install guide say that a run
made before keeps its policy.

## What is left

In `DEFERRED.md`: a budget that holds an actor back until its window
has room, in place of pausing it for a person, which would need no
number to be guessed; budgets on what else is counted; a run let to
take more files than it was made for. Not tried: models with real
weights, Windows and macOS for the run itself, more than thirty files
in the profiles other than documents.
