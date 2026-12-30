# 0022. The models' files of a run, named in its journal

Status: accepted, 30 December 2026. Both kernels write the event and the
shared vectors hold them to each other; tried in runs with stand-in
actors and in a run of two toy models. See "What is not known".

## Why

A journal said which program an actor was started as, and everything
the actor then did. It did not say which weights the actor was: the
file's path was among the program's arguments, and a path says nothing
of what is in a file. So a journal gave nothing to go on from an
answer to the model's file the actor was set to work from, and from
there to where that file came from. Whoever is asked afterwards "which
model was this" needs a place to start. (How far the record goes is
under "What it does not do".)

## What is decided

- **An event `model_named`**: the actor, the file's name (not its
  path), its SHA-256, its length, how it was held to that SHA-256 as
  the run began, and the address it was fetched from, or none. One for
  each model's file of each actor, after the actors are taken into the
  run and before anything is asked of them. Both kernels write it, and
  the profile of events (`pscript-events/2-dev`) has it.
- **The kernel is told, and does not find out.** Whoever starts the
  actors names the model (`name_model`); no actor can. The kernel holds
  what it is told to a shape (a name, a SHA-256, a length from zero up,
  one of two ways of checking) and records it. It reads no file.
- **What a file is is found when the run is packed**, once: `run.toml`
  says an actor's `models`, by their paths, and `pscript pack` reads
  each whole and writes its SHA-256, its length and when it was last
  written into `run.json`, once for each file however many actors
  work from it. A file that the packer is told about
  (`--model-digest`) is not read again if it is still as long and as
  old as it was said to be. **What the packer is told it takes at its
  word**: a SHA-256 said so, of a file that is that long and that old,
  goes into the run and, under the quick check, into the record,
  without anything having read the file. The whole check, and
  `pscript check-models`, read it.
- **As a run begins each file is held to that, before the journal is
  touched**, and the run does not begin with another in its place:
  - by its length and its date, unless the run says otherwise. It
    takes no time, and it is not proof: it shows a file that was
    replaced or written again, not one changed on purpose and given
    its old length and date back. The record says that this is what
    was done (`"checked": "size-and-date"`);
  - by reading it whole (`check_models = "sha256"`), which takes as
    long as reading the file does at every beginning, and is proof
    that the file read then had that SHA-256.
- **The quick way is what a run does unless told.** Reading several
  gigabytes at every beginning is a wait that most would turn off if
  they could not choose; a check that is honestly named in the record
  is worth more than one that is not made.
- **Where a file came from is a word**: taken from the file `pscript
  fetch` writes beside it (or beside a link that `run.toml` names
  for it; `pscript init` names the file itself), if that
  file speaks of the same SHA-256. Whoever can write beside the model
  can write it. It is recorded without what follows a `?` or a `#`,
  and not at all if it carries a name or a password: a journal is
  read by more people than may fetch the file.
- **A link is the file it leads to**, and is said by that file's path
  and name: in a store that keeps files under names made of their
  contents the record has that name.
- **`pscript check-models`** reads every model's file a run names
  whole, at any time, without beginning the run.

## What it does not do

- **It does not show that the actor read that file.** The record names
  what the run's description names. `pscript init` gives the actor's
  program the same path, and a confined actor can read no model's file
  but those it is given; a description written by hand can name one
  file and hand the program another, and an actor that is not confined
  can read what it likes.
- **A file can change after it was checked**: between the check and
  the moment the actor's program reads it, and while the run goes on.
  The quick check and the whole one both look once, as the run begins.
- **Whoever writes `run.json` can have the kernel say things of a
  file it can read**: that it is there, how long it is, and, under the
  whole check, its SHA-256 if the length was guessed. A run's
  description is written by whoever runs the kernel, here; where it
  is not, that is one more thing it can do.
- **A run stopped in full while its models are being named** ends on
  the record as a full stop, perhaps with some of its models named
  and not others.
- The kernel takes any name of 1 to 255 characters; that it is a
  file's name is the run layer's doing, not the kernel's.
- It names no model that is not a file: the toy model a run has when
  it is given none is not named.
- It does not name the program an actor is by what is in it, nor the
  libraries that read the model.
- A run that was packed before this names no models, and begins as it
  did.

## What is not known

- No run with a model of real weights was made: the files named were
  toy models of tens of megabytes. How long packing and the whole check
  take on a file of several gigabytes was not measured.
- The deliberate faults are of the Rust side. The packer and
  `check-models` (Python) are held by their tests alone.
- Whether a file's date is read alike by the packer (Python) and the
  kernel (Rust) was seen on Linux, on one file system. Where the two
  read it differently the run is refused with "written since", and
  says so at once; it was not tried on Windows or macOS, nor on a
  network share.
- The window makes runs through `pscript init` and so names the models.
  It has each file of its catalog read whole once (`pscript
  model-digest`), keeps what was found for as long as the file stays
  as long and as old, and hands it over when a run is made. So a run
  made in the window rests on that earlier reading, from one day to
  the next, where before the file was read whenever a run was made: a
  file changed on purpose and given its old length and date back is
  not found out by the window. `check_models = "sha256"` and
  `pscript check-models` read the file. No one has seen the window
  do any of it: the same steps are done without a window by the job
  `walk` of the checks (`.github/workflows/gui.yml`), with the real
  programs, on Linux.
