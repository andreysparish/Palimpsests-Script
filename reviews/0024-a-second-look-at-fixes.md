# Review 0024 — a second look at the fixes of reviews 0016 to 0023

Scope: every row marked fixed in reviews 0016 to 0022 and the fixes that
followed the second pass of review 0023, which until now only their author
had seen; the change that tries a lock for half a second. Four AI
reviewers that had not seen the fixes being made, each over a part: the
kernel's rules (0016, the kernel's part of 0017, 0019); the journal, its
head file and its key (0023; its findings are rows 19 to 22 of that
review); a run and its processes (0020, 0021, 0022); the language actor,
its tools, the profiles and `pscript init` (the rest of 0017 and 0021,
0018). The last is not on the list of paths that get a full review and
was looked at more lightly.

How it was done: each fix was found and read, tried from the outside with
a run, a script through both kernels or a file changed by hand, and taken
out again to see whether a test notices. Both kernels were put through
14,000 random scripts and 40,000 random policies; runs were carried out
confined with places named in every way a description can name them, with
the `stop` and `end` files in every order and the journal made to fail at
chosen records; a model's vocabulary from a real file was read through the
actor's backend.

Result: 20 findings — 2 high (and a third in review 0023, row 19). No
difference between the two kernels was found.

| # | Finding | Outcome |
|---|---|---|
| 1 | High (0022 row 1, 0020 row 2). A place named through a directory that is not there and up again (`missing/../b`) could not be followed to where it leads, and was held against the paths given to actors as another place than it is. A confined actor given `b` to write read and removed what the journal named; one given `watch` removed the run's mark and made the `end` file | Fixed. The journal, its head file, its key, the directory of what is kept and the watchdog's directory are named without `..`: a run that names one with it is refused |
| 2 | High (0017, the actor's row 1). A model's vocabulary may hold tokens its maker added, and some models keep their marks for a turn or a role among those. The library reads the written form of such a token as the token whatever it is told: what one actor wrote reached the next model as its own marks, and such a mark could be written into a message as letters. Shown with the vocabulary of a real model | Fixed. A token a model's maker added, of more than one character, is a mark: it has no text, and a text that holds its written form is read in pieces cut inside every such form. Tried on that vocabulary: none of its 999 such tokens is read out of text any more |
| 3 | Medium (0020 rows 2, 3). A journal that failed together with a full stop left only the `stop` file: the run's mark was removed, and once `stop` was removed the next run began, with neither the stop nor the run's end in the journal | Fixed. A run whose end could not be recorded leaves its mark, whatever else ended it. Not reached by a test |
| 4 | Medium (0018 rows 2, 8). `tools/model_run.py --stop-after` said all was as asked when the model could not be loaded and nothing was sent | Fixed: a stop before any message, or after an actor had failed, is said not to be as asked |
| 5 | Medium (0018 row 4). The same tool, ended by a signal, left the run going | Fixed: ended, it stops the run as when it is interrupted |
| 6 | Low (0020 row 5). A `stop` file that appeared while a run asked to end was being closed was passed over: the run ended as asked, with 6 | Fixed. It is a full stop. Not reached by a test |
| 7 | Low (0016 row 11). `--kept` opened a journal's path without looking: a pipe there was waited on for ever | Fixed |
| 8 | Low (0016 row 3). A process ended from elsewhere by the signal the kernel ends processes with was written down as ended by the kernel when its actor was stopped before the closing of its pipe had been dealt with | Fixed |
| 9 | Low (0019 row 6). In the reference no test held the order in which two loops of messages are named | Fixed |
| 10 | Low (0022 row 3). `--kept` passed a journal with nothing in it; it goes by the journal alone, so one with records cut off its end passes, and it does not say so | Fixed for the first. The rest is in `DEFERRED.md` |
| 11 | Low (0022 row 9), both kernels. What a run still owed its journal when the journal failed before a full stop is written after the run's last record | Not changed. Not reachable through `pscript-run`. In `DEFERRED.md` |
| 12 | Low (0022 row 4). After a full stop the watchdog made because the kernel went silent, the run's last record names as ended with it an actor the watchdog had ended already | Not changed. In `DEFERRED.md` |
| 13 | Low (0021 row 7). A run that could not be made left the directories above it; some places gave a trace instead of words; an empty directory that was there was put aside for a new one, losing whose it was and leaving whoever stood in it nowhere | Fixed but for the directories above it |
| 14 | Low (0017 rows 9, 10). A description of an actor with a name that is not text ends its program with a trace | Not changed. In `DEFERRED.md` |
| 15 | Low (0021 row 8). An actor that opens an exchange is told to "reply to" one who has not written | Not changed. In `DEFERRED.md` |
| 16 | Low. `tools/make_gguf.py`: a trace for a seed below zero or a missing file; the tokenizer's file written over when it was named by a hard link | Fixed |
| 17 | Note (0016 rows 1, 2, 9). The numbers of the system calls that are refused are held against their own table, not against the system | Not changed. In `DEFERRED.md` |
| 18 | Note (0016 rows 7, 11). A path is looked at and then opened by its name: something put there between the two is opened | Not changed. In `DEFERRED.md` |
| 19 | Note. Every actor of a run made from a profile may write all of `out`, another's report included | Not changed. In `DEFERRED.md` |
| 20 | Note. The two tools have no tests, and several rows of 0017, 0018 and 0020 hold but are held by no test | In `DEFERRED.md` |

Found to hold, of what was looked at: every other row of the eight
reviews. Among them: the refusals inside a confined process (shared
memory, queues, priorities, sessions), tried one by one on Linux; an
actor's exit told to a kernel that is ready; budgets counted before the
action and nothing counted against a protected actor; loops through the
board, against an independent reading of 11,000 policies; nothing left of
the option to begin a run again after a cut-off; a fallback's ending, at
every moment of a run; no process left after a run ended, however it
ended; all three profiles made, checked and carried out confined, with a
model in a file.

Not done: the fixes above have been seen by their author alone. Nothing
was run on Windows, on macOS or under systemd.
