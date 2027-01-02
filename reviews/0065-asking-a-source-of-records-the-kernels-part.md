# 0065. Asking a source of records: the kernels' part

What was reviewed: the rule by which a policy lets an actor ask a
source of records outside the run (`[[allow.query]]`), the kernels'
calls for it and their three events, in the Rust kernel
(`kernel/src/policy/query.rs`, `kernel/src/kernel/query.rs`) and the
reference (`_query.py`, `policy.py`); the vectors, the deliberate
faults and the fuzzer for them; the rule said by `pscript rules` and
in the window; the decision (`docs/adr/0024`) and the other documents.
No program asks a source yet, and none was reviewed.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. All the tests of both kernels and of the window's core were
run. Some 260 scripts written for the purpose were put through both
kernels, and all came out the same: what is given for a query, of
every kind and at every bound; names and sources; what an actor
writes itself, to its longest, in letters of one byte and of four;
answers at each bound and one beyond; numbers that belong to a search,
a tool's call or something held; askers paused, stopped and gone; a
full stop, the end of a run, a journal that fails at each event and is
mended; budgets; rules that pass a marked actor over; and ninety
policies written every wrong way found. The fuzzer was run with three
seeds and its events counted. The page was read, not opened. The
fixes were seen by their author alone; after them the tests of every
part were run again, the fuzzer with three seeds, and every deliberate
fault that was added or changed.

What held: no input was found on which the two kernels differ. The
calls, the maps of what is open, the order in which an actor is marked
and a question recorded, and what a failing journal leaves, are as
they are for a search, line for line. Nothing was lost when the
policies that must be refused were spread over files.

What was wrong, and is changed:

- What is asked of a source and what came back were kept under their
  digests and not looked at when a journal is checked after its run: a
  question or an answer changed afterwards passed. They are looked at
  now, and a test holds the list of what is looked at to the profile's
  events, so that the next event that names something kept is not
  left out.
- Nothing said that an actor which carries what is from outside may
  still ask a source, and that what it read can be in what it asks;
  "the rule is not weakened" read as the opposite. The decision says
  it now as the price of this, and the window says it of each rule.
  A rule could not close it: it can now pass over one who carries a
  mark it names (`not_with`), as a rule for messages can.
- The window cut a written question at 600 letters and did not say
  so: what mattered could be past the cut. It is shown whole.
- An answer had no bound on its size as a whole: one could be
  recorded that could not be handed to the one who asked. 512 KiB.
- The fuzzer came to a question let through some thirty times in nine
  thousand scripts and to an answer never. It has scripts that are
  mostly questions now, and says how many of each event it came to.
- The test that policies written wrongly are refused passed with none
  to refuse. It needs a hundred; the checks need twenty.
- Smaller: the window said nothing of a rule by which what comes back
  is not from outside, which for a source is the setting to be seen;
  words in Ukrainian that were English turned over; "holds" said in
  the present of a program that is not written; the changelog on a
  mark that a rule can leave off; the bounds not named in the
  decision; the reference's check passing a rule made by hand with a
  kind that is none.

What was found and is not changed (`DEFERRED.md`, and "What is not
built" in the decision): a question open when its actor or the run
ends gets no record of its end, as with a search; the kernel does not
read a query's text, so a place named wrongly in it is found only at
the source; the window's page of a run does not show these events;
the fuzzer still comes to few answers of a search. For the program
that is to ask a source: it must ask what is kept under the recorded
digest and nothing else, give what the actor gave as values and never
as text put into the question, and not take a transaction that only
reads for a bound on what one question of several statements can do.
