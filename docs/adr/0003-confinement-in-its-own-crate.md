# 0003. An actor's process is confined by a crate of its own, with `unsafe` in one file

Status: accepted.

## Context

The kernel decides what an actor may do through its pipe. An actor is also a
process, and a process can open files, reach the network and look at other
processes without asking the kernel anything. Until that is closed, the rules
the kernel keeps hold only for an actor that keeps to its pipe.

Closing it means asking the operating system, and on Linux that is done by
system calls the standard library does not offer. Rust reaches them only
through `unsafe`. 0002 forbids `unsafe` in the kernel's crate.

## Decision

- Confinement is a crate of its own, `confine/` (`pscript-confine`). The
  kernel's crate depends on it and still forbids `unsafe`.
- In `confine/`, `unsafe` is denied everywhere but in the file that holds
  the system calls and nothing else: `src/linux/sys.rs`, and its like for
  Windows. Each passes the system numbers, or a structure that lives for
  the length of the call, or a place for one value to be written to; none
  keeps a pointer.
- The crate has no dependencies. The calls are few, their numbers and
  structures are fixed by the kernel's interface, and a filter written out in
  full can be read and tested as data.
- On Linux a process confines itself: the launcher, after it was told to
  start and before the actor's program takes its place. What is put on cannot be taken
  off, and holds for everything the program starts.
- On Linux:
  - Landlock for files: the system's program directories to read and run,
    the actor's program, the paths its description gives it to read, and
    those it gives it to read and write. Where the kernel has them, also no
    TCP, no signals to processes outside, no abstract local sockets to
    them;
  - a seccomp filter, on which these rest alone: no socket can be made, and
    of pairs only those whose ends are joined for good; the mode, owner,
    times and attributes of a file cannot be changed by its name; another
    process cannot be limited, rescheduled, traced or written to; no
    process in namespaces of its own; no memory or queues shared by name;
    no change to what the file system looks like. A call made for another
    machine ends the process;
  - no new privileges.
- On macOS the actor's program is started through `/usr/bin/sandbox-exec`
  with a profile that refuses everything and allows by name: the same
  files, starting processes, signals among the confined. No system call is
  made from the crate there, so no `unsafe`. The profile is plain text,
  made and tested on any system.
- On Windows the launcher makes the actor's process in an AppContainer and
  waits for it. The AppContainer is registered with the system first: it
  starts no process in one it does not know. It is allowed what is opened
  to its name, so
  the paths given are opened to it by an entry in their access lists. The
  name is worked out from the paths: the same run uses the same name, and
  a name is allowed nothing that was not given with exactly these paths.
  The calls into the system are in one file, `src/windows/sys.rs`, the
  second with `unsafe`.
- Version 3 of Landlock (Linux 6.2) is required: before it a file could be
  cut short by its name. A system without it is one where nothing is
  applied and a run that wants confinement does not begin.
- A path is given to a process as it really is, whole and with no links in
  it, and the process checks that what it opened is what was named: a path
  that came to lead elsewhere between the reading of the run and the start
  of the process gives nothing, and the program does not begin.
- A run on Linux, macOS or Windows confines unless its description says `"confine": "none"`.
  Elsewhere a run goes unconfined unless it says `"confine": "required"`,
  and then does not begin. What is in effect is said when the run begins.
- A path given to an actor may not take in the journal or its head file
  under any of their names, nor touch the watchdog's directory; one given
  to write may not take in a program of the run.

## What this does not give

- A list of refused system calls is never complete, and a newer kernel can
  bring a call that is not on it. For files that are opened it is a second
  line behind Landlock; for what is listed above as resting on it alone it
  is the only line.
- A program that sets the scheduling or the processors of its own threads
  by their ids, or the mode or times of its own files by their names, is
  refused that: the filter cannot tell its own from others'.
- A confined process can run code that is not in a file it was given, see
  that a file is there without opening it, and read whatever is installed
  under the system's program directories.
- A path given to two actors is a way between them that the kernel does not
  see.
- Memory, processor time and the number of processes are not limited.
- What a process may learn of a file without opening it is not confined.
- On a kernel older than 6.12 signals to other processes of the same user
  are not stopped; the run says so when it begins.
- On Windows the entries added to access lists and the AppContainer's
  registration stay after the run, and a batch file is not started
  confined. The system makes no such process unless `LOCALAPPDATA` is in
  the environment of the one that starts it, so the kernel passes that one
  variable on.
- The parts for macOS and Windows are run only by the tests in CI, and the
  machine for macOS there is not always to be had.
- On macOS it rests on a program its maker marks as deprecated. If it is
  taken away, a run that wants confinement there does not begin.
- How a run was confined is said to the operator and is not on the journal.

## Consequences

- There is `unsafe` in the project, in one file that is on the list of paths every change to which is reviewed.
- An actor's program kept outside the system's directories needs what it is
  made of named in `"reads"`.
- A new way around, found later, is closed by a line in a list, with a test
  from inside an actor.
