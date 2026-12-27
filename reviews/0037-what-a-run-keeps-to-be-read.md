# 0037. What a run keeps to be read: the rule, the question and the answer

What was reviewed: the rule of the policy for searching, and the
kernel's calls for a question and its answer, in both kernels
(`kernel/src/policy/search.rs`, `kernel/src/kernel/search.rs`, their
places in `kernel/src/policy.rs`, `kernel/src/kernel.rs`,
`kernel/src/script.rs`, `kernel/src/run.rs`;
`src/palimpsests_script/policy.py`, `_search.py`, `kernel.py`,
`script.py`), the three events in the profile, the vectors, what the
fuzzer makes of searching, the deliberate faults, and the decision
record (`docs/adr/0014-what-a-run-keeps-to-be-read.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change. It ran what it claims: 55,000 random scripts of its own
making, dense in questions and answers, through both kernels; 5,250
scripts made to break the journal in the middle of each call; 3,000
policies with rules of searching written wrongly in each way it could
think of, through both parsers; 34 files of odd JSON through both
readers; 22,637 events held against the profile; 22 changes of single
lines of the new code against the vectors. On Linux. The fixes were
seen by their author alone.

What held: the two kernels agreed on every script, every policy and
every file; the order of what each call looks at is the same in both;
a new run has no question of the run before in either; an actor is
marked only together with a question that is recorded and open, so no
answer is given to one that is not marked; no actor reaches the calls
that answer; the kernel's own mark for a search is no other mark; no
event is written that the profile does not have; nothing in the new
code can panic.

| # | Found | What was done |
|---|-------|---------------|
| 1 | No vector held what a journal that fails in the middle of a question or an answer leaves: five changes that leave a question open that was not recorded, or closed one whose answer was not, passed the vectors | A script that fails the journal at each record and each keeping, mends it and goes on; the changes are among the deliberate faults |
| 2 | Held by no vector: that asking is counted before what is asked is looked at; which of two wrong texts is said; the order of the marks; that an asker's being gone is said before a wrong reason is | Held, and among the deliberate faults |
| 3 | A collection's name could be one some system takes for a device (`nul`, `com1`), end in a dot or begin with a dash, though it is to be a directory's name | It begins and ends with a letter or a digit, has no two dots together, and is a file's name on every system, in both kernels |
| 4 | The decision record said a question whose asker was stopped is recorded as failed; it is when someone comes to answer it, and not otherwise | Said as it is |
| 5 | An answer recorded gave nothing back to tie what is handed over to the record; an asker that is gone, a question that is not open and an answer written wrongly were all told as one | The digest is given back; an asker that is gone is told apart |
| 6 | The check before a run did not hold a rule made without the parser to the labels the parser allows, though it said it did | Held, with tests in both kernels |
| 7 | The decision record did not say how long a question may be, nor that an answer may have no passages | Said |

Left, and said in the decision record or in `DEFERRED.md`: a rule that
several rules before it cover between them is not found before a run;
nothing bounds how many questions of one actor are open; a question
nobody comes to answer is left as asked when a run ends.
