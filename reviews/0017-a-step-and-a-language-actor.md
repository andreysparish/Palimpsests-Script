# Review 0017 — the `step` call, and an actor that is a language model

Scope: the `step` call and the change to how attempts are counted against
budgets, in both kernels, the wire, the script format, the vectors and the
fuzzer; and `src/palimpsests_script/language/`, its tests, example and
decision record (`docs/adr/0004`). Two reviews by AI reviewers that had not
seen the code being written: one of the kernel's part, one of the actor.

How it was done: both kernels were run against each other on scripts
written by hand for every state an actor can be in, and on a fuzzer the
reviewer extended until budgets on steps were tripped thousands of times;
cost was measured through the wire in a release build; changes that take
one line out were made to see whether a test notices. The actor was read
against the library's backend it is written for, which could not be run:
there is no model here.

## The kernel's part

Result: 11 findings — 2 high, 3 medium. No difference between the two
kernels was found.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. What is kept of an actor's attempts was kept as long as the longest rule on that counter looks back, whoever the rule is for. Beside another actor's budget of a year, an actor never over its own had every step kept, and each step looked through all of them: at a million steps, half a millisecond each, with the one thread of the kernel held | Fixed, in both kernels: kept as long as the actor's own rules look back |
| 2 | High. A rule for everyone counted a fallback or an operator too, though no rule stops them: kept without bound, and found due at every call | Fixed, in both kernels: nothing is counted against an actor no rule can stop |
| 3 | Medium. For an actor a rule is for, each step looks through all that is kept: nothing beside a token up to a budget of a hundred thousand, a few per cent at a million | Open. Said in the decision record; in `DEFERRED.md` |
| 4 | Medium. The fuzzer never tripped a budget on steps: 2405 steps in 5000 scripts, none over | Fixed. One script in three is mostly steps, under budgets made for it: several on one counter, for one actor or for all |
| 5 | Medium. Two changes to the new lines that no test noticed, one of them a real fault (an actor's budget not kept whenever the counter also has a rule for another) | Fixed. A vector with three rules on steps, each tripping by its own count; a test of what is kept; both in the faults list |
| 6 | Low. A step in a vector with one key too many, which the script format passes over: it read as a test and was none | Removed. The wire's test is the one that holds it, and now also that the refusal is recorded |
| 7 | Low. A line of documentation left above the wrong function | Fixed |
| 8 | Low. Two sentences that said a pause reaches an actor between two steps without "if it asks", and that the kernel keeps a bound on what a model writes | Corrected |
| 9 | Note. A step writes nothing, so it does not find out that the journal has failed | Said in the decision record |
| 10 | Note. The clock is read before the kernel finds that nothing is to be counted | Left: the clock is read as often as before, which the vectors pin |
| 11 | Note. The wire's test was loose in two places | Tightened |

Checked and found right: the change to counting changes nothing that can be
seen (30,000 scripts, the new against the old); a rule for everyone counts
each actor apart; an actor that holds or has been switched is told it is
not running, with one refusal recorded; a step touches no labels, no taint
and no queues, and cannot keep a stopped actor going.

## The actor

Result: 16 findings — 1 high, 6 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. The library's backend reads a model's own marks out of text and writes them back as text. A message could speak to the model in its control words; and a mark the model chose would have been written into a message as letters | Fixed. Text is read and written through the two calls of llama.cpp with marks off; a library that is not as expected is refused |
| 2 | Medium. Out of tokens, a number or a true-or-false was made up for the model (0, false) and sent as if it had said it | Fixed. The tokens given bound text only. A number or a word is always the model's; with nothing to begin one, nothing is sent |
| 3 | Medium. A message too long for the model, or one it could not answer, was dropped and the actor ended as if all were well | Fixed. Counted; the actor ends with a failure of its own |
| 4 | Medium. An actor that waited out its time, and one stopped for good, ended alike | Fixed. Told apart by what the program ends with |
| 5 | Medium. What a model is given to read went to it in one pass, however long: a pause had to wait for all of it | Fixed. In stretches of 32 tokens, a step asked before each |
| 6 | Medium. A request larger than the kernel takes was sent, and the kernel then closed the pipe | Fixed. Refused when the description is read, and before it is sent |
| 7 | Medium. Anything else in the process that printed would have been read by the kernel as frames | Fixed. The output the process was started with is kept for the pipe alone |
| 8 | Low. What is allowed at a place was remembered by where the grammar was in memory, which another grammar can come to be | Fixed. By the grammar itself |
| 9 | Low. A description with a key twice, a context of no size, a kind that is not text | Refused |
| 10 | Low. The digest of a description was of its text as read, not of its bytes; one that is not UTF-8 ended the program with a trace | Fixed |
| 11 | Low. Looking for the tokens that may begin a number went through the whole vocabulary letter by letter | Fixed. By first letter |
| 12 | The documents said "between two tokens", "until an operator lets it go on", and that the tokens given bound the whole message | Corrected: between two passes; a paused actor waits and then ends, since nothing in a run lifts a pause yet; text only |
| 13 | The example could not be run from a development install as described | Said in the README |
| 14 | Note. Whether a tokenizer reads a text given after other text as it would have read the whole was not looked at | Open. In `DEFERRED.md` |
| 15 | Note. "The same every time" holds for the same model built the same way on the same machine | Said so |
| 16 | Note. The file that reaches the library had no tests | Tested with a stand-in for the library's two calls |

Not checked by either review: a run with a real model; how long a pause
takes to reach one; the reference kernel's cost under large budgets.

The fixes of this review and of review 0016 have had no independent pass.
