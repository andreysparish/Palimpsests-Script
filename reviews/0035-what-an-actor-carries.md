# 0035. What an actor carries

What was reviewed: marks on files that come in and rules that pass over
one who carries a mark, in both kernels (`kernel/src/policy.rs`,
`kernel/src/kernel/labels.rs`, `kernel/src/kernel.rs`,
`kernel/src/kernel/files.rs`; `src/palimpsests_script/policy.py`,
`kernel.py`, `_files.py`), the vectors, the deliberate faults, what the
fuzzer makes of marks, and the documents
(`docs/adr/0013-what-an-actor-carries.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change. It ran what it claims: 32,000 random scripts of its own
making about marks, holds, approvals, files, boards and tools through
both kernels; 516 policies with the edges of what a label can be; every
old script and check made from the tree before and after; scenes of its
own for each way round a mark it could think of; 49 changes of single
lines of the new code against the tests. On Linux. The fixes were seen
by their author alone.

What held: the two kernels agreed on every script and every policy,
down to the order of checks, the words of a refusal and the marks a
refusal lists; every policy that says nothing of marks has the digest
it had, and its runs the records they had; the kernel goes by what it
handed an actor and not by what the actor says; a rule that names every
mark does not pass over one who carries none; what was held before its
sender was marked is delivered with the marks it had; what an operator
puts in a message's place keeps its marks; a thing held before its
holder was marked does not leave afterwards.

| # | Found | What was done |
|---|-------|---------------|
| 1 | A rule that holds for an operator unless its sender carries a mark, with a rule after it that does not hold, let a sender out of being held by coming to carry the mark; nothing said so before a run | Found before a run (`weaker-after`), in both kernels |
| 2 | The decision record said a sender can say a mark of its message, as if an actor's process could | Said as it is: only a program that calls the kernel can |
| 3 | Labels were taken as written, blanks and letters that are not seen among them, and a rule naming a mark that nothing is marked with kept no one back in silence | A label has nothing unseen in it and no blank but a space within; a mark nothing is ever marked with is found before a run (`unmatched-label`) |
| 4 | Held by no test: a policy whose only marks are on what goes out, in the digest; a label's length in letters and not bytes; as many labels as a rule can have, and none said as nothing; `*` alone; great and small letters; which rules' marks a refusal lists | Vectors for each |
| 5 | With the first of two rules passing senders over, a second that passes the same over is never come to, and was no longer found | Found (`shadowed-rule`) where the first names no mark the second does not |
| 6 | The decision record did not say that marks hold nothing of tools, boards and signals | Said |
| 7 | A policy made in a program and not read from a file is not held to what a label can be; a type was named wrongly in the Python policy | The type named rightly; the first left, and said here |
| 8 | The record of a file's coming in does not name its marks | Left: they are in the record of its delivery; said in the decision record |

Not held by a test, and left so: that a thing is not made ready to be
written out for an actor whose marks keep it in (it is made ready and
given up; whether it leaves is decided after, by the rule).
