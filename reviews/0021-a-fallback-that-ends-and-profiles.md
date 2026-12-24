# Review 0021 — a fallback actor's process ending, a run begun again after a cut-off, profiles

Scope: the rule that a fallback actor's process ending stops everything
(`kernel/src/kernel.rs`, `src/palimpsests_script/kernel.py`,
`kernel/src/broker.rs`); an option for a run to be begun again by itself
after the machine cut it off (`kernel/src/run.rs`, the unit file); a
language actor reading 8 tokens at once and sending to several in turn;
profiles and `pscript init`; their tests and texts. Reviewer: an AI
reviewer that had not seen the code being written. The fixes were then
given to a second such reviewer, who had seen neither.

How it was done: both kernels were given 18,000 random scripts heavy in
fallback exits, journal failures, resets and exits told twice or before a
start; runs with stand-in actors were ended in every way that could be
tried, with the run's program and the watchdog killed together and apart,
the journal made to fail, the mark made unwritable, and the machine's
"start" changed under the program to stand in for a restart; the unit's
lines were carried out by hand in each case and read by `systemd-analyze
verify`; the three profiles were run to their end, confined. Mutations of
the new lines were tried against the tests. Nothing was run under systemd
itself, and no profile with a model that has learned weights.

Result of the first pass: 10 findings — 2 high, 3 medium. **Both high
findings were in the option to begin a run again after a cut-off, and the
second pass found another high one in its fix. The option was taken out.**

| # | Finding | Outcome |
|---|---|---|
| 1 | High. A run was begun again when its mark was older than the machine's last start. That shows the mark is old, not that the machine ended the run: the run's program and the watchdog killed together while the machine was up left the same mark, and after a restart the run began and the journal said the machine had cut it off | Not fixed: taken out. The fix (only a run begun by a unit of systemd leaves a mark that can be passed, and the unit makes the `stop` file when the program ends with its mark there) was found wanting by the second pass: what told the program that a unit had begun it is inherited by everything a service starts, so a run begun from a service's shell, or by another program that is a service, left a mark that was passed with no unit there to see the run end |
| 2 | High. After a journal failure the mark was to be changed so that it could never be passed; where it could not be changed the error was dropped, the program said that no run would begin, and after a restart one did. The change was made only when the program ended | Not fixed: taken out. The fix (changed at once, the `stop` file made if it could not be, the truth said if neither) left a mark that could not be read counted as one that holds |
| 3 | Medium. A fallback whose process ended in the same moment as the last actor's could be told to the kernel first: the kernel still had that actor as there, and a run that had ended well was ended with a full stop. So could one that ended after an actor whose process had ended while something it started held its pipes open | Fixed for the second; narrowed for the first. Before a fallback's or operator's exit is told, the exits of actors whose processes have ended already are told. An actor whose process has not yet been seen to have ended is still there: a fallback's program has to outlast the actors, and `README.md` says so. Not on systems other than Linux, where a process is not seen to have ended: in `DEFERRED.md` |
| 4 | Medium. The unit's command for after the run's program had ended wrote over a `stop` file that was there, losing who had stopped the run, and made one after a start that was refused | Taken out with the option |
| 5 | Medium. The record that a run was begun again was written before it was known that it would be: a refusal after it left the journal saying so, once for every try | Taken out with the option |
| 6 | Low. `pscript init` asked for the model again when it asked for the profile, and dropped the one named on the command line | Fixed. Only what was not given is asked for |
| 7 | Low. A run that could not be made whole left a directory half made, and the next try was refused for it; a model's file name that is not text ended the program with a trace | Fixed. A run is made beside where it is to be and put there whole; what fails leaves nothing; the name is refused in words |
| 8 | Low. Texts not true of the code: a pass over "up to 8" tokens read (8 is what is read unless told, not the most); with several to send to, the model was asked to "reply to" an actor who had not written | Fixed |
| 9 | Low. Mutations no test noticed, most of them in the option; the fallback rule had no test of a whole run; the fuzzer hardly reached the rule | A whole run whose fallback ends with actors there, and one whose fallback ends after them with pipes still held, are tests; a fallback ending after a full stop is one; the fuzzer ends fallbacks more often and can fail the journal on an exit. One is left: two fallbacks ending together, in `DEFERRED.md` |
| 10 | Low, not tried. The actors of a profile wait two minutes for a message; with a model in a file on a slow machine the last in line may give up before its turn | The wait is ten minutes. Whether that is enough is not known: in `DEFERRED.md` |

What was taken out, and why. That the machine itself ended a run is not
something the next start can see; it can only be concluded from nothing
having been left that says otherwise. Each pass found a way for nothing
to be left: everything of the run killed at once, a disk that takes no
writes when the journal fails, a mark that cannot be read, a program that
takes itself for one begun by a unit. A run that begins again by itself
when it should not have is what the project is there to prevent, so the
option is not in the code. The owner's decision stands in `DEFERRED.md`
as not built, with what a design for it has to answer.

Checked and found right in what remains: the two kernels agree on the
rule in every state tried, about 7,700 stops among the scripts; the
record of the exit comes before the record of the stop, and late exits
before a stop still owed; a run whose fallback ends with actors there
ends with 3, the `stop` file names the kernel, and the mark is removed; a
fallback that ends last, or a run asked to end, stops nothing; paused,
holding and switched actors count as there; telling earlier exits first
changes nothing where no fallback or operator ends; the round of
recipients goes on when a reply cannot be written or is refused; the
profiles pass the check, bound every loop, and say of each actor what its
policy allows; the package carries them.

Not done: the fixes for findings 3, 6, 7, 8 and 9 were seen by the second
reviewer as they stood before the option was taken out; taking it out,
and keeping each profile whole in one file, have been seen by their
author alone.
