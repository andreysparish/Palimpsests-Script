# 0059. The window asks whether a run remembers

What was reviewed: the switch on the window's page for a new run that
makes a run remember what was said before (`gui/src/ui/NewRun.tsx`,
`gui/src/ui/slots.ts`, the words in English and Ukrainian, the
stand-in for the shell), what it is asked for by
(`gui/core/src/make.rs`), `pscript profiles` naming for each profile
the actor that can be made to remember
(`src/palimpsests_script/starter.py`), the tests and the documents. No
file whose every change is reviewed as critical is touched, and no
kernel.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The tests of the three parts were run; the page was opened
in a browser with the stand-in; `pscript init` was run with
`--remember` for four profiles. The shell was read, not built. The
fixes were seen by their author alone; the page was then gone through
again in a browser with the stand-in.

What held: the page asks for remembering only where `pscript init`
takes it (the two profiles listed as able to, each taking files, so
that a run of two hundred files is asked for with it); the shell gives
what the page asks for to the core unchanged; a `pscript` that does
not name who remembers leaves the switch out; the switch is a
checkbox of the system's own, with its label and its description tied
to it, worked from the keyboard.

## What was found, and what was done

Nothing that had to be mended before the change could stand.

1. **The words said more than is so.** "The last six exchanges" are
   at most six, as far as there is room, and of what the actor was
   given only the beginning is kept. The words say that.
2. **What it costs was said only once the switch was on**, and a
   change to the text that describes a control is not read out by a
   screen reader. There is one text, the same on and off, with the
   cost in it: an earlier file can colour the answers to later ones.
3. **The Ukrainian** read as translated, and gave an actor's name a
   gender. Written again.
4. **The switch stayed on when another profile was chosen.** Nothing
   wrong was asked for by it; but a profile now begins with it off.
5. **The space beside the label worked the switch.** The label is as
   wide as its words.
6. **Six was in two places with nothing between them.** A test holds
   the page's number to the command's; the guide says `--remember 6`.
7. **The tests** of what is refused look at why, and take the least
   and the most that is allowed; a test makes a run from every
   profile, with remembering, and holds what is listed to what is
   made.

Not done: the switch stands among the models, under "Which models?",
though it is about how the run goes. In `DEFERRED.md`.

## What is left

In `DEFERRED.md`: how many exchanges, chosen in the window; a run
already made set to remember or not to; a heading of the switch's
own. Not tried: the window itself, on any system; a screen reader;
a model of real weights given what was said before.
