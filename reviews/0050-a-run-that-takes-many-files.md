# 0050. A run that takes many files, read as a conversation

What was reviewed: the change of `docs/adr/0019`: the key `answers` in
the actors that write, look and listen; `pscript init --files`; the
window's page of a run as what was given and what came of it; a word
written there put into the run as a file. The actors' loops run
models under the kernel, and the shell's new command puts what a page
gives into a run: both were reviewed as what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. Runs were made and gone through under the real kernel with
the toy models: files given a few seconds apart, all at once, more
than the run was made for, one the policy does not take between two
it does, sound and pictures, an actor held still while files came. The
core was built and tested, the shell's file compiled over stand-ins
with the libraries' real signatures, the page built, tested and driven
in a browser. The fixes were seen by their author alone, with a test
for each where one can be had, and the runs made again.

What held: a run made for five files answered five and ended by
itself; a run made for one ends after one, as before; the journal of a
run of several files verifies; no way was found for the reader to
answer what the checker said, or the eye a caption; a file the policy
does not take is refused and the others answered.

## What was found, and what was done

1. **An actor left after hearing one word said back, with the rest
   still to come**, when files came faster than they were answered:
   the checker's next word was then refused, and the run ended as
   failed, without the later checks. Words heard between two turns are
   counted, and an actor made for N files stays for N.
2. **One file that could not be answered ended the whole run.** An
   actor that answers what comes from outside answers each by itself:
   one it could not answer is counted, and the next is answered.
3. **The temporary file of a word written was named by the second**:
   two written at once could be mixed. Each has a name of its own, and
   is made only if not there. A word's file is named to the
   millisecond, so that two of one second are two files.
4. **The page could put words into a run without end**, with no
   dialog between: thirty in a minute now, and the documents say what
   this command is.
5. **The sign that the models are at work** went out at the first
   answer and stayed on for ever over a paused run. It is on while
   something given has no answer or the run did something a moment
   ago, and off when an actor is held.
6. **The end of the run was not in what a reader of the screen
   follows**; how a run stopped and ended is always told there now.
7. **What was written vanished into a file's name** on leaving the
   page, and showed nowhere until the run took it. It is kept while
   the window is open, and shown at once as waiting.
8. **The page let 20,000 letters be written where a run reads about
   4,000**; it lets 4,000.
9. Smaller: the key that ends the putting together of a letter no
   longer sends; the place to write has the keyboard again after
   sending; an answer is said to be one to a reader of the screen; one
   Ukrainian sentence.
10. **The documents said such a run "goes on until it is asked to
    end"**: it ends by itself after the Nth file. They said large
    files meet the budgets: it is how many answers in a minute. Both
    are put right, and what is not handled is written down.

After the fixes: 789 tests of the Python package, 29 of the core and
32 of the page pass; three files given at once to a run made for three
were each answered and checked, and the run ended by itself with 0;
the page was driven again at three sizes, light and dark, through a
word written, a file given, every step shown, and the run ended, with
no failure of the automatic checks.

## What was not done

- **A run paused by its budget is not set going again**: nothing
  outside the kernel does that yet. With the toy models some ten files
  given together pause a run; it is then ended and begun again.
- A file beyond the number a run was made for is not said by the run.
- No model with learned weights was run through several files.
- The window has not been opened; the shell is compiled by CI.
- Each file is answered by itself: nothing remembers.
