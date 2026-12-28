# 0048. A window beside the kernel

What was reviewed: the window of `docs/adr/0017` as first written: its
core (`gui/core`), its shell (`gui/src-tauri`), its page (`gui/src`),
the command `pscript profiles`, the workflow `.github/workflows/gui.yml`,
and what `gui/README.md`, the decision record and `CHANGELOG.md` say of
it. The shell's commands are what stands between a web page and the
programs and files of a person's computer, and were reviewed as what
is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The shell was read against the sources of the libraries it
uses (it cannot be compiled where this was done). The core and the page
were built and tested; the real kernel was driven by hand through an
end, a full stop and a refused start; the page was driven in a browser
with a stand-in for the shell, at three sizes of window, light and
dark, in English and Ukrainian, with the automatic checks of WCAG 2.2
AA, and read against Nielsen's ten heuristics. The fixes for what was
found were seen by their author alone, with tests for each where a test
can be had, and the page driven again as below.

What held: nothing was found by reading that would stop the shell
compiling; the page shows everything a run says as text and runs no
script of its own making; what the page reads of a record (the ways a
run ends, the codes its program ends with, how a file taken in is
said) is what the kernel prints; no record is lost between the page
listening and the run beginning; the workflow's steps match what the
walk prints.

## What was found, and what was done

1. **The page could name any program, and the shell ran it.** The
   command that set where the two programs are took a path from the
   page. Now the shell asks the person in the system's own dialog and
   keeps what was chosen; the page says only which of the two.
2. **The page could name any file to be copied into a run**, as "what
   was dropped". Now the shell keeps what the system says was dropped
   on the window, and the page says only into which run it goes.
3. **The page could name any directory to make a run in or open as a
   run, and any model file.** Now a run is made only where the shell
   suggested or the person chose in a dialog, from files chosen the
   same way; and a run is opened only if the shell made it, by a list
   the shell keeps itself.
4. **A place of a run could lead out of its directory by a link**: the
   check was of the names alone. Now every place is held to be under
   the directory with links followed, and a file read from a run is
   held to be in its directory the same way.
5. **Nothing stopped the page sending a form elsewhere.** The content
   policy now forbids it.
6. **Why a run would not begin was hidden.** The kernel says it on its
   output before any record (`refused: …`), and the page put that
   aside under "About this run" and showed a general sentence. It is
   now the run's ending, in the kernel's words, and in the timeline.
7. **After a full stop, Begin stayed off until the window was opened
   again**, though a person had removed the stop file. The folder is
   now looked at again when the run's page is come to, when the window
   is come back to, and by a button.
8. **A run left going by a window that was closed could not be ended
   from the window.** Its page now offers to end it or stop it in
   full, and looks again every two seconds until it is gone. The two
   are refused for a run that is not going on, so that no `end` file
   is left for the next run to find.
9. **Closing the window with runs going on gave no warning.** It asks
   now, and says what closing does.
10. **A run that could not be begun after "Create and begin" said
    nothing.** The reason is now on the run's page.
11. **At the window's smallest size the list of runs had no height**,
    and a run come to from a scrolled page was shown from its middle.
    A narrow window now scrolls as one page, and a page come to begins
    at its top.
12. **Nothing said that a run was waiting for a file.** It says so now,
    and shows how long the run has gone on.
13. **A step of the new run's page was made fainter**, which took its
    hint below 4.5 to 1 in light. Nothing read is faded now, and a test
    holds it.
14. **What could be pressed to show a record was 20 pixels high.** It
    is 30 now; the claim of 26 everywhere was untrue and is 24, which
    is what the test measures (it also measured in the wrong unit).
15. **A held message or file that was vouched for stayed counted as
    waiting.** It is counted off.
16. **An actor the kernel ended was shown as failed**, and one set
    going again as stopped. They are told apart as the kernel does.
17. **A code the page had no sentence for was shown as the sentence's
    name.** It has a sentence with the number.
18. **What was chosen for a new run was lost on looking at another
    page.** It is kept until the run is made.
19. **A wrong file chosen as a program could hang the window**, and
    each thing asked of the shell ran `pscript --version` again. A
    program asked a question is given a time to answer in, and is asked
    what it is only when the page asks which programs there are.
20. **On Windows each program started would open a console window**
    (by reading; not seen). They are started without one. What Python
    prints is read as UTF-8, and the profiles are printed in ASCII.
    Names Windows takes for devices, or reads without their last dot
    or space, are refused as names of files. A real path is written
    the plain way (`C:\…`), not the long one.
21. **The programs' words inside the Ukrainian page were not marked as
    English** for whoever has the page read out. They are, wherever
    the page shows them; each failure now begins with what was being
    done, in the page's language.
22. **Ukrainian wording**: seven sentences corrected (grammar, an
    unclear pronoun, "ухвалювати" for a decision, "комп’ютер" for
    "машина"), the event sentences put in one tense, the apostrophe
    made the typographic one. "Повний стоп" is kept: it is the term
    the project uses.
23. **The documents said more than was so**: that the page had no way
    to a file or a program; that everything pressed was 26 pixels;
    that the automatic checks passed, without saying at what size;
    that CI had built the shell. Each now says what is so, and what is
    not held.
24. **The workflow**: the shell's crates and the page's packages are
    named to the version (neither lock file is kept: the page's was
    meant to be, and could not be put in the repository); the walk has a time limit; a change to the
    kernel runs it; Python is the one the other jobs use.

## A second pass, on the fixes

An AI reviewer who had seen neither the code nor the first review's
fixes read the rewritten shell against the libraries' sources, and
proved it by compiling and linting the shell's own file, word for
word, over stand-ins with the libraries' real signatures (the libraries
themselves cannot be built where this was done). Nothing was found that
would stop it compiling. What was found, and done:

25. **Where files go in and come out was not held to the run**: either
    could be a link out of it, and files were then read and written
    there (shown by a test). Both are held to as the other places are,
    and a link that leads nowhere is refused.
26. **Commands after the first did not ask again whether the run was
    one the shell made.** Each does now, on the directory as it truly
    is at that moment.
27. **A program that ended and left another holding its output was
    waited for past its time** (six seconds where one was given). What
    it printed is waited for no longer than the program is.
28. **The system's dialogs had no title**, so the page decided what a
    person thought they were choosing, the program to be run included.
    Each says what it is for in the shell's words, and opens over the
    window.
29. **What was dropped was kept without end** and could be put into a
    run much later. It is kept fifteen seconds and given once; and one
    file that cannot be put in no longer keeps the rest out.
30. **Everything that waits was done on the threads that answer the
    page**: two dialogs left open could have kept a run from being
    stopped. It is done apart.
31. **Closing ended the runs twice over**, up to forty seconds with the
    window still; and a page that never answered could hold the window
    open. The runs are asked once, and a second request to close
    within a minute closes.
32. Smaller: overlapping looks at a run's folder keep the newest
    answer; a look repeated every two seconds does not say its failure
    over and over; two more kinds of device name are refused.

Seen by their author alone, and proved the same way: the fixes of 25
to 32.

Left from the second pass: the window as a whole is not kept from being
taken to another address; a stale `running` file lets an `end` be
written for a run that is not going; an offer of a path does not say
whether it was of a file or a folder, and does not run out; a run made
whose folder then cannot be read is not recorded; a network path on
Windows keeps its long form; a name with a colon in `run.json` is not
refused on Windows; a program's own child is not ended with it on
Windows.

After the fixes: the core's 25 tests and the page's 26 pass; the core
was walked again against the real kernel and the Python programs
through a whole run; the page was driven again through eighteen runs of
the script (three sizes, light and dark), each through a new run, a
full stop, a second run to its end, a file shown, and the other pages:
no error of the page, no failure of the automatic checks, and each of
6, 7 (as far as Begin being off and the button there), 11, 12 and 18
checked by the script.

## What was not done

- The shell has still not been compiled, and the window not opened.
  Everything said of the shell is by reading.
- Nothing was tried on Windows or macOS: the console windows, what a
  drop brings, the file manager, device names.
- No reader of the screen was listened to.
- The page is driven by a script that is not in the repository, and CI
  does not drive it.
- Left as they were: a dialog can open behind the window (it is not
  tied to it); a path that is not Unicode fails the command that would
  show it; the copy of a file into a run has no limit of size, and a
  run that looks while a large file is being copied may take it half
  written; an actor's process that outlives the kernel on Windows could
  hold back the word that the run ended; the version of Node in CI is
  the runner's; nothing of what the shell's crates depend on is held to
  a version; the timeline redraws whole on every line.
- Left for later steps, and written in `DEFERRED.md`: plainer words
  for someone new, a removed run put back, a sign when a run ends.
