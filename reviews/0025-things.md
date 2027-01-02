# 0025. Things: bytes the kernel knows by their digest

What was reviewed: the change that adds things (`docs/adr/0007-things.md`):
the rules in both kernels, the policy and the profile of events; the store
and the actors' directories (`kernel/src/store.rs`), `put` and `drop` on
the wire, and how a run is given its directory for things.

Who reviewed: two AI reviewers, each on a copy of its own, neither of whom
wrote the change. One read the rules in the two kernels; the other the
side of files and processes, as an actor that means harm would. Both ran
what they claim unless they say otherwise.

## The rules

About 30,000 scripts were run through both kernels, among them 12,000 on
the grammar of types and of policies. The two kernels did not differ.

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. What a thing is said to be was said once for the whole run, by the first to have it kept. An actor with a rule for things could find out whether another had kept given bytes, with no rule for messages between them and no mark on what it then sent, and could keep the other from keeping or naming them | Fixed. What a thing is belongs to the one who holds it: the kernel answers an actor as if nobody else had kept the bytes. To one actor a thing is of one kind and one size for the whole run |
| 2 | Medium. A delivery that failed after a thing was handed over left the receiver with the bytes and without the mark of the message they came with | Fixed. The mark is the receiver's before the first thing is |
| 3 | Medium. The budget on things was spent after the actor's file had been read, and a refusal by the one who reads the file was not counted at all | Fixed. The asking is counted and the rule looked up before anything is read |
| 4 | Medium. Six wrong changes to the rules passed every test: among them the receiver's mark left off when a message names things, and what an actor holds surviving into the next run | Fixed. Four scripts more in the vectors |
| 5 | Low. A refusal about a thing said neither which thing nor of what kind | Fixed where the two can be said |
| 6 | Low. Three places in the Rust kernel would have let through what they could not look up; none could be reached | Two now refuse; the third skips a thing its sender never held, which sending does not allow |
| 7 | Low. The record of a thing handed over did not name the message | Fixed |
| 8 | Notes. An operator who lets a held message through is not held to what its sender still holds; the check before a run has no finding for a field no sender can fill; a message whose thing is gone from the store stops the run each time its delivery is tried | In `DEFERRED.md` |

The first fix of row 1 was wrong, and a new script in the vectors showed
it: a message sent with a thing of one kind could be delivered saying
another, if its sender had given the thing up and had it kept again as
something else in between. To one actor a thing is now of one kind for
the run.

## Files and processes

| # | Finding | What was done |
|---|---|---|
| 1 | Medium. What an actor was handed was a second name for the store's file. A confined actor could not change the bytes, and could change what is recorded about the file: take away everyone's leave to read it, or mark it to run as the run's user | Fixed. An actor is handed a copy of its own. The store and the directory of the actors' directories are their user's alone |
| 2 | Medium. Having a large thing kept a second time read the store's file whole again without telling the watchdog that the kernel was alive: shown to end a run in a full stop | Fixed. A file that is still the one that was read whole is not read again, and any reading tells |
| 3 | Medium. A file larger than its rule allows was read up to the rule's size before it was refused, each time, with no budget on it | Fixed with row 3 above; and a file that says it is too large is not read |
| 4 | Medium. Whether an actor's file has no other name was asked before it was opened. An actor flipping the name between files had a file that was not its own read 345 times in 20 seconds. It needs a second name for that file, which a confined actor on Linux cannot make | Changed, and not closed. The file is opened without following a link, and asked about once it is open. An actor that can make such a name can still win, more rarely. It is confinement that keeps it from making one: tried from inside a confined actor on Linux, and by CI on macOS and Windows, where it is refused as well |
| 5 | Low to medium. A confined actor can ask the system about names in the store and in other actors' directories, and on Linux watch them: it learns that a thing of a digest and a size is there | Not fixed. Said in the record of the decision and in `DEFERRED.md` |
| 6 | Low to medium. The record of the decision said a change to the store's file is seen when the thing is handed over. One made in place, with the file's time put back, was not | Fixed. The file is read whole and held against its digest as it is copied |
| 7 | Low. A link below the directory for things led the run to empty a directory elsewhere and give it to an actor | Fixed. Each place must be where its name says |
| 8 | Low. The kernel could be made to open any path, though not to read it | Fixed with row 4 |
| 9 | Low. Opening without waiting was said only for some systems, and nothing said so elsewhere | Fixed. Where it cannot be said, no thing is kept |
| 10 | Low. Two runs could use one directory for things | Fixed. One run at a time |
| 11 | Low, Windows, read and not run. A thing handed over again was removed first, which fails while its reader has it open and would have ended the run; names that are devices | Fixed as read: what is there is left, and such names are refused, for files and for actors |
| 12 | Notes. Other users of the machine could read the store; a program of the run lying in an actor's `out` directory is not looked for; a half-made file left by a kernel that was ended stays | First fixed. The others in `DEFERRED.md` |

## What was not looked at

Windows and macOS were read, not run. Timings were taken on a build that
is not the one released. No other file system than ext4. The fixes in
this record were made after the reviews and have been seen by their
author alone, by the tests and by the deliberate faults.
