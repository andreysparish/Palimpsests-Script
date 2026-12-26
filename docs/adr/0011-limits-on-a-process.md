# 0011. Limits on a process

Status: accepted, 26 December 2026. The first step: each process, on
Linux and macOS.

## What was wanted

Confinement says what a process can reach. Nothing said how much of the
machine it can take: a converter given a file made for it took more than
a gigabyte of memory from a few megabytes (`reviews/0031`), and a model
that goes wrong can take everything. Pictures, sound and spreadsheets
unpack to far more than they are, and wait for this.

## What was decided

- A process is held to limits by the program that starts it
  (`pscript-launch --limit <name>=<number>`), before the actor's or the
  converter's program begins in it and before it is confined. The limits
  hold for that program and for every process it starts, and a process
  cannot raise them again, unless it has the privilege to raise limits:
  a run begun by the system's administrator has it, and limits are for a
  run begun as an ordinary user. They are apart from confinement
  (`pscript_confine::limits`): a run that is not confined can still be
  limited.
- Three things are limited, with what every Unix has for it
  (`setrlimit`): memory, as address space; seconds on a processor; how
  long a file a process writes can be. With any of them, a failed
  process writes no image of its memory as a file (where the system
  hands such images to a program of its own, that program decides).
  All of it on 64-bit systems.
- An actor is held to what its run says (`limits` in `run.toml`), and to
  nothing if it says nothing: how much a model needs, its weights mapped
  into memory among it, is its run's to know.
- A converter is held to limits whatever its run says: 1024 MiB of
  memory; files of 64 MiB, or as long as its rule lets it make if that
  is more; and four times as many seconds on a processor as it is given
  to end in, since the seconds of all its threads are counted together.
  It is given a file from outside, and that is where a file made to be
  costly goes. A run can say other numbers for a converter, as large as
  it likes, and cannot say that there are none.
- What a run says and the system cannot hold a process to is refused
  before anything is started: whoever asks for a limit and cannot have
  it is not given a process without one. What only the unsaid limits of
  a converter ask for is left out there, and the run says who is held to
  what when it begins.
- A process that comes to a limit is ended by the system, or refused
  what it asked for; the run sees a process that ended badly, or a
  converter that failed, as it would any other.

## What this does not give

- **A limit on the whole of what a program starts.** Each limit is on
  each process. A program that starts ten has ten times the memory. How
  many processes it starts is not limited. That takes a control group on
  Linux, which a user's program is not always given, and a job object on
  Windows.
- **Windows.** Nothing is limited there yet: a run that says limits does
  not begin, and converters run without. It takes a job object, which
  also bounds the whole.
- **macOS: memory.** The system takes the number and does not hold a
  process to it; processor time and the length of a file are held.
- **Memory in use.** Address space is what a process has asked for,
  used or not, a mapped file included. A limit has to be above what the
  program maps, and a program that asks for much and uses little is
  refused all the same: some set aside more than a gigabyte before
  they begin (a Java machine does), and a converter written so needs
  its `memory_mb` said.
- **Machines.** Memory is held on x86-64 and 64-bit ARM, where the
  number the system knows it by is known here; on others it is not
  offered.
- **Time on the clock.** A process that waits uses no processor: how
  long a converter may take is `wait_ms`, and an actor is not timed.
- **The disk.** One file's length is bounded, not how many files.
