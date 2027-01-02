# 0019. A run that takes many files, and is read as a conversation

Status: accepted, 29 December 2026. Tried with the toy models under the
kernel, and with the page driven in a browser; the window with it has
not been opened: see "What is not known".

## What is decided

- **An actor can be told which messages it answers** (`answers`, a
  list of schemas, in the description of an actor that writes, looks
  or listens). A message of any other schema is heard and is not a
  turn. Such an actor answers each message by itself: one it could
  not answer is counted, and the next is still answered; and it stays
  for as many words said back as it sent answers, whenever they come.
  Without the key every message is a turn, as before. In the
  profiles that take files, whoever is answered back (the reader, the
  analyst, the eye, the ear) answers only what comes in from outside.
- **`pscript init --files N`** makes a run that takes up to N files,
  one after another, in a profile that takes files (1 to 1,000; one
  unless said). Each actor then does for every file what it did for
  the one, and waits a day for the next. The run ends by itself when
  it has answered N files; before that it is ended by whoever began
  it, with the `end` file. Nothing of the kernel or of a policy is
  changed by it: it is the actors' descriptions that say how many
  turns they take.
- **Each file is answered by itself.** An actor holds nothing of one
  file when it is handed the next: what it wrote of the first is not
  before it when it reads the second. A run of many files is many
  answers in one journal, not a conversation that remembers: unless
  it is made to remember, which came later
  (`0023-what-was-said-before-kept-on-the-board.md`).
- **The window makes runs that take files to take many** (200), and
  shows such a run as what was given and what came of it: each file
  or word the person gave on their side, each thing a model wrote on
  the other, with its text read into the page; what went wrong is
  shown, and every step between is there to be shown when asked for.
- **A word written in the window is given to the run as a text
  file**, in a profile that takes text. The page gives the words; the
  shell names the file (`note-<time>.md`) and puts it, whole, into the
  run's own place for files. No more than 4,000 letters from the page
  (64 KiB in the shell), and no more than thirty in a minute: these
  are words the page gives without the person choosing anything in a
  dialog, so the shell bounds them, and the kernel marks them, as
  every file, as come from outside. What was written is shown again
  as written while the window stays open; after that, by its file's
  name.

## Why

Without `answers` a run could not be made to take a second file: the
reader would take what the checker said of its first answer for its
second turn, and the two would answer each other. And a person who
has given one file and read what came of it wants to give the next
without making another run.

## What is not known

- No model with learned weights was run through several files: how
  long a model that is kept loaded for a day holds its memory, and
  what a real answer to a short written word is worth, are not known.
- An actor that has waited a day for a file that did not come ends as
  one that gave up, and the run is then said to have failed.
- The budgets of a profile's policy were written for one file, and a
  run of many was paused by them for no fault: with the toy models,
  which answer at once, after some twenty files given together. Since
  then a run made for several files has budgets that fit as many
  (`docs/INSTALL.md`, "The budgets of a run that takes several
  files"), and a paused run can be set going again
  (`0020-set-going-again.md`). A run made before that keeps the policy
  it was made with.
- A file beyond the number the run was made for is left where it was
  put, or, if it comes while the last answer is waited for, is taken in
  and not answered; neither is said by the run.
- What an actor writes out is numbered by how many it has sent, not by
  which file it was of: after a file that could not be answered, the
  numbers of two actors' files no longer pair.

## What is left for later

A conversation that remembers: what was said before, kept under the
policy and shown to the model again. A word written to a run whose
profile does not take text. A paused run set going again by whoever
runs it. Budgets that fit a run of many files.
