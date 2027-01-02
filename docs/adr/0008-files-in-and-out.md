# 0008. Files that come in and files that go out

Status: accepted.

## Context

Things (`0007-things.md`) pass between actors. A person who uses a run has
files: notes to be read, a report to take away. Until now nothing brought
a file into a run or took a thing out of one, short of an actor's program
doing it by a path it was given, which the kernel neither sees nor records.

What must stay as it is: an actor reaches nothing but through the kernel,
what the kernel let through is on the record, and an actor's process is
confined to what it was given when it began.

## Decision

### In

- A rule of the policy says what may come in as a file, and to whom:
  `[[allow.file_in]]` with `to` (one actor), `schema`, `types` and
  `max_bytes`. The schema has exactly two fields: `name`, a `str`, and
  `file`, a thing. The first rule that takes a file's kind and size is the
  one that says where it goes.
- A file that comes in is a thing held by nobody in the run, and a message
  to the actor of its rule, from `@in`: no actor has that name. The body is
  the file's name and its digest. The message is marked `untrusted:@in`,
  so the actor that takes it is marked as one that has read what came from
  outside, with all that follows from that in the policy. It is recorded
  as `thing_entered`.
- A file for an actor that is not there to take it (stopped, ended,
  holding, switched to its fallback) is refused; one for an actor that is
  paused waits for it. To the run a file's bytes are of one kind and one
  size: the same bytes coming in as another kind are refused.
- The kernel asks of a file its name, its kind and its size, then looks
  for a rule, and looks at the digest last. So whoever reads files in can
  have a file that no rule takes refused on the record without reading
  it. Whether the actor is there to take it is asked once the file was
  read.
- What is recorded as come in may still not reach its actor: if the actor
  is stopped or the run ends before the message is taken, the message is
  gone with the others that waited. The record of the file's coming in
  stands, and there is none of a delivery.

### Out

- A rule says who may have a thing written out as a file:
  `[[allow.file_out]]` with `actor`, `types` and `max_bytes`. An actor
  asks with a thing it holds and a name (`file_out`); the kernel answers
  with the name the file was written under.
- A file that is there is never written over. If the name is taken the
  file is written beside it: `report.md`, then `report.2.md`. The name
  asked for is at most 200 bytes, is one a file can have on every system
  a run is carried out on, and does not begin with a dot, a space, `-` or
  `~`: not a hidden file, not an option, not a lock file.
- The first rule that takes the actor, the kind and the size is the one;
  a thing too large for every rule of its kind is refused as too large.
- The record (`thing_left`) says who asked, the thing, the name asked for
  and the name written, and what the actor was marked with then. A thing
  that came from outside, or was made by an actor that read such a thing,
  may leave: the directory is the person's own, and the record says what
  the file was made under.
- The file is made ready first, in a place of the run's own, then
  recorded, then let be seen. If it cannot be recorded, nothing is to be
  seen. If it cannot be made ready (the thing is gone from the store, or
  the disk is full), or cannot be let be seen once it is recorded, the
  kernel takes that as a journal that cannot be written.
- `thing_left` therefore says that a thing was let out, and a run cut off
  at that instant has the record and not the file: the copy made ready is
  removed when the next run begins. Whoever reads a journal that ends
  there looks whether the file is in `out`.
- A budget can be put on `files_out`: how often an actor asks.

### Where the files are

- In the run's directory of things: `in`, where a person puts files, and
  `out`, where the run writes them. No actor is given either. A confined
  actor can still ask the system whether a name it guesses is there, as
  it can of the store (`0007-things.md`).
- A thing is made ready in `leaving`, a directory beside them that no name
  an actor asks for reaches. Making ready is the long part: it is done
  before the kernel is asked, if as things stand the thing may leave (the
  run and the actor are running, the actor holds it, the name will do and
  a rule takes it), and the kernel tells the watchdog that it is alive as
  it copies. What was made ready and then refused is removed. Letting it
  be seen is a second name for the copy and the first removed, or a move
  where files have no second names: neither takes long.
- `in` is looked at twice a second. A file is taken in once it has stood
  unchanged from one look to the next. What it is taken for goes by the end
  of its name (`.md` is `text/markdown`). Only a file is taken: not a
  link, not a directory, nothing whose name begins with a dot, nothing
  that is empty. It is read into the store as an actor's file is, at most
  as far as its rule allows, and the kernel tells the watchdog that it is
  alive as it reads. A file that is not, once read, what it was when it
  was looked at is looked at anew.
- What stands in `in` and is not a file to take (a link, a directory, a
  name that is not a file's name on every system) is said once and left.
- A file taken in is moved to `in/taken`, beside any file of its name that
  is there. One that was refused, or could not be read into the store,
  stays where it is and is not asked about again until it has changed;
  the run says so where it says what it does.
- A file in `out` is the person's: a copy of its own, read-only.
- What a run that was cut off left half made, in `leaving` or in the
  store, is removed when the next run begins.

### In the two kernels

- The rules are in both kernels and in the vectors. The directories are
  the Rust kernel's alone.
- A policy with no rule for files has the digest it had. Two events more
  are in the profile of events.

## What follows

- A run whose policy has a rule for files needs `"things"`.
- An actor that has taken a file from outside is marked. A policy that
  keeps marked actors from calling tools keeps this one from it: a program
  that turns a document into text has to stand where files come in, not
  be called by the actor that reads the result.
- Nothing here reads a file. A PDF that comes in reaches its actor as the
  bytes of a PDF.
- What a file is said to be goes by its name alone.
- A name in which a character is not seen, or turns the order of reading
  round, is not a file's name here, coming in or going out: it can look
  like another name. Nor is a device's name on Windows, with spaces after
  it or with one of the small digits `¹²³`.
- A person who puts a file in while the kernel is busy, or while the actor
  it is for is stopped, finds it not taken, or refused and left.
