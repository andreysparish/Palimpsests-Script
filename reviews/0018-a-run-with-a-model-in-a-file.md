# Review 0018 — timing an actor's passes, its report, and the two tools for a model in a file

Scope: the timing of passes and the `read_at_once` setting in
`src/palimpsests_script/language/writer.py`; the `report` an actor leaves
and the reworked ending of its program in `actor.py`; their tests;
`tools/make_gguf.py`; `tools/model_run.py`. None of these is on the list
of paths that get a full review; this was a lighter one. Reviewer: an AI
reviewer that had not seen the code being written.

How it was done: the tests were run, changes that take one line out were
made to see whether a test notices, and both tools were run under the
built kernel, confined, on the two tiny model files, with arguments chosen
to break them.

Result: 17 findings — 2 high, 6 medium.

| # | Finding | Outcome |
|---|---|---|
| 1 | High. `model_run.py` removed whatever directory it was told to make the run in: one that held the model and an unrelated file was emptied | Fixed. Only a directory it made before is made anew; one that holds the model is refused |
| 2 | High. With `--pause-at`, a run in which nothing worked at all (a file that is no model) was reported as success: the run ends with 5 either way | Fixed. The worker must have been paused by the budget and say it ended waiting at that step |
| 3 | Medium. "The longest pass is the longest a stop waited" was false. Only the pass was timed; between two asks the actor also turned the whole vocabulary into text after its first pass (0.12 s with 32,000 tokens, 0.53 s with 128,256) and sorted tokens at each place | Fixed. The actor times from each step let through to its next ask of the kernel, and reports that. The vocabulary is turned into text before the first step. Measured again |
| 4 | Medium. The run was left going if the tool failed or was ended; the `stop` file was written into a directory that might not be there yet | Fixed |
| 5 | Medium. A model's library that is missing, or of another version, ended the actor with a trace and no report | Fixed. Whatever is raised while the model is made is reported, and the actor ends with 2 |
| 6 | Medium. A model that cannot be let go of lost the report and the exit code; a report with a name no file can have ended a good run with 1 | Fixed. The report is written first; such a name is refused when the description is read |
| 7 | Medium. The budgets of the example's policy decided what a run ended with: many turns were paused by them, and a slow model would never reach `--pause-at` within their minute | Fixed. Moved out of the way, with a window of a day |
| 8 | Medium. With `--stop-after`, a run that had ended before the stop was reported as success with nothing measured | Fixed |
| 9 | Low. A path written as JSON is not always a TOML string | Fixed |
| 10 | Low. Passes were sorted into reading and scoring by their length, and named as if by their purpose | Named for what they are: over one token, over several |
| 11 | Low. `report` could name the description itself, or the model, and write over it | Refused |
| 12 | Low. Reasons missing from the report and the summary | How each actor's process ended is in the summary; why a message got no reply is in the report. A description that is refused still leaves no report |
| 13 | Low. `make_gguf.py` took numbers below one, and the tokenizer's own file as the one to make | Refused |
| 14 | Low. `make_gguf.py` held the whole model in memory | The weights are kept in a file as they are drawn; the largest matrix is still held once |
| 15 | Low. "Timing depends on the shape and the machine" left out how the numbers are kept | Said |
| 16 | Low, Windows, by reading. Output read with the wrong encoding | Fixed |
| 17 | Notes. Counts taken from output the run may leave lines out of; what a library prints while loading went to the kernel's pipe; `--describe` did not say how many tokens are read at once | The summary says whether the counts are whole; the pipe is taken before the model is loaded; added |

Tests: ten changes to the new lines that no test noticed, among them the
setting for how many tokens are read at once doing nothing at all. Tests
were added for each. The two tools have no tests: in `DEFERRED.md`.

Checked and found right: the exit codes of an actor on every path the
tests cover; the checks on the size of a request; that a setting larger
than the model's context is safe; the names and shapes of the tensors
`make_gguf.py` writes, which llama.cpp loads and runs.

Not checked: Windows and macOS; a model with learned weights; the large
model files.

The fixes of this review have had no independent pass.
