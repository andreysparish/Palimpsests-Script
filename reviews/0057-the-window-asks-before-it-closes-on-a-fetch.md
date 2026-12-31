# 0057. The window asks before it closes on a fetch

What was reviewed: the window asking before it closes while a model
is being fetched, as it did while runs go on, and saying which it is
(`gui/src-tauri/src/lib.rs`, the page's dialog, the words in English
and Ukrainian, the stand-in for the shell, the documents). No file
whose every change is reviewed as critical is touched.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The shell and the page were read, not built or opened; the
fetch program was run against a host of the reviewer's own, with its
input ended at three moments. The fixes were seen by their author
alone; the page was then gone through in a browser with the stand-in.

What held: no order of locks that can stop the window; a fetch is
stopped as the window goes, and one that is only being begun cannot
start after it; with runs and a fetch together the fetch goes on
while the runs are waited for, and is then stopped; the dialog's
states pick the right title, text and button; the stand-in's hook is
not there in the window.

## What was found, and what was done

Nothing that had to be mended before the change could stand.

1. **Told to keep the window open, the window closed without asking
   the next time**, if that was within a minute: the rule that a page
   which does not answer cannot hold the window open took an answer
   for none. That was so before, with runs; with a fetch it costs
   what has come. An answer to keep the window open is now told to
   the shell, and the next asking is asked anew.
2. **"What has come so far is not kept" was not always so.** A file
   whose last piece has come is given its name without another look
   at whether it is still wanted: closed in that moment, the window
   leaves the file in its place and not in the catalog. The words say
   what is so (a file that has not come whole is not kept), and the
   rest is in `DEFERRED.md`; the fetch program is not changed here.
3. **Comments stood over the wrong things** in three places. Put
   right.
4. **In the stand-in, saying to close left the page waiting for good.**
   It is told that closing came to nothing.
5. **`DEFERRED.md` had one thing twice.** Once.

Smaller: the window asks only while the fetch program is fetching,
not while the person is still being asked whether to fetch; a fetch
that ended while the question stood is said to have ended; asked
again while runs are being ended, the page goes on ending them; what
the dialog says is read by a screen reader with its title; the
English of one sentence; the readme says "by its close button".

## What is left

In `DEFERRED.md`: a file finished as the window goes is kept and not
in the catalog; the fetch program can go on for up to a minute after
the window; quitting otherwise than by the close button does not ask.
Not tried: the window itself, on any system.
