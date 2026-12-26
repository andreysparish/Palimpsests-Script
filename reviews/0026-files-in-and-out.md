# 0026. Files that come in and files that go out

What was reviewed: the change that lets files into a run and things out of
it as files (`docs/adr/0008-files-in-and-out.md`): the rules in both
kernels (`arrive`, `emit`, the policy's `allow.file_in` and
`allow.file_out`, what a file may be named), the two events more in the
profile; and on the side of files, the directories `in`, `out` and
`leaving`, the taking in of files (`kernel/src/intake.rs`), `file_out` on
the wire, and what the run tells the store to do.

Who reviewed: two AI reviewers, each on a copy of its own, neither of whom
wrote the change. One read the rules in the two kernels; the other the
side of files and processes, as an actor that means harm would. Both ran
what they claim unless the row says "read".

## The rules

About 13,500 scripts were run through both kernels by the reviewer, 7,500
of them from generators of its own (rules for files at random, odd names,
records that fail, receivers that are stopped), and 191 ways of writing
the rules for files. The two kernels did not differ.

| # | Finding | What was done |
|---|---|---|
| 1 | High. An actor could ask for a file to be written out under the name the store used for a file half made (`.r.md.leaving`). The next file written out as `r.md` then replaced it and removed it, with both on the record as left; and one written under such a name was removed when the next run began | Fixed twice over. A name asked for does not begin with a dot (nor a space, `-`, `~`). And a thing is made ready in a directory of the run's own, `leaving`, that no name asked for reaches |
| 2 | Medium. Names that are a device on Windows were taken for files' names: `COM¹`, `LPT³`, `NUL .txt`. So were names with characters that are not seen or that turn the order of reading round | Fixed in both kernels, with a fixed list of such characters, and in the vectors |
| 3 | Medium. Nothing in the Rust tests held the kernel to stopping when a file recorded as left cannot be let be seen | Fixed. The journal of a script can be told to fail there (`fail_left`), in both kernels, and a script in the vectors does |
| 4 | Medium. Sixteen wrong changes passed every test or vector: among them a receiver that is holding or switched let through, the order in which a file is asked about, a later rule not looked at when the first is too small, the receiver marked when the file comes and not when it is taken | Fixed for fourteen, by scripts in the vectors. Two could not be told from the right code: all marks an actor has begin the same way, and a script cannot ask with what is not text |
| 5 | Medium. The random scripts hardly reached a file going out, and never a record of a thing that fails | Changed: files go out under names that may, records of things fail, the rules for files come in other orders and sizes |
| 6 | Medium. A rule for files coming in whose schema takes none of the kinds the rule names let nothing in, and the check before a run said nothing | Fixed. A finding, in both kernels |
| 7 | Low. For writing out, the first rule of the kind was the one, and a thing too large for it was refused though a later rule would take it | Fixed. The first rule that takes the actor, the kind and the size, as for files coming in |
| 8 | Low. The reference kernel said `@in` holds a file that came in; the Rust kernel said no actor of that name holds anything. No script could ask | Fixed in the reference |
| 9 | Low. The journal of a script gave the same name twice (`r.md` twice, then `r.2.md` asked for) | Fixed in both: a name written is taken, whichever name was asked for |
| 10 | Low. The same bytes come as another size were refused as "another type" | Fixed. Said apart |
| 11 | Low. Words in the record of the decision that the code did not keep: "asked in two steps", "stopped or ended", "never written over" | The record of the decision says what is done |
| 12 | Notes. A file for a fallback has no finding; a rule for writing out that an earlier one hides has none; a file recorded as come in may never be delivered; all empty files are one thing | In `DEFERRED.md`; empty files are not taken in |

## Files and processes

| # | Finding | What was done |
|---|---|---|
| 1 | High. Row 1 above, shown on the disk: a file written out and recorded was gone | Fixed as above |
| 2 | High. Writing a large thing out was done without telling the watchdog that the kernel is alive. A thing of 300 MiB ended the run in a full stop, and an actor with a rule for it can ask for that | Fixed. The copy is made before the kernel is asked, for an actor that holds the thing, and tells as it goes. Tried here: 300 MiB in and out with one second of silence allowed, 21 seconds of work, no stop |
| 3 | High. Reading a large file in told the watchdog only once it was read: a full stop, and again in every later run until the file was taken away | Fixed. It tells as it reads. Tried as in row 2 |
| 4 | Medium (read). A run cut off between the record of a thing's leaving and the file's being seen has the record and no file, and the next run removed the copy | Not changed. Said in the record of the decision: the record says a thing was let out, and whoever reads a journal that ends there looks in `out` |
| 5 | Medium. A file that could not be read into the store (no room) kept every file after it from being looked at, said nothing, and was read again twice a second | Fixed. It is refused, with the reason said, until it changes |
| 6 | Medium. Names that begin with a dot, a space, `-`, `~`, or carry a turn of the order of reading, went out | Fixed with rows 1 and 2 of the rules. A name can still end in `.exe`: in `DEFERRED.md` |
| 7 | Medium (read). Where a file has no second names, a file was let be seen by copying over whatever stood there, unsynced | Fixed. The copy is into a file made new, synced, and removed if it fails |
| 8 | Low. What stands in `in` and is not taken (a link, a directory, a name with `:`) was passed over without a word | Fixed. Said once |
| 9 | Low (read). A file that grew past its rule while it was read was recorded as refused for a reason that was not so, if a later rule was larger | Fixed. A file that is not what it was when it was looked at is looked at anew, and nothing is recorded |
| 10 | Low (read). Whether a file stands still went by its length and time of change alone. An empty file made first and written later was taken empty | Changed. On Unix which file it is and when that changed are part of it; an empty file waits. A writer that stalls is still taken half written: in `DEFERRED.md` and the install notes |
| 11 | Low (read). Moving a file to `taken` could replace one there, and moved a file that was replaced since it was read | The first fixed: a second name, then the first removed. The second in `DEFERRED.md` |
| 12 | Low. A file half read into the store by a run that was killed stayed there | Fixed. Removed when the next run begins, which holds the directory alone |
| 13 | Notes. A confined actor can ask whether a name it guesses is in `in` or `out`; nothing but a budget bounds what is written out; on Windows a path can pass 260 characters and a placeholder of a cloud service may not be read; a kernel used as a library with a journal that writes no files records a thing as left | In the record of the decision or `DEFERRED.md` |

Found sound by the reviewers, and run: a link, a named pipe and a
directory in `in` are not read; a person's file with a second name is
taken; a confined actor on Linux cannot read, list, write or link in
`in`, `taken` or `out`; a name asked for cannot leave `out`, and a file,
a directory or a dangling link under it sends the file beside it; the
file in `out` is not the store's file; a file larger than every rule is
refused without being read; what was refused once read is not left in
the store unless someone holds it.

## Deliberate faults

Sixty-seven wrong changes to the new code are in `tools/faults_files.py`,
each caught by a test or a vector. Along the way eight were dropped as
not to be told from the right code on the system the tests run on (a
check made twice, a branch only a file system without second names
reaches, a bit only Windows takes away), and the tests that were missing
for the rest were written.

## A second look

A third AI reviewer, who had seen neither the change nor the first two
reviews at work, read the fixes against the tables above. Every fix was
found made; two held only in part.

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. A thing was made ready, whole, before the kernel had said anything, for any actor that held it: an actor with no rule, one stopped by its budget, or after a full stop, had 40 MiB copied at each asking | Fixed. The kernel is asked first, without recording, whether as things stand the thing may leave (`may_emit`); `emit` asks it all again. A test asks on the wire and counts |
| 2 | Medium. Nothing held the kernel to telling the watchdog that it is alive while a large file comes in or goes out | Fixed. A run takes 48 MiB in and writes it out with one second of silence allowed |
| 3 | Medium to low. Where files have no second names, letting a file be seen copied it again, in silence | Fixed. It is moved, if nothing stands there |
| 4 | Medium to low (read). On Windows the file in `out` lost its being read-only when the first name was removed | Fixed. Set again after |
| 5 | Low to medium. A file in `in` that cannot be opened was tried twice a second for ever, with nothing said | Fixed. Refused, and said, until it changes |
| 6 | Low. The list of characters not seen in a name was held by five of them; the order of "another type" and "another size" by nothing | Fixed. Each end of each run of the list, and its neighbours, are in the vectors |
| 7 | Low. Characters that show as nothing or as a space and are not in the list: fillers, the other spaces, marks that choose how a sign looks | Not changed. In `DEFERRED.md` |
| 8 | Low. Some fixes to the taking in are held by no test: which file it is as part of standing still, a store that fails, a file that grew | Not changed: each needs a race or a full disk. Said here |
| 9 | Notes. Ten thousand files under one name end the run; on Windows a read-only file taken in may stay in `in` | In `DEFERRED.md` |

The fixes of this second look were seen by their author alone.

## What CI showed

On Windows the run of the new test with a large file was stopped by the
watchdog: the file was written with the kernel telling that it is alive,
and then made sure of on the disk all at once, which took longer than the
second allowed. A file is now made sure of every four mebibytes as it is
written, with a telling after each. Seen by its author alone.

One deliberate fault was taken out of the list after CI: the kernel not
telling the watchdog that it is alive while a file is read in. The test
that holds it to that reads 48 MiB with one second of silence allowed,
and on a machine that reads that much in under a second nothing is seen.
The test stays; that the telling is there is not held by a fault.

Six deliberate faults for things pointed at text that this change moved
or doubled, and would have been skipped as stale. They point at it again;
kinds and sizes of the rules for things and for files are read in one
place.
