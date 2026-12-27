# 0038. What a run keeps to be read: the collections, and the search of them

What was reviewed: the texts a run keeps to be read and the search of
them by words (`kernel/src/shelf.rs`), an actor's request for a search
(`kernel/src/wire.rs`), how the run has them at hand and says that it
is alive while it searches (`kernel/src/broker.rs`), the run's key for
where they are and the checks of that place (`kernel/src/run.rs`), the
tests, the deliberate faults, and the documents
(`docs/adr/0014-what-a-run-keeps-to-be-read.md`, `docs/INSTALL.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change; and after the fixes a second AI reviewer, on a copy of the
fixed tree, who had seen neither the change being written nor the first
review being answered. Both ran what they claim, on Linux, with a
build as it is released: runs with the most text a run keeps (64 MiB,
as people write and as made to be slow), with a watchdog that waits
100 ms; 43,000 and then 7,800 texts made at random and made to be
awkward through the cutting into passages, the words and the search,
with what was found held against a second reckoning of it; collections
that are links, files that are links, pipes and directories, names that
are no text; 12 and then 23 changes of single lines against the tests.
The fixes made after the second look were seen by their author alone.

What held: a passage is always on the bounds of letters, never longer
than a passage may be, and its text is the file's from the byte it
names; nothing in the cutting or the search can panic or go on without
end; an actor is given what the kernel recorded and under the digest it
recorded it by, and nothing where it could not be recorded or the asker
was gone; no text comes back with a refusal; an answer has no more
passages than its rule allows, held twice; what is asked of one
collection is not answered from another; the place of the texts is held
against every place an actor or a converter is given, both ways, and
against where every confined process reads; a confined actor cannot
read the texts but through the kernel.

| # | Found | What was done |
|---|-------|---------------|
| 1 | One question of many common words, asked of the most text a run keeps, took up to a second in the run's own loop, in which the run does not say that it is alive: with a watchdog that waits 100 to 300 ms it brought a full stop. A collection made for it took longer still. One actor's request could end a run | Of a question's words the 32 rarest are looked for; while a search goes on, and before what is found is recorded, the run says that it is alive. Run again with a watchdog that waits 100 ms: no full stop in 900 searches of the worst kinds. Held by a test of a run |
| 2 | Nothing bounded how many different words an index has: 64 MiB of words all different took 3.6 GB | What a run keeps is bounded over all its collections: 64 MiB of text, 20,000 texts, 2,000,000 different words; a run with more does not begin. The most memory within the bounds was measured at 0.6 GB |
| 3 | A file whose name is no text was opened under the name it looks like: the run did not begin, or another file was read in its place | Such a file is passed over and said |
| 4 | A file was looked at and then opened: a link put in its place between the two was followed | The file opened is held against the file looked at; what is no file itself is passed over. A pipe put there in that moment is left, and said in `DEFERRED.md` |
| 5 | No test held that a search of one collection does not answer from another, nor where a passage begins, nor the reckoning itself (how often, how long, how rare) | Held |
| 6 | A line's end written as a lone `\r` was taken out, and the words on either side became one | The ends of lines are made one kind |
| 7 | A mark of byte order was part of the first passage's text | It is not; the passage begins after it |
| 8 | The documents said a search takes milliseconds, that texts take three times their size in memory, and that an actor may not read the texts otherwise, which is so only where it is confined | Said as measured, and as it is |
| 9 | Second look: after the last word is looked for, the sorting, the recording and the keeping went without a word to the watchdog | Said once more before each |
| 10 | Second look: the names of all that is in a collection's directory were taken in before the bound on texts was looked at | No more names are taken in than a run keeps texts, and of what is passed over no more than can be told of |
| 11 | Second look: no test held that the rarest words are chosen by how rare they are, that a word found nowhere takes no place among them, that the run's saying it is alive reaches the watchdog, that only a file itself is read, or that the bound on texts is over all collections | Held |

Left, and said in `DEFERRED.md` or the decision record: a search is
made in the run's own loop, so other actors wait the tenths of a second
the worst one takes; a run that is refused for too many different words
has by then taken up to about 1 GB; on Windows a file put in another's
place between the look and the opening is read; letters written as a
letter and a mark are not found by the letter written as one; a file
that is one line (lines ended the oldest way) is cut by length and not
by paragraphs; which of two passages as good to the last digit comes
first may differ between systems.
