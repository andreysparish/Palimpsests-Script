# 0051. What is paused is set going again by a person

What was reviewed: the change of `docs/adr/0020`: the `resume` file a
run looks for in its watchdog's directory (`kernel/src/again.rs`, the
run's loop), its tests and deliberate faults, and the window's button
for it (core, shell, page). It is the kernel's, and was reviewed as
what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The kernel's tests of the file were run there, the test of a
run ten times with the machine idle and ten times with it kept busy;
two of the deliberate faults were made and were caught; the core of
the window was built and tested. The fixes were seen by their author
alone, with a test for each where one can be had; the shell's file was
compiled over stand-ins with the libraries' real signatures, and the
page built, tested and driven in a browser again.

What held: stopped and killed actors and a full stop are not undone;
after a full stop or a failed journal nothing is resumed, and the file
is still removed; the fallback and the operators' actors are not
reached; what is held is not touched; a directory, a link or a pipe by
the file's name is not opened; no more than 1,024 bytes are read; a
file that cannot be removed is said once and not heeded over and over;
a path given to an actor in or around the watchdog's directory is
refused when the run is planned; the window's file is made new and no
link by its name is followed.

## What was found, and what was done

1. **The new test of a run had taken another test's `#[cfg(unix)]` and
   its words**: on Windows the new test would not have been built, and
   the test of a journal that fails, which needs a Unix shell, would
   have run and failed. The new tests are in a file of their own
   (`kernel/tests/resume.rs`).
2. **`resume` was heeded before `end` and `stop` were looked at**: a
   paused actor was set running in the moment before a full stop
   reached it, or recorded as resumed and at once stopped. The file is
   heeded only when neither of the others is there. A run asked to end
   with a `resume` file beside it records nothing resumed and leaves
   no file (a test); that the two made in the very same moment set
   nothing going is how the loop is written, and no test can make that
   moment.
3. **The documents said "what a rule paused"**; the file reaches every
   actor that is paused, holding or switched, whatever set it so: a
   budget, a signal, another actor's request. And all that was counted
   against it is counted afresh. The documents and the module say so
   now; the run says which actors it set going and what each was; the
   window shows each paused actor with its cause, in the run's words.
4. **In a run whose actors are not confined, a paused actor could
   write the file and resume itself**, under any name. The documents
   said so; the run did not. It says so now as it begins, as it does
   of the answers to what is held.
5. **A file that found nothing paused was answered with "every actor
   that was paused is running again"**, and a failure after the first
   of several with "nothing is changed". The run now says which went
   on, or that none was paused. That such a file leaves no record in
   the journal is written in the decision.
6. **A file that could not be read was heeded at once without its
   name**: the name of whoever asked was lost where another program
   still held the file. It is tried again for two seconds, then heeded
   as `resume-file`, and that is said. A file that changed while it
   was read is waited for again.
7. **One left from before that could not be removed was heeded by the
   new run**; and one that could not be removed after it was heeded
   stayed for ever, so that the window's button did nothing and said
   nothing. Neither is heeded as it is; removal is tried again at each
   look; the window says when a file was there already, which then
   asks under the name it holds.
8. **Two tests of the module slept and then held that nothing had
   happened**, which a machine that stalls makes false. The module is
   asked at a moment that is named, and its tests name their moments.
9. In the window: the notice claimed a budget for every pause, and
   that a paused actor waits for ever (one that gives up waiting does
   not); the button lost the keyboard when it was pressed. The notice
   names each actor and its cause and claims no more; the button stays
   where the keyboard is while it waits, and the run's title has it
   when the notice goes.
10. **What followed the first line could spoil the name** (bytes that
    are not text, or text cut at the 1,024th byte). The first line is
    cut before it is read as text.
11. A file could hold a name the run itself acts under (`end-file`,
    `stop-file`, `resume-file`): such a one is now heeded as
    `resume-file`. Names of actors, and `window`, can still be written
    by anyone who can write there.
12. `kernel/src/again.rs` was not among the files held critical. It is.

After the fixes: the kernel's tests pass with the harness and without;
789 tests of the Python package, 29 of the core and 33 of the page
pass; 26 deliberate faults are in the list for the file. A run of the
toy models was given twenty-five files at once, its reader was paused
by its budget, the file with a name in it set it going, and the
journal of the run verifies. The page was driven at three sizes, light
and dark, through a pause and the button, with no failure of the
automatic checks.

## What was not done

- **Opening the file safely against whoever can write beside it**
  (not following a link, not waiting on a pipe, looking at what was
  opened and not at what was there a moment before). The answers to
  what is held and the `stop` file are read the same way; it is one
  piece of work for the three.
- The asking itself is not recorded when nothing was paused.
- One actor alone cannot be set going.
- No test has two actors paused, or one holding or switched, in a
  run; none makes the journal fail while actors are being resumed.
  The module's tests of a file that cannot be read or removed do
  nothing where they are run by a user who may do everything; the four
  faults that only they catch were made by hand and seen caught with
  the tests run as a user who may not.
- The shell's new command is compiled by CI alone, and has no test.
- Nothing was tried on Windows or macOS by hand.
- A test of the watchdog, unrelated to this, was given a longer
  silence (1.5 s for 0.4 s) after it failed once on a stalled machine:
  each wait in it is still longer than the silence.
