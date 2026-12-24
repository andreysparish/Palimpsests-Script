# Review 0019 — loops through the board in the check before a run

Scope: the new finding `unbounded-board-cycle` in `check`, in both kernels
(`kernel/src/policy.rs`, `src/palimpsests_script/policy.py`), its vectors,
tests and faults. Reviewer: an AI reviewer that had not seen the code
being written.

How it was done: both `check` functions were called on 100,000 policies
drawn at random (one to seven actors of every class, areas with several
writers and readers, budgets on every counter and for everyone) and their
findings compared, words and order included; the reference kernel was run
to see what each budget does to an actor in a loop; lines were changed one
at a time to see whether a test notices; the check was timed on the
largest policies the parser takes.

Result: 12 findings, none high, 4 medium. The two kernels agreed on every
finding about loops in all 100,000 policies.

| # | Finding | Outcome |
|---|---|---|
| 1 | Medium, older than this change. The check for loops of messages took a budget on any one actor of a group to cover every loop in the group. With a and b messaging each other, b and c too, and the budget on c, a and b went round with no finding | Fixed. Both checks now leave out exactly the passes a budget is on and report what loop is left |
| 2 | Medium. A budget limits how fast, and the comments said it ends the loop: one round a minute under a budget of five a minute went on for 200 rounds | The comments and the finding say what a budget does. No least rate is asked for a budget to count: stands |
| 3 | Medium. A budget on a reader's reading limits a pass through the board as well as one on the writer's writing (the reader is paused at the read over the budget, and nothing but an operator lets it go on), and the check refused it | Fixed. A pass through the board is left out when the writer is under a budget on writing or the reader under one on reading |
| 4 | Low. What the rule refuses that may surprise: a planner writing a plan that workers read and answer by message, unless each worker's messages or the planner's writing is under a budget; one area that two actors both write and read; a loop whose messages are held for an operator | Right by the rule. The last is in `DEFERRED.md` |
| 5 | Low. The search for loops takes time that grows with the cube of the names: 141 s in the reference kernel for one rule with 1500 writers and 1500 readers | Open. In `DEFERRED.md` |
| 6 | Medium. Changes no test or vector noticed: only the first writer of an area taken, or only the first reader; a budget for everyone counting for a fallback; a budget on steps counting as one on writing; the order of two groups | Fixed. Vectors and tests for each; in the faults list |
| 7 | Low. The vectors pin which findings a policy has, not their words or order | Open. In `DEFERRED.md` |
| 8 | Low. A vector named for a loop "one way by message and back by the board" had the board both ways | Fixed; both cases are vectors now |
| 9 | Note, older. The two kernels write a name in some findings with different quotes | Open. In `DEFERRED.md` |
| 10 | Low. The finding said none of what the actors pass on is under a budget, where one of them may be under one that is not on its pass in the loop | Reworded: it says what to put a budget on |
| 11 | Low. The documents still listed this check as not done | Fixed |
| 12 | Note. "@all" written where an actor is named in a rule is taken as a name, and is reported as an unknown actor | Stands |

Checked and found right: every pass between actors is a message or the
board (what a tool returns, a signal's detail and a stop request's reason
go only to the journal); a budget on any level stops the actor and only
an operator lets it go on; a fallback or an operator is never counted as
limited; the order of findings is the same in both kernels.

Not checked: policies made without the parser; the cost in a release
build.

The fixes of this review have had no independent pass.
