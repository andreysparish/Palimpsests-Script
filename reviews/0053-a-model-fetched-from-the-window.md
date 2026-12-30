# 0053. A model's file fetched from the window

What was reviewed: the window's part of `docs/adr/0021`: the core's
following of `pscript fetch` (`gui/core/src/fetch.rs`), the shell's
three commands for it, and the page's section on its page of models.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer ran the core's tests (the fetch tests three
hundred times over), wrote stand-ins for the program that end, stall
and leave things behind them, ran the real program against a file
taken away under it, and type-checked the shell against its real
libraries. The fixes were seen by their author alone: with tests in
the core, with the shell type-checked and linted against its real
libraries (it is not linked here), and with the page built, tested
and driven in a browser again.

What held: neither the address nor the SHA-256 can be taken by the
program for anything else (an address begins `https://` and is plain
letters; a SHA-256 is 64 digits; no shell stands between). The page
chooses neither where a file goes nor the policy. The name the program
gives a file is cut to its last part before it is looked for. No
deadlock among the threads of a fetch; a program that is ended is
reaped. Stop cannot press Fetch. The stand-in's switch for "no policy"
is not in the window.

## What was found, and what was done

1. **"Stopped. Nothing was kept." was said of a file that was kept.**
   Stopping was done by no longer reading what the program said; a
   file that came whole in that moment, or while its last bytes were
   made safe on the disk, had its name, was not in the catalogue and
   could not be fetched again. Stopping is now done by ending the
   program's input, which it watches (`--until-input-ends`), and
   everything it says is read to its end: a file that came whole is
   told as fetched (a test).
2. **Stop did nothing while a fetch was being begun**: the page showed
   it at once, the shell had nothing yet to stop, and the fetch went
   on. A fetch is claimed before anything is started and can be
   stopped from then on.
3. **A program that left something behind it, holding its output
   open, kept its ending from ever being told**, and the window
   fetching till it was closed. What it prints is read by threads of
   its own and waited for two seconds past its ending; one that closes
   its output and goes on is ended after twenty (two tests).
4. **The page could stay "fetching" for ever**: it heard a fetch only
   from within the asking for it. It hears what any fetch tells for as
   long as the window is there, and takes from the shell whether one
   is going.
5. **A page that was not what it should be could bring files into the
   catalogue and send what it liked to an allowed host**, with a
   SHA-256 of its own making. The shell asks the person first, in a
   box of its own. The window's description said that no model's file
   comes but one the person added; it says what is so now.
6. **Sweeping removed whatever ended in `.part` and began with a
   dot**, a fetch going on beside it included (the real program then
   fails at its very end). Only files a fetch named, and only its own
   or ones that have lain ten minutes.
7. **A fetch that had to be ended left its half-written file**, of
   many gigabytes perhaps, while the page said nothing was kept. It is
   removed when the program has been reaped (a test).
8. Asking what the policy allows started a program each time, as many
   at once as were asked: one at a time now.
9. "Nothing was kept" was said of a fetch that failed after the file
   was kept (a log that could not be written). It is said of refusals
   only.
10. A fetch going on lost its Stop when the policy was changed under
    it. What is going on is shown whatever the policy says.
11. The keyboard: pressing Fetch dropped it nowhere, and the end of a
    fetch took it from wherever the person was. It goes from Fetch to
    Stop, and to the section's title only from Stop or from nowhere.
12. Nothing showed that Stop was taken. The button says so.
13. The core's tests could fail once in some tens of runs ("text file
    busy": a program written a moment ago, started while another test
    starts one). They try again.
14. Files of many gigabytes went where Windows carries a person's
    settings from machine to machine. They go beside, not there.
15. Words: a full stop missing, one sentence used for two things, an
    apostrophe unlike the rest, and two Ukrainian sentences made
    plainer.

Of the notes: a policy that is there and cannot be looked at is said,
not taken for none; the stand-in was made truer to the program (what
it refuses and in which order, that stopping takes a moment); that an
address is visible to others on the machine while the program runs is
in the install guide.

After the fixes: 39 tests of the core, 34 of the page and 835 of the
package pass; the shell is clean under the linter against its real
libraries; the page was driven at three sizes, light and dark, through
a refusal, a fetch, a stop and a computer with no policy, with no
failure of the automatic checks.

## What was not done

- **The window has not been opened**, and has fetched nothing. The
  box that asks the person was not seen.
- Windows: that ending the program's input ends it there as here, and
  that a program started through a launcher is ended with it, were not
  tried. If the launcher is ended and the program lives on, it ends
  when it next looks at its input, and what it left lies ten minutes.
- The window does not ask before it closes with a fetch going on.
- The page's following of a fetch has no tests but the stand-in's own
  and the browser, by hand.
- The catalogue's file can be written a moment out of date when a
  fetch ends as the page of models is opened; the next opening mends
  it.
