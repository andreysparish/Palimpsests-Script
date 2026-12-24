# Review 0015 — confinement on macOS and on Windows

Scope: `confine/src/macos.rs`, `confine/src/windows.rs`,
`confine/src/windows/sys.rs` (every `unsafe` block), the new front of
`confine/src/lib.rs`, and their use in `kernel/src/bin/pscript-launch.rs`
and `kernel/src/run.rs`. Reviewer: an AI reviewer that had not seen the code
being written.

What this review could and could not do: it was made on Linux, before the
parts for macOS and Windows had been compiled or run anywhere. The reviewer
read them against the systems' documented interfaces, compiled copies with
the conditions for the other systems turned on to see that they build and
pass the lints, and ran the parts that are plain data. What the systems
then do with a profile or an AppContainer it could only reason about, and
said how sure it was of each claim. The first run of these parts is the
one in CI.

Result: 15 findings — 1 high, 4 that would fail when run, the rest medium,
low or notes.

| # | Finding | Outcome |
|---|---|---|
| 1 | Two entries of the faults list no longer matched the code | Fixed |
| 2 | High, Windows. The new process inherited every handle open in the launcher, and its console: an actor could hold the kernel's own input and outputs, and read from and write to the operator's console | Fixed. It is given the launcher's input and outputs by a list and nothing else, and no console |
| 3 | macOS. Reports of programs ending before they begin under a profile that refuses by default, on the newest systems; cause not known | Open. The profile here is wider than those reported; the test starts a program by hand first, so that what the system says is seen. The root directory is opened to read |
| 4 | macOS. Code not in the system's shared cache could not be mapped to run: an interpreter with libraries of its own would not start | Fixed. Allowed for the system's directories and for what is given |
| 5 | Windows. A path to read whose access list the user may not change (a program installed for everyone) made the run fail, though the system opens it to every AppContainer already | Fixed. Such a path is left as it is |
| 6 | Windows. Only the low byte of the code a program ended with was passed on, so some failures looked like success; a wait that failed was not noticed | Fixed. The whole code is passed on; a wait that failed is an error |
| 7 | macOS. All of the system's settings can be read, among them the list of processes and what they were started with | Open, and said in `macos.rs`. Needs the names a program needs, found by running |
| 8 | macOS. The volume with the users' files shows under `/System` by a second name, and might be readable by it | Guarded. That name is refused in the profile, and tried from inside an actor |
| 9 | Windows. A file with no access list at all would have been given one with a single entry, shutting everyone else out | Fixed. Refused |
| 10 | Windows. A connection to the machine itself is dropped, not refused, so a try takes its time; and "no network" rests on the firewall service running | Said in `windows.rs` |
| 11 | Windows. The AppContainer's name was made with a digest that is not the same across versions of the compiler | Fixed. Written out here. Two actors given exactly the same share a name: said |
| 12 | Windows. A pointer to the first part of a structure was passed where the system reads the whole | Fixed |
| 13 | What the launcher ends with when the system refuses, on macOS and on Windows, was not what its description said | Described as it is |
| 14 | macOS. A program may not be able to ask which directory it is in | Said in `macos.rs`; not tried |
| 15 | Documents that still said Linux only, or said more than was true | Corrected |

Checked and found right by reading: every declaration of a Windows call,
the library it comes from, the layout of every structure, the constants,
what is freed and by whom; the form of every line of the profile and how a
path is written into it.

Could not be told without running: whether Windows starts a process in an
AppContainer no profile was registered for; whether paths with the long
prefix are taken where they are passed; findings 3, 7 and 8.

## What the first runs in CI showed

On macOS the tests passed as written: a program starts under the profile,
and everything tried from inside an actor that should be refused was,
the users' volume by its second name among them (finding 8).

On Windows three things were found by running, none by reading:

- the system starts no process in an AppContainer it has not been told
  of: working the name out is not enough. The AppContainer is registered;
- it makes no such process unless `LOCALAPPDATA` is in the environment of
  the process that starts it, and says only that a variable is missing.
  The kernel now passes that one on, and the launcher says which it is;
- the checks of the macOS profile did not hold on Windows, where a path
  that begins with a slash is not a whole path. The profile now knows a
  whole path by its text.

With those, the tests pass on Windows: a process starts in an
AppContainer, reads and writes what it was given, and is refused the rest,
a connection to the machine itself among them.

The fixes after this review, and what was changed after the runs, have had
no independent pass.
