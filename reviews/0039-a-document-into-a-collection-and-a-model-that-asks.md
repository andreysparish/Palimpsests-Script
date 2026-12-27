# 0039. What a run keeps to be read: a document into a collection, and a model that asks

What was reviewed: the command that puts a document into a collection
as a text (`src/palimpsests_script/shelf.py`, `pscript shelf` in
`src/palimpsests_script/cli.py`), a language actor asking the run's
knowledge before it answers (`src/palimpsests_script/language/actor.py`),
the tests (`tests/test_shelf.py`) and the documents
(`docs/adr/0014-what-a-run-keeps-to-be-read.md`, `docs/INSTALL.md`).
None of it is among the files named critical; the kernel is not changed.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change, and ran what is claimed: links planted in a collection,
collections that are links, texts in other encodings, documents with
no text, a write that fails half-way, about 18,000 documents broken at
random through the converters, a kernel standing in for the real one
with each outcome a search can have, and 17 changes of single lines
against the tests. The fixes were seen by their author alone, who ran
22 changes of single lines against the new tests.

What held: one search for a message, however often the model is given
it again; nothing of one message's search left for the next; a refused
or failed search leaves the message unanswered and the actor ends as
one that failed; a question is as long as the kernel takes one, counted
as the kernel counts; one text cannot be more than a run reads; names
that are no collection's are refused; a converter that is not installed
is said plainly.

What was found, and what was done:

1. **Blocker.** The text was first written into a file of a name that
   could be known, and a link put there under that name was written
   through, and then moved into place. *The file is now new, under a
   name made at random, opened so that nothing there is followed; a
   test plants the link.*
2. **Blocker.** A collection that is a link was written through, into
   wherever it led, and a run then refuses that collection. *Refused,
   before and after the directory is made; a test.*
3. An ending in capitals (`RULES.TXT`) gave a text no run reads, and
   said it was put there. *The ending is written small.*
4. A `.txt` that is not UTF-8 was made a text of marks that no word is
   found in, and that was not said. *Refused, with what to do.*
5. A document with no text, or cut short, was reported as put there and
   no more. *What the converter said of it is printed.*
6. A write that failed left its unfinished file. *Removed; a test.*
7. The lines about a passage were not counted with what a model is
   given, so that giving less could not make them fewer, and a message
   could go unanswered for them alone. *Counted; a passage there is no
   room for is not given, and the model is told how many were not.*
8. Nothing found and nothing asked gave the model the same. *It is told
   that nothing was found.*
9. A passage could hold lines that read as the end of itself, a passage
   of another text, or a message. *Every line of a passage is marked as
   a passage's, and no line about one is; a test with such a passage.*
10. Several documents: the first that failed kept the rest out, and two
    of one name went one over the other. *Each is tried, what failed is
    counted and said; two of one name are refused.*
11. Names were printed as they are, and a name a terminal cannot write
    ended the command after the text was put there. *Written out.*
12. The description of an actor did not say how much of what is found
    its model is given, nor the report how much it was not. *Both do.*
13. Tests left unheld what the review's changes showed. *Added; of the
    22 changes tried after, those not caught are a check made twice, a
    flag of opening that cannot be shown to matter with a name made at
    random, and the report's count, seen in a run by hand.*

Left as it is: without `--replace`, a text that appears between the
look and the putting in place is replaced (a tool run by hand, in a
directory its operator keeps); a message that lacks the field asked
with is left unanswered where `things` passes over a field that is not
there, and this is now said.
