# 0040. The launchers of confined processes take turns on Windows

What was reviewed: `confine/src/windows.rs`: `turn`, and where `run`
holds it.

What was seen: on Windows in CI a run of two confined actors had one of
them end at once with the code a stub gives when it cannot read its own
steps, twice running, in a test that had passed before with the same
code (`kernel/tests/shelf.rs`). The kernel starts an actor's launcher
and does not wait for it; each launcher reads the access list of a
path, adds its entry and writes it back, and both do so to where the
run starts and to the program they share, while an entry written to a
directory is also written to what is under it. One writing over what
another has just written leaves that other's entry out.

What was done: a launcher takes a turn before it makes its AppContainer
and opens anything to it, and gives the turn up before it starts the
program. The turn is a lock on a file among the user's local
application data, waited for a minute at most and then refused.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change. There was no Windows machine: what is said of Windows is
from reading, and the test of the turn itself was run on Linux.

What the review found, and what was done:

1. That the launchers run at once is so; which of two ways the entry is
   lost cannot be told from the log, and the turn closes both. **Whether
   it closes the fault is shown only by CI on Windows**, where the test
   that failed is the one that shows it. Not otherwise proven.
2. The turn covers everything that changes an access list, is given up
   on every way out and before the program is waited for, is not passed
   to the actor, and is let go of by the system when a launcher dies.
   No way was found for the kernel and a launcher to wait on each other.
3. The turn is among launchers with the same `LOCALAPPDATA`; a run's
   description can give an actor another, and its launcher then takes
   turns with no one. *Said in the module; left as it is.*
4. A process of the same user that holds the file kept every confined
   process waiting without end. *Waited for a minute, then refused with
   the reason.* A confined actor cannot open the file unless it was
   given the user's local application data.
5. The test took any failure for "held". *It asks for that one.* A file
   left open when the test's directory is removed. *Closed first.*
6. What is left behind did not name the lock file. *It does.*

The fixes after the review were seen by their author alone.
