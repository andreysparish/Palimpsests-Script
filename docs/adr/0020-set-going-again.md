# 0020. What is paused is set going again by a person

Status: accepted, 29 December 2026. Tried in runs under the kernel with
stand-in actors and with the toy models, and with the page driven in a
browser; the window with it has not been opened: see "What is not
known".

## Why

A rule of a policy can pause an actor, set it to holding or switch it to
its fallback: a budget that was overrun does. The kernel could always
set such an actor going again when an operator said so, and records it
(`resumed`). But a run begun with `pscript-run` gave an operator no way
to say so: the only files it looked for were `end` and `stop`. In a run
of many files, a reader that answered more in a minute than its budget
allowed was refused from then on, until it gave up waiting or the run
was ended.

## What is decided

- **A run looks for a file `resume`** in its watchdog's directory,
  beside `end` and `stop`, at every turn of its loop. A run that is
  being stopped or asked to end heeds none.
- **The file holds who asks**: a name on its first line, of the kind an
  answer to what is held has (1 to 64 of a to z, A to Z, digits and
  `. _ - @`; UTF-8, or UTF-16 with its mark). A file that holds no
  such name, or a name the run itself acts under (`end-file`,
  `stop-file`, `resume-file`), is heeded all the same, under the name
  `resume-file`: as with `end`, it is the file that asks.
- **It is heeded a moment after it was last changed** (300 ms), so
  that a name still being written is not missed, and then removed. One
  that cannot be read is tried again for two seconds, and is then
  heeded without its name, which is said. One that cannot be removed is
  said once, is not heeded again as it is, and is removed when it can
  be. One left from before is removed as a run begins, and one the run
  did not come to heed as it ends.
- **Every actor that is paused, holding or switched goes on, whatever
  set it so**: a budget, a signal, or another actor's request that a
  rule heeded. All that was counted against it is counted afresh, not
  only what was overrun. Each is recorded (`resumed`, with the actor,
  the name and what it was), and the run says which they were. The
  fallback and the operators' actors are not reached. An actor that was
  stopped or killed stays so. A full stop is not undone: after one
  there is no run to heed the file. No event is added to the profile,
  and no policy changes.
- **A file that finds nothing paused leaves no record.** The run says
  on its output that nothing was changed. Recording the asking itself
  would be an event more in the profile, and is left until one is
  wanted for another reason.
- **All of them, not one.** The file names nobody to set going. To
  choose one actor a person would have to know its name and its
  standing, which the window can show and a file cannot ask back.
  That is left for later.
- **A run whose actors are not confined says so of this file as it
  begins**, as it does of the answers to what is held.
- **The window says which actors are paused and by what**, in the
  run's own words, and has a button that makes the file with the name
  `window` in it. It makes it for a run that is going on and for no
  other, and says when a file was there already, which then asks under
  the name it holds. The shell writes the file; the page names neither
  the file nor the name.

## What it does not do

- It proves nothing of who asked. A name in a file is a word. `end`
  and `stop` can only end a run; this file lifts what the policy did.
  An actor that is not confined can make it, with any name in it, and
  so set itself going again as often as it is paused: each time is on
  the record, under the name it chose. A run in which that matters
  confines its actors, which are then given nothing of the watchdog's
  directory.
- It does not tell a pause that a budget made from one that another
  actor asked for: both go on. Whoever asks is shown the cause of each
  in the window, and on the run's output before.
- It does not change why the actor was paused. A budget that was
  overrun is counted afresh, and is overrun again if what overran it
  goes on: in a run of the toy models given twenty-five files at once,
  the reader was let go on and the checker was paused next. Budgets
  that fit a run of many files are a matter of the profiles, and are
  not changed here.
- A switched actor goes on while its fallback is not told so. This is
  how the kernel has resumed since it could; it is only now reached in
  a run.
- It is not an answer to what is held (`pscript held`), and lets no
  held message through.

## What is not known

- The window has not been opened by anyone. The shell with the new
  command is compiled by CI alone.
- Nothing was tried by hand on Windows or macOS: a file held open by
  another program there, or one that cannot be removed, is handled by
  reasoning and by tests that run on Unix.
- Between looking at what the file is and opening it, the name can be
  given to something else by whoever can write in that directory (a
  pipe, which would hold the run until its watchdog stops it; a link to
  another file). The answers to what is held and the `stop` file are
  read in the same way. Whoever can write there can also write `stop`.
- Two tests of the file (one that cannot be read, one that cannot be
  removed) do nothing where the tests are run by a user who may read
  and write everything.
- That `resume` and `end` made in the very same moment set nothing
  going is how the loop is written; no test can make that moment.
- How a run of many files behaves when it is let go on again and again
  was not tried with models of real weights.
