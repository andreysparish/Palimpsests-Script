# 0061. A run that asks before it writes out

What was reviewed: a run made to ask a person before a file is written
out (`pscript init --ask-before-out`; `starter.asks_out`, `asked_out`;
the switch in the window where a session is made), and a held file of
text listed with its text so that it can be read in the window and let
through there (`held._text_of`, `held.listed`; `gui/core/src/held.rs`
`read`, `may_approve`; `gui/src/ui/Held.tsx`), with the tests, the run
of the whole way in CI and the documents (`docs/ASKING.md`). No kernel
is changed.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it; the path by which a person lets a file through was reviewed
as critical. The tests of the three parts were run; runs were made
from three profiles and begun with the kernel: held, listed, let
through, refused, ended with files waiting, and with a record forged
in the held directory. The shell and the window were read, not built
or opened. The fixes were seen by their author alone; after them the
whole way was run again with the kernel, the core's walk with the real
`pscript`, and the page gone through in a browser with the stand-in.

What held: on approval the kernel reads the thing's bytes again and
writes them out only if they are those it named, so a file changed in
the store between its being shown and its being let through is not
written. An actor whose file waits goes on. A file with anything in
it that is no letter was already not let through from the window.
Shown as text, with long lines broken, nothing lies off to the side.

## What was found, and what was done

Nothing that had to be mended before the change could stand.

1. **A record rewritten in the held directory showed one text while
   another was written.** The digest and the place were taken from
   the record and not held to the name of its file. It needs writing
   where the records are, which a confined actor cannot do, and one
   that can may answer them itself. Now the text is given only if the
   record's digest is the one its file is named by, and the shell
   passes it on only if the place is the run's own store. The
   documents say that it holds where actors are confined.
2. **Letters that are not seen and were not written out**: those that
   choose between forms of a letter, and blanks that are letters.
   Added to what is written out as what it is.
3. **A file could be let through with its text below the edge of a
   box that scrolls.** What can be let through is now shown at its
   full height, with how many lines and letters it is.
4. **A tab or a line ended as some systems end it made a file of text
   not whole, and the page said it was long or not text.** Tabs are
   kept, such a line is a line, and the page says the third reason.
5. **What was written of the last file a run takes cannot be
   answered**: the run ends when its actors have. Two files or more
   does not cure it, it moves it. The words where a run is refused,
   the guide and the command's own say so, and say to have the run
   take more files than it will be given. In `DEFERRED.md`: a run
   that stays open while something waits.
6. **The policy was changed as text, not as what it is read as**: a
   rule's heading with a note after it was passed over and left
   unheld, one that held already was held twice. What is written is
   now read back, and is given only if every rule for files written
   out holds.
7. **The switch's words said more than is so**: only files wait,
   what the models say to each other does not, and a long file is not
   read in the window. Written again, in both languages.
8. **With remembering**: a reply whose file waits or is refused was
   still sent on, and is kept and given again. Said in the guide.
9. **Small**: sixteen thousand, not four, in the window's README; the
   run in CI answers under a name that is not the window's, and says
   so if nothing was held; a long path to a thing is given.

## What is left

In `DEFERRED.md`. Not tried: the window itself, on any system; the
investigation profile begun with the kernel and made to ask; a model
of real weights. The kernel says one was not answered where three
were, when a run ends with the last file's writings never shown: not
of this change, and not looked into.
