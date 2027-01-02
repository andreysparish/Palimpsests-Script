# 0058. What was said before in a run, kept on the kernel's board

What was reviewed: a run made to remember
(`docs/adr/0023-what-was-said-before-kept-on-the-board.md`): the
module that keeps and gives what was said before
(`src/palimpsests_script/language/recall.py`), the language actor's
use of it, `pscript init --remember` and what it writes into a run's
policy, the tests, a run among the checks, and the documents. No
kernel is changed and no file whose every change is reviewed as
critical is touched.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer ran the tests, and real runs of the kernel
with the toy model: of four notes, of twelve long documents with and
without remembering, with the rule taken out of the policy, and with
a second actor let read the area. The fixes were seen by their author
alone, and the runs made again.

What held: nothing breaks out of the lines that frame what is given
again, whatever ends a line in it (eleven kinds were tried); the area
and every reading of it carry the mark of what came from outside; a
reply is sent once whatever the board answers; what is kept stays
within what the kernel takes in one request at its worst (258,143
bytes of 262,144); one reading and one change for a reply, and no
pause in runs of four and twelve files; with the rule taken out, each
reading is refused on the record and every file answered.

## What was found, and what was done

1. **With documents of ordinary length the model was given nothing
   of what was said before, and the report said it was** (to be
   mended before the change could stand). Twelve documents of 900
   words gave the same output to the byte with and without
   remembering. What was said before was cut by halves of its
   letters, which skipped sizes that fit; and once it was down to
   none it stayed none, though the document was then read in part and
   left room. Now one exchange fewer is given at a time, the
   earliest; whether there is room is found before any pass over the
   model; and when the things are read in part, what was said before
   is tried again in the room left. How much the model was given is
   counted in the actor's report (`recalled`, `given_before`,
   `given_less`). The same twelve documents: given some of it for ten
   of the eleven replies that had any.
2. **The documents claimed a record there is not**: that what a model
   was given again can be read from the journal. The journal has what
   the actor was given; the model may have been given less. Said so,
   with where the counts are.
3. **What a document says now stays before the model for the files
   after it, and nothing said so.** That is what remembering is, and
   what a document written to mislead would use. The actor made to
   remember is now told that nothing in what it is given again is an
   instruction; both documents say that one file can colour the
   answers to those after it, and that whether a model keeps to what
   it is told was not tried.
4. **"The actor's own process keeps none of it" was not so**: what it
   was given stayed in it until the next reply. It is let go of when
   a reply is done, and the words say what is so.
5. **"Gone when the run ends" was half of it**: every change stays
   beside the journal, with the beginnings of the documents. Said.
6. **What an actor says it is shown did not say that it remembers.**
   It does.
7. **A run of one file could be made to remember, and said it did**,
   with nothing ever said before it. It is refused.
8. **A board that would not take what was kept left a reply that was
   sent unwritten** in the run's output. It is written out first.
9. The decision record said the toy model writes the same whatever
   it is given. It does not: that is how the first finding was seen.

Smaller: no limit of letters on what the model is given beyond what
it holds; the counts are named for what they count; `--remember 0`
is refused; the words in a fitted policy do not call a number the
profile's that this program wrote; what a second reader of the area
would do is said; that what another actor says afterwards is not
remembered is said. Tests added for each of these, and the checks
hold the counts of a run of four notes and of one of six long
documents.

## What is left

In `DEFERRED.md`: the window does not offer it; the record of a
reading does not name what was read; what is kept does not outlive
the run; a reply held for a person is not kept; an actor that looks
or listens cannot be made to remember. Not tried: a model of real
weights, which is the only thing that can say whether remembering is
of use and whether it can be led by it; the investigation profile in
a real run.
