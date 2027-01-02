# Palimpsests Scriptor

A kernel for running several AI models together under control.

Models of different kinds — language, perception, fast decision loops — run as
separate actors. They never talk to each other directly: every message, every
change to shared memory, every tool call and every stop goes through one small
kernel, which checks it against a policy and records it before it takes effect.

**Status: pre-alpha.** A run goes from a policy to a journal with actors as
processes of their own. An actor can be a language model that asks the
kernel before every token and writes its messages under a grammar; it has
been run here only with a model that has no weights, not with a real one.
The Rust kernel can write its journal as a PALA-1 chain, which
shows a change to what the file holds, and keeps the chain's head in a file
of its own, which shows a tail cut off between records or another journal
put in its place. Neither is encrypted, signed or witnessed: someone who
can write both files can make them agree.

## What is here

The kernel exists twice, on purpose.

| Where | What it is |
|---|---|
| `kernel/` | The kernel, in Rust (`pscript-kernel`). `unsafe` is forbidden. This is the one that will run |
| `confine/` | Confinement of an actor's process by the operating system (`pscript-confine`), on Linux, macOS and Windows. The one place with `unsafe`: the calls into the system, in one file each for Linux and Windows |
| `gui/` | A window beside the kernel: makes a run from a profile, begins it, shows what it prints, asks it to end. It runs `pscript` and `pscript-run` and writes the two files a run looks for; it is no part of the kernel. Built by CI, not yet opened by anyone (`gui/README.md`) |
| `src/palimpsests_script/` | The reference kernel, in Python. The rules as they are quickest to read and to change |
| `vectors/` | Scripts of kernel calls with what the reference did; made by `tools/gen_vectors.py`, pinned by a manifest. The Rust kernel must write the same journal |
| `tools/` | `gen_vectors.py` writes the vectors; `fuzz_kernels.py` runs random scripts through both kernels; `faults.py` checks that the tests catch a wrong kernel |

Why two, and how they are kept the same: [docs/adr/0002](docs/adr/0002-kernel-in-rust.md).
Why confinement is a crate of its own: [docs/adr/0003](docs/adr/0003-confinement-in-its-own-crate.md).

Both have the same parts:

| Part | What it does |
|---|---|
| `kernel` | The single point of passage. Checks, records, then delivers |
| `policy` | Topology and stops as data: who may message whom, write where, call what, ask to stop whom |
| `policy.check` | Checks a policy before a run; a policy with findings does not start. Among them: a loop of messages, or one through the board, with no budget on any pass in it |
| `watchdog` | The full manual stop: always available, latching, independent of the journal |
| `journal` | The seam every decision is written through before it takes effect |
| `wire`, `broker` (Rust only) | Actors as processes of their own: requests as frames on a pipe, answered as the actor the pipe belongs to |
| `watch` (Rust only) | The watchdog as a process of its own: the full stop made without the kernel, by a `stop` file, when the kernel goes silent or is gone |
| `pala` (Rust only) | A journal that writes PALA-1 records to a file, and reads one back to check it |
| `bodies` (Rust only) | What the journal names by its digest, kept beside it one file each, named by the digest |
| `kernel/things` | Things: bytes the kernel knows by their digest. Who may have one kept, who holds it, and that a message names only things its sender holds |
| `kernel/files` | Files: what may come into a run as a file and to whom, and who may have a thing written out as one |
| `store` (Rust only) | Where things are: a store no actor is given, for each actor a directory it reads and one it writes, and the two a person uses, `in` and `out` |
| `intake` (Rust only) | Files put in for a run, taken in once they stand still; and the converters of a run, each a confined program that makes of a file something an actor can read, before it comes in |
| `telling`, `library` (Rust only) | A journal told as text, for the program `pscript-journal-text`: the first converter. A journal of a run, or one as the Palimpsests library writes it, whose records are read by the names of the library's profile for inference |
| `head` (Rust only) | The journal's head kept in a file of its own, written after every record |
| `key` (Rust only) | The key a head file's marks are made with, so that a head file written without it is refused |
| `profile` (Rust only) | The profile of events, with its version: what each event says, built in from `profile/pscript-events.json`, and a journal read back held against it |
| `pscript-confine` (Rust only) | What the operating system leaves an actor's process with: the files it was given, no sockets, no reaching other processes |
| `run` (Rust only) | One run from beginning to end, as the program `pscript-run`: policy, actors as processes, journal in a file, watchdog |
| `language` (Python only) | An actor that is a language model: it asks before every token, writes under the grammar of the message it sends, and chooses tokens by a rule with no chance in it |
| `profiles`, `starter` (Python only) | Policies to begin from, each with its actors (`pair`, `pipeline`, `hierarchy`, `investigation`, which is given a journal to read, `documents`, which is given a document, `pictures`, which is given a picture, and `sound`, which is given a recording), and `pscript init`, which makes a run ready from one |
| `model` | Actor manifests, typed messages, schemas |
| `script` | Runs a script of calls and reports outcomes, journal and final states |

## Rules the kernel keeps

1. Actors have no direct channels. Each is a process of its own, and the
   kernel knows who is calling by whose pipe the call came in on.
2. The record comes before the effect. If the journal cannot be written, the
   kernel puts every actor in its safe state and stops serving. The journal
   holds digests; what they are digests of (a message's body, a patch to the
   board, a tool's arguments and result) is kept beside it before the record
   is written, and what cannot be kept is not recorded: that is the journal
   failing. What is kept can be removed and the journal still holds. A run's
   last record says how it ended; a run without one was cut off.
3. Whatever the policy does not allow is denied, and the denial is recorded.
   An actor that is not running has its first call recorded and its repeats
   not, so that a stopped actor cannot fill the journal.
4. Only the kernel stops actors (a process that ends by itself is recorded
   as an exit, and its actor is held stopped for the rest of the run). An actor can ask; the kernel decides, and a
   refusal is recorded too. Stops only escalate: a weaker one never loosens a
   stronger one.
5. A human can always stop everything. No policy can switch that off, and a
   full stop ends the run. With the watchdog process the stop needs no
   kernel: a file named `stop` in the run's directory stops every actor's
   process and keeps a new run from beginning until it is removed. A kernel
   that goes silent is stopped the same way, and a kernel that loses its
   watchdog stops everything itself. No actor's program runs that the
   watchdog does not hold, and none runs without a kernel. A full stop
   spares the fallback and operator actors; the run then ends them too, so
   that after a full stop no actor's process is left.
6. Data that came from outside keeps a label, and the label follows it through
   messages, the shared board and tool results. An actor holding such data
   cannot call tools, have others stopped, or raise a signal that stops anyone.
7. Data crosses the kernel by value. What a receiver gets is a copy the sender
   can no longer change.
8. There are no models in the kernel, the watchdog or a fallback actor.
   A model is an actor, and asks the kernel before each step of its work
   (for a language model, each pass over the model: a token written, or a
   stretch read, of 8 tokens unless it is told otherwise): if it asks, a pause reaches it between two, and a policy
   can bound how many it takes.
9. The kernel is deterministic: the same calls at the same times give the same
   journal, in either kernel. Numbers in data are 64-bit integers, so that a
   digest is the same in every language.

## What it does not do yet

- Things are kept and handed over, and files come in and go out.
  Journals, documents, spreadsheets, pictures and recordings are made
  into what an actor can read on their way in; there is no program here
  that does it for film, and nothing for what comes as a stream.
  What a file is taken for goes by the end of its name.
  `--kept` does not look at the store. On Windows and macOS a run with
  things has only been carried out by CI.

- One model with learned weights has been run under it, on one machine,
  on Linux: 1.5 billion weights, four short messages, confined and not,
  stopped and paused (`docs/measured/0002-a-run-with-a-learned-model.md`).
  What it wrote was to the point and was cut at the length allowed; a
  number it was asked to give about its own work was wrong. Nothing
  longer, no other model and no task with a use have been tried. Before
  that the language actor was run on model files with weights drawn at
  random, to time it: on two processors a stop waited at most 0.64 s to
  be heard by an actor on a network of 1.1 billion weights
  (`docs/measured/0001-a-pause-and-a-model.md`).
- On Windows nothing has been run by hand: what is known of it is what CI
  runs. A machine with Smart App Control on does not let the compiler or
  the model's library start.
- A language actor that asks before every pass is paused between two. A
  paused one waits for a set time and then ends: nothing in `pscript-run`
  lifts a pause yet. One
  that did not ask would not be: asking is the actor's part. What does not
  depend on the actor is the rest: a paused actor's other calls are
  refused, a stopped actor's process is ended, and the process is confined.
- Each language actor is a process with a model of its own; two on one
  file of weights share the file and nothing else. Each reply is written
  from what the actor was told to be and the message it answers.
- A model writes only messages whose fields are text, whole numbers and
  true-or-false, and text with no quote, backslash or line break in it.
  A message too long for its context gets no reply; the actor then ends
  with a failure when its work is done.
- What model an actor was, and how it chose its tokens, can be printed and
  kept beside the journal; it is not on the journal.
- What confinement of an actor's process gives differs by system. On
  Linux (kernel 6.2 or later, with Landlock on) it can open the system's
  programs, its own program and what it was given to read, and write only
  what it was given to write; it can make no socket; it cannot change the
  mode, owner or times of a file by its name; and it cannot signal, trace,
  limit or reschedule another process. On a kernel older than 6.12 it can
  still send signals to processes of its user, and the run says so.
- On macOS an actor's program is started through the system's own sandbox
  with a profile that refuses everything not named: the same files, no
  network, no signals to processes outside. It rests on `sandbox-exec`,
  which its maker marks as deprecated; it is tried only by the tests in
  CI, whose machine for macOS is not always to be had.
- On Windows an actor's program runs in an AppContainer: it reads what the
  system opens to every such process and the paths it was given, writes
  the paths given to write, has no network, and cannot open another
  process. To give it a path, an entry for it is added to that path's
  access list; that, and the AppContainer's registration with the system,
  stay after the run. It is tried only by the tests in CI.
- Confinement is not complete and does not claim to be. It is not a limit
  on memory, processor time or the number of processes. A confined process
  can still see that a file is there and how big it is without opening it,
  run code it brought with it, and read every program installed on the
  machine. Part of it rests on a list of refused system calls, which a new
  kernel can outgrow. What is and is not confined is set out in
  `confine/src/lib.rs`. How a run was confined is said when it begins but
  is not on the journal.
- An unconfined actor can make the `stop` file (which only stops) and
  remove it where it can write to that directory. An actor that is not
  confined, or is confined on macOS, can leave behind what it started in a
  session of its own; confined on Linux it cannot make one. Ending a process needs a
  process to be started.
- When an actor's process ends by itself the exit is recorded and the actor
  is held stopped. If it was a fallback actor, and an actor that a stop
  reaches was still there, everything is stopped: a full stop, made by the
  kernel. So a fallback's program has to outlast the actors: one that ends
  in the same moment as the last of them may be seen to end first, and
  that is a full stop. Nothing else follows from an exit.
  Where the system does not show that a process has ended (anything but
  Linux), an exit is seen only when the actor's pipes close.
- The report of a stop the watchdog made while the kernel was down stays a
  file beside the `stop` file; the next run does not put it on the journal.
- What is kept beside the journal is kept as it was said: not encrypted,
  readable by whoever can read the directory, and removed by removing the
  file. Nothing says in the journal that something was removed, or who
  removed it. A run that is told to keep nothing (`bodies = false`) leaves
  a journal of digests that nothing can be read back from.
- The journal's head file has no witness outside the machine. Without a
  key, someone able to write both files can make them agree. With one
  (`journal_key`), they cannot unless they can read the key: the key is a
  file, one secret for writing and for checking, readable by whatever runs
  as its owner and is not confined. Both files put back together to an
  earlier state agree either way. Someone who can write the head file
  can spoil its newest mark: the last record is then set aside by hand
  before the journal goes on, and is kept. After a loss of power between
  a record and its mark, a run kept with a key waits for that too. A key
  that is lost leaves a journal that cannot be continued; two journals
  kept with one key can be put in each other's place. Writing the head file costs a second write to disk
  for every record.
- The profile of events a run writes under is version 2, which is being
  worked on and is not fixed until the next release: until then its
  events name it `pscript-events/2-dev`. Version 1, fixed
  with release 0.1.0, is kept as it was, and a journal whose events name
  it is held against it. Events of a version this program does not have,
  those written before the first release among them, are counted and not
  judged.
- While a run goes on, an operator can stop everything (the `stop` file),
  ask the run to end in order (the `end` file), let go on every actor that
  is paused (the `resume` file) and answer what is held, and nothing
  else: no stopping or resuming of one actor alone, no
  repair of the journal. A run whose journal fails is ended. A run that
  did not end in order (the journal failed, its program was ended, the
  machine lost power) leaves the file `running`, and no run begins there
  until someone removes it. A run has no limit of time.
- A journal read without its head file, a last record that was changed in
  two places at once can pass for one cut short.
- The profiles are three, and their actors do what a language actor can
  do today: send messages, to one actor or to several in turn. None uses
  the board, tools or requests to stop, and none has a human in it.
- A run can be begun as the machine starts where systemd is (`pscript
  unit`) and on Windows (`pscript task`; see `docs/INSTALL.md`). The unit
  has not been run under systemd itself, and the Windows tasks have only
  been taken by the Task Scheduler as written, not carried out by it.
  There is nothing for macOS.

## Try it

```
pip install -e ".[dev]"
pscript demo
```

The demo runs three stub actors and prints the journal: an exchange, a tool
call that labels the actor who made it, two denials, a stop request the kernel
refuses and one it honours.

```
pscript check policy.toml planner.toml worker.toml reader.toml
```

checks a policy against actor manifests and lists what is wrong with it.

A run made ready from a profile, which is a policy to begin from with the
actors it is for: `pair` (an author and a checker), `pipeline` (an author,
an editor and a checker in a line), `hierarchy` (a lead and two workers
who cannot reach each other) or `investigation` (an analyst that is given
the journal of an earlier run as text and writes what it finds, and a
reviewer of the finding; it needs `pscript-journal-text` beside
`pscript-run` or where programs are found) or `documents` (a reader that
is given a Word document, a PDF or a text file as text and writes what it
says, and a checker; a PDF needs `pip install ".[pdf]"`) or `pictures`
(an eye that is given a picture's pixels and says what is in it, and a
writer of a caption; it needs `pip install ".[image]"`, and a model that
takes pictures is named with `--vision-model` and `--mmproj`) or `sound`
(an ear that is given a recording's samples and writes down what is
said in it, and a writer of a few lines; it needs
`pip install ".[sound]"`, and a model that writes down speech is named
with `--speech-model`).
Named with no profile, it asks which:

```
cargo build --release --bins --manifest-path kernel/Cargo.toml
pscript init my-run --profile pair --start --program kernel/target/release/pscript-run
```

It makes `my-run/` with the policy, each actor's manifest and what each is
told to be, the run's file and the table packed from it, and begins it.
As it comes the actors are a model with no weights; `--model file.gguf`
makes every actor that model (needs `pip install ".[native]"`). The files
are there to be read and changed.

A whole run, with two stand-in actors as processes, a journal in a file and
the watchdog (needs Rust, and `python3` for the stand-ins):

```
cargo build --release --bins --manifest-path kernel/Cargo.toml
cd examples/hello
pscript pack run.toml -o run.json
../../kernel/target/release/pscript-run run.json
../../kernel/target/release/pscript-run --verify journal.pala
```

`run.toml` names the policy, the actors and their programs, the journal and
the watchdog's directory; `pscript pack` checks it and writes the one table
the Rust program takes, beside `run.toml`. The run shows each event as it is
recorded, and ends when the actors' processes have: with 0 if all went well,
5 if a process ended by itself with a failure, 3 after a full stop, 4 if the
journal could not be written. To stop everything while it runs, make a file
named `stop` in `examples/hello/watch/`; no run starts there again until
that file is removed.

Two actors that are language models, each asking the kernel before every
pass over its model and writing its messages under a grammar:

```
cd examples/language
pscript pack run.toml --reads "$VIRTUAL_ENV" -o run.json
../../kernel/target/release/pscript-run run.json
```

This is for the package installed into a virtual environment with
`pip install .`. Installed for development (`pip install -e .`), the code is
read from this directory and not from the environment: add
`--reads ../../src`. A Python that is not under the system's own
directories has to be named with `--reads` as well.

As it stands the model is one with no weights, which writes words by a
fixed rule: the run needs nothing but Python and is the same everywhere.
`--reads` names what every actor may read besides its own files: here,
where this Python environment is, since the actors are confined and are
made of a package installed there. For a model in a GGUF file, install
`palimpsests-script[native]`, and in an actor's description write
`"backend": {"kind": "llamacpp", "model": "model.gguf"}` and name the file
in its `reads`. Or, with one command, on any model in a file:

```
pip install ".[native]"
python tools/model_run.py /path/to/model.gguf
```

It makes the run in a directory of its own, starts it, and prints what
went through the kernel and how long each actor's passes over the model
took; `--pause-at 20` pauses the worker in the middle of its work, and
`--stop-after 10` makes the `stop` file while the models are at it. An
actor whose description names a `report` leaves a file saying how it
ended and why: nothing an actor prints reaches whoever runs it.
`tools/make_gguf.py` makes a model file of a given shape with weights
drawn at random, for trying this without a model. `policy.toml` there bounds
how many passes over its model the worker may make in a minute: over that,
it is paused between two. It then waits for the time its description sets
(`wait_s`, which also has to cover another actor loading its model) and
ends.

`pscript-language-actor --describe planner.json` prints what an actor made
from a description is: its model (by the digest of its file), how tokens
are chosen, and what it sends.

The run keeps `journal.pala.head` beside the journal: where the journal
stands after its last record. `--verify` reads both, and a journal that is
not what its head file says is not continued by the next run. Kept on
another disk (`journal_head` in `run.toml`), it is harder to change together
with the journal; it is then named after the journal on the command line.
Without its head file a journal is neither passed nor continued; `--no-head`
in its place reads the journal alone and says what that cannot show.

With `journal_key` in `run.toml`, the file of a key, the head file's marks
are made with that key, and a journal whose head file was written without
it is not passed and not continued. `pscript key keys/journal.key` makes a
key; `pscript init` makes one with the run. The journal is then read back
with `pscript-run --key keys/journal.key --verify journal.pala`. Keep the
key where no actor is given anything, and keep it: without it the journal
is not continued, and is read back only as one whose marks were not
checked (`--no-key`). A record that the key never marked, which a loss of
power between a record and its mark leaves, is not the journal's: the run
does not begin until `pscript-run --key keys/journal.key --set-aside
journal.pala` has set it aside.

`--verify` also holds every event against the profile of events it names
(`profile/pscript-events.json`, or `profile/pscript-events-1.json` for
version 1), and does not pass a journal with an event
that does not follow it.

## Develop

The reference kernel:

```
ruff check . && ruff format --check .
pytest --cov
bandit -q -c pyproject.toml -r src
```

The Rust kernel:

```
python tools/gen_vectors.py --files
cd kernel
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test
```

The two against each other:

```
python tools/gen_vectors.py --check
cargo build --release --features harness --manifest-path kernel/Cargo.toml
python tools/fuzz_kernels.py --count 3000 --seed 1
```

And the tests against themselves — 217 deliberate faults put into the Rust
kernel one at a time, each of which the tests must catch:

```
python tools/faults.py
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for how changes are made and reviewed.

## Related

Palimpsests Scriptor belongs to the same family as
[Palimpsests](https://github.com/Assault-Consulting/Palimpsests), whose PALA-1
audit format the production journal will write.

## Licence

Apache License, Version 2.0: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
Outside contributions are taken under the same licence and the Developer
Certificate of Origin: see [CONTRIBUTING.md](CONTRIBUTING.md).

---

Prepared using an AI assistant.
