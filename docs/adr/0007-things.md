# 0007. Things: bytes the kernel knows by their digest

Status: accepted.

## Context

Actors pass messages, and a message is a small table of plain data. A page
of a document, an image, a second of sound are not that: they are bytes,
often many, and an actor that is to work on them has to be handed them.

Three things must stay as they are. An actor reaches nothing but through
the kernel. What the kernel let through is on the record. And an actor's
process is confined to what it was given when it began: nothing can be
opened to it in the middle of a run.

## Decision

- A **thing** is whatever a file held when it was kept. The kernel knows it
  by the SHA-256 of its bytes, by what its keeper said it is (a media type,
  as `image/png`) and by its size. The kernel never reads a thing.
- An actor comes to **hold** a thing in two ways: by having it kept
  (`put`), which a rule of the policy must allow for that actor, that kind
  and that size (`[[allow.thing]]`: `actor`, `types`, `max_bytes`); or by
  being handed a message that names it.
- A message names a thing in a field whose type says one goes there:
  `thing`, or `thing:image/*` for things of some kinds. The value is the
  digest. A message can name only things its sender holds, of a kind the
  field takes; anything else is refused, on the record. A digest an actor
  has only read somewhere is not a thing it has.
- When a message is delivered, each thing it names is first put where the
  actor it is for can read it, then recorded (`thing_given`, which names
  the message), and then the message is recorded as delivered, once. From
  then the receiver holds the things as well. What the message is marked
  with (that it comes from outside data, say) is the receiver's before the
  first thing is: if the delivery fails halfway, the one who may have the
  bytes has their mark. A delivery that failed and is tried again records
  its things again.
- What a thing is, is what the one who holds it says. An actor that has a
  thing kept says its kind; one that is handed a thing it did not know
  holds it as the kind its sender held it as. To one actor a thing is of
  one kind and one size for the whole run, held or given up, so a message
  that was sent names, when it is delivered, what it named when it was
  sent. What one actor has kept is nothing another can find out by having
  the same bytes kept: the kernel answers as if nobody had. The kernel does
  not look whether the bytes are of the kind they are said to be.
- An actor gives a thing up with `drop`. Those who hold it besides go on
  holding it, and it stays in the store.
- A budget can be put on `things`: how often an actor asks to have one
  kept, allowed or not. The asking is counted before any file is read, so
  an actor over its budget has nothing read for it.

### Where the bytes are

- The bytes never go through an actor's channel to the kernel. A run that
  keeps things names a directory (`"things"`), and the run makes in it a
  store and, for each actor, a directory it reads (`in`) and one it writes
  (`out`). These two are all of it an actor is given; the store is given to
  none. They are known when the actor's process begins, so confinement is
  what it was. One run uses the directory at a time.
- To have a thing kept an actor writes a file into its `out` directory and
  asks by the file's name. The kernel first counts the asking and looks up
  the rule; then it reads the file into a file of its own in the store,
  measuring as it reads, at most as much as the rule allows. What is kept
  is what was read: the actor's file is not moved there, so nothing the
  actor does to it afterwards changes the thing.
- The name is one name in that directory. What stands under it is opened
  without following a link and without waiting, and must then be a file
  with no other name. That last is only as good as the moment it is looked
  at: an actor that can make a second name for a file it cannot read could,
  with luck, have that file read. It is confinement that keeps an actor
  from making one, and that is tried from inside a confined actor on each
  of the three systems.
- A thing an actor is handed is a copy made for it, in its `in` directory
  under the digest. The store's file is read whole and held against the
  digest as it is copied. Nothing an actor does to its copy reaches the
  store or another actor.
- If a thing cannot be put where its receiver reads it (it is gone from
  the store, or is no longer what its name says), it is not handed over,
  nothing is recorded of it, and the kernel takes this as it takes a
  journal that cannot be written.

### In the two kernels

- The rules (who may keep what, who holds what, what a message may name)
  are in both kernels and in the vectors. Where the bytes are is the Rust
  kernel's alone, as files and processes are.
- A policy with no rule for things has the digest it had before there were
  any, and no record a run wrote before changes. The three new events are
  in the profile of events.

## What follows

- A run with things in its policy needs `"things"`; without it the run is
  refused.
- Reading a large file into the store takes as long as it takes, and the
  kernel answers nobody else meanwhile. It tells the watchdog that it is
  alive as it reads. A full stop is still the watchdog's to make, whatever
  the kernel is doing.
- What is in the store stays when a run ends, and when everyone has given
  it up. Removing it is for whoever keeps the machine; the journal goes on
  naming it by its digest.
- Unconfined, an actor can change the store's file, as it can do anything
  else its user can. This is seen when the thing is next handed over,
  since the file is read whole then, and stops the run.
- A confined actor cannot read the store or another actor's directories,
  and can still ask the system about a name in them: it can find out that
  a file of some name and size is there, and so that a thing whose digest
  it knows has been kept or handed to another. It can name in a message
  only what it holds.
- Each actor a thing is handed to has a copy of it: a large thing handed
  to many takes that much room and that much time.
- Nothing here reads a document, an image or sound. Programs that turn one
  kind of thing into another, a directory a person puts files into, labels
  on things, and things that come as a stream are not part of this.
