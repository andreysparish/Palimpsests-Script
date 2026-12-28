# 0017. A window beside the kernel

Status: accepted, 28 December 2026. The page and the core are tried; the
window itself has not been compiled where it was written, nor opened by
anyone: see "What is not known".

## What was wanted

A first run in a few steps for someone who does not live in a terminal:
choose what the models should do, name the models, begin, watch, stop.

## What was decided

- **A program beside the kernel, not a part of it** (`gui/`). The window
  does nothing a person at a terminal could not: it runs `pscript` and
  `pscript-run`, reads what the run prints, and writes two files, the
  ones a run looks for to end in order (`end`) or stop in full (`stop`).
  It does not read or write the journal, speak to an actor, or lift a
  full stop. The kernel, its record and its vectors are as they were.
- **Three parts.** A core with no window in it (`gui/core`, Rust), which
  is all the doing and is tested; a shell (`gui/src-tauri`, Tauri 2),
  which opens the window and does for the page what it asks, with the
  core; and the page (`gui/src`, React and TypeScript).
- **The page names no file to be read, written or run.** It is a web
  page, and is treated as one that could go wrong. The two programs are
  where the shell finds them or where the person chose in the system's
  own dialog, which the shell opens. A run is made where the shell
  suggested or the person chose, from model files chosen the same way; a
  path the shell did not hand to the page is refused. Files are put into
  a run from a dialog the shell opens or from what the system says was
  dropped on the window. A run is opened by its directory only if the
  shell made it (by the shell's own list, not the page's), its
  `run.json` reads as a run's description, and every place that names,
  with where files go in and come out, is under the directory with
  every link followed; this is asked anew for everything done with a
  run. The dialogs say what is chosen in the shell's words. What was
  dropped is kept a quarter of a minute and given once. A file in a run is named
  by its name alone, and a name that could be a path is refused. The
  page's content policy lets it reach its own files and the shell, and
  submit no form. What is left: the page can ask as often as it likes
  for what it may ask for; the window as a whole is not kept from being
  taken to another address; and a place can be changed by another
  program between being looked at and being opened.
- **What waits is done apart.** Everything the shell does for the page
  that waits (a dialog, a program, a file being copied) is done on
  threads of its own, so that the page is answered meanwhile.
- **A new run is three questions on one page**: what the models should
  do (the profiles, each in a sentence, from `pscript profiles`); which
  models (only the kinds the profile's actors take; none is a toy model,
  which is said); where the run is kept (a new folder, suggested). One
  button makes the run and begins it.
- **A run going on is read as sentences.** Each line the run prints is
  one entry: who sent what to whom, which file came in, which was written
  out, what was refused, what waits for a person. Records that say
  nothing a person acts on (a delivery, something kept) are behind one
  switch, with every record as it was printed. Files are given to the
  run where a message is given in a conversation: under what is
  happening, by a button or by being dropped.
- **Two ways to stop, told apart.** "End the run" is the ordinary one. A
  full stop is behind a question that says what it does: every process
  ended at once, written into the journal, and no run in that folder
  until a person removes the stop file. The window does not remove it.
- **Closing the window** while a run goes on asks first. If the person
  says to close, every run is asked to end, and waited for up to twenty
  seconds. A run that has not ended by then goes on without a window:
  its folder has a `running` file, and the window, opened again, offers
  to end it or stop it in full by the same two files.
- **A stop file is looked for, not remembered.** After a full stop the
  window looks at the folder when the run's page is come to, when the
  window is come back to, and when asked; Begin is there again once a
  person has removed the file.
- **Why a run would not begin is said where it is looked for**: the
  kernel's `refused:` line is shown as the run's ending, in its words.
- **What the run itself says is shown as it said it**: a profile the
  catalogs do not know, an actor's name, a record, a reason for a
  refusal. The window's own words are in English and Ukrainian.
- **Usability was held to written rules**, not to taste: contrast (4.5
  to 1 for text, 3 to 1 for edges, tested for every pair on both
  sides, with nothing read made fainter), the size of what is pressed,
  the keyboard, the automatic checks of WCAG 2.2 AA (no failure in nine
  states of the page, light and dark, at three sizes of window down to
  320 pixels wide), state never by colour alone. The window follows the
  system's light or dark and uses the system's own fonts; files and
  folders are chosen in the system's own dialogs, and the window's two
  questions (a full stop, closing with runs going) are asked in the
  page.
- **A new command, `pscript profiles`**, prints the profiles as JSON for
  a program that offers them.

## What is not known

- **The window has not been opened.** Where this was written there is no
  screen and the browser engine's libraries cannot be installed. The
  page was driven in a browser through a whole run with a stand-in for
  the shell; the core was run against the real programs through a whole
  run; the shell was written against the sources of the libraries it
  uses and is compiled only by CI, on Linux and Windows, as a
  developer's build. That the three work together in a window is first
  seen when someone opens it.
- What files dropped on the window come as on each system; the system's
  file manager being opened from Linux desktops other than the common
  ones; whether a program started on Windows without a console window
  behaves as it does with one; how the page is read out by a reader of
  the screen.

## What was left

- An installer with everything in it: the window needs the Python
  package and `pscript-run` installed. The lock file of the shell's
  crates is not in the repository: it is larger than can be put there
  by the way this repository is written to, and is made when the shell
  is built. The page's lock file is not there either, for the same
  reason. What the shell and the page name is named to the version;
  what those depend on in turn is not held.
- Answering what a run holds for a person (`pscript held`) from the
  window; the topology as a picture; stops and budgets; reading a
  journal that was left (the Auditor's work); opening a run that this
  window did not make; putting a removed run back in the list; words
  for someone new to all of this in place of the programs' own
  (`pscript held`, GGUF, the kinds of file); what a failed step said, in
  the page's language and not only the program's.
- Tests of the page as a page in CI: it is driven in a browser by hand
  with a script that is not in the repository.
