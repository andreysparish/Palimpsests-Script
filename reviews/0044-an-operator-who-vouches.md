# 0044. An operator who vouches

What was reviewed: marks taken off a held message or a held file by the
operator who lets it go. In the kernel, both of them
(`kernel/src/kernel/labels.rs`, `kernel/src/kernel/files.rs`,
`kernel/src/policy.rs`, `kernel/src/script.rs`;
`src/palimpsests_script/kernel.py`, `_files.py`, `policy.py`,
`script.py`), which is among the files named critical; in the run
(`kernel/src/held.rs`, `kernel/src/broker.rs`); the operator's command
(`src/palimpsests_script/held.py`, `cli.py`); `pscript marks`
(`src/palimpsests_script/marks.py`); the vectors, the fuzzer, the
faults and the documents.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
it. It ran the Rust tests that touch this and the Python tests, the
fuzzer over three seeds, about a hundred scripts of its own through
both kernels (odd arguments, every failing record, policies that
should not parse), about 25,000 policies and runs made at random
against `pscript marks`, and two faults of its own in the kernel. The
fixes were seen by their author alone, who ran the vectors, the fuzzer
(6,000 scripts, the kernels agree), the faults of the kernel and the
policy, and the scripts against `pscript marks` again (10,402 runs,
47,353 marks seen, none left out).

What held: only marks that the item carries and its rule names come
off, and never in part; a refused answer leaves it held; the sender
carries what it carried; the one that takes a message is marked with
what the record of its delivery says; the record is written before
anything is changed, and an answer that could not be recorded can be
given again; nothing is delivered or written twice; the two kernels
gave the same outcomes and the same events for every input tried; a
policy without `vouch` has the digest it had; the answer file is read
strictly (two keys, none twice, a size it may not pass); `pscript
marks` left out no mark an actor came to carry.

What was found, and what was done:

1. A rule could let the mark of what is from outside be taken off
   (`vouch = "*"`, `"untrusted:*"`): a message made from outside data
   then reached an actor without closing its tools or its asking for a
   stop, and nothing before a run said so. No policy could do that
   before this change. *A `vouch` that names what is from outside, by
   its name or by a beginning that takes it in, is no policy: refused
   when it is read, in both kernels. Vectors, a test, faults.*
2. Vouching for a message also took the marks off the things it names
   for the one that takes it, and the operator is shown only the
   message's body: a file's bytes could go on unmarked that nobody was
   shown. *A message that names things is not vouched for: refused on
   the record, held still, and it can be approved as it is. Showing
   the things beside the message is not done.*
3. `pscript check` knew nothing of `vouch`: a mark named there that
   nothing is ever marked with was not found. *Found as one in
   `not_with` is (`unmatched-label`). A rule with `vouch` that is
   never come to is still not found: it fails toward less being
   vouched for, and is written down as not done.*
4. No vector vouched for a held thing with the journal down or after a
   full stop, nor for a message with wrong marks whose receiver had
   stopped; a fault in each place went unseen. *Vectors for each, and
   the faults.* The fuzzer's vouching is seldom taken, since it names
   holds and marks at random. *Aimed somewhat better (a marked message
   sent and answered at once); written down as not done further.*
5. The decision record said every answer not rightly said is refused
   on the record; an empty list, a mark named twice, what is not text
   and a hold that is not there are errors of which nothing is
   recorded. *The record says what is done.*
6. `pscript marks` could give, for a mark, a way that waits for an
   operator where another way does not. *The way first found is the
   one told, and those that wait for no operator are followed first.*
7. The command took at most 64 marks in one answer, which the run does
   not ask. *4,096.* The reference kernel's call takes one text for a
   list of one, which the other kernel's types do not allow; no script
   reaches it. *Left.*

Before the review, by the faults: of 90 faults in what this touches,
82 were caught; five changed nothing that can be seen and were taken
out, and for the other five there are now vectors and a test. After the
fixes the faults in the kernel and the policy were run again, with
those written for the fixes: 82, of which one was not caught (where a
finding says it was found, which only the reference kernel's test
holds to the letter) and was taken out.
