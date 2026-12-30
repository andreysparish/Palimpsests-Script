# 0021. A model's file fetched from the network, under a policy of its own

Status: accepted, 30 December 2026. Tried against a web that answers as
a test tells it to, and by fetching one small file from a public host;
see "What is not known".

## Why

A run needs a model's file, and the file is somewhere on the network.
Until now it was brought by hand. Whoever is new to this does not know
how, and whoever keeps a machine for others wants to say from where
files may come, and to find afterwards where each came from.

Nothing in a run reaches the network, and that is not changed: a
confined actor has none, and the kernel asks for nothing.

## What is decided

- **A program apart**: `pscript fetch`, run before any run, by a
  person or by the window. Not the kernel and not an actor.
- **A policy apart**, in a file of its own, and not a part of a run's
  policy: a run's policy says what actors may do to each other, and
  this says what may be brought to the machine. With no file, or
  without `allow = true` in it, nothing is fetched. A key that is not
  known is refused, and so is `allow = true` with no host.
- **Hosts are named whole.** `hosts` are those a file may be asked of,
  `through` those a host may send the fetch on to. No patterns, no
  ports, no addresses in numbers. The address asked is held against
  `hosts`, every step after it against both lists, at most five steps, and a step to a host not named ends the
  fetch and says the host. Being sent on is weighed by this program
  and not left to the library that speaks to the host.
- **Only `https`, port 443**, with the machine's certificates. An
  address with a name or password in it is refused, and so is one
  that is not in plain letters; nothing is sent to the host but the
  request.
- **Pinned unless the policy says otherwise**: the SHA-256 is given
  beforehand and what comes is held against it. Not pinned, the file
  is taken as it comes and its SHA-256 written down, and the program
  says that it was held against nothing.
- **No larger than the policy takes** (20 GB if it does not say): by
  what the host says before anything is read, and by what comes.
  What is cut short, or is longer than the host said, is not kept;
  nor what does not begin as a model's file does (a page that asks
  for a sign-in is answered with 200 too); nor what comes slower than
  8 KiB a second over two minutes, so that a host cannot hold the
  program for ever.
- **Never in the place of another file.** It is written under a name
  of its own in the same directory and given its name when whole,
  and the file that says where it came from with it: both or
  neither. What is refused leaves nothing but a line in the log.
- **Where it came from is written beside it** (`<name>.origin.json`:
  the address asked, the hosts, the length, the SHA-256, whether it
  was pinned, when) and as a line in a log in that directory, which
  also holds what the policy, or what came, refused, and why. The
  address a host sent on to is not written, and the address asked is
  written without what follows a `?`: either can hold what lets its
  bearer in. A log that cannot be written is found before any host
  is asked.
- **A policy that is named and is not there is a mistake**, and is
  said: only naming none is a policy that allows nothing.

## What it does not do

- **The log and the origin file are not a journal.** They are not
  chained and prove nothing against whoever can write in the
  directory. The package's journal of that kind is the kernel's, in
  another language, and is not written by this program. What holds is
  the SHA-256, which anyone can reckon again.
- **A run's journal does not say which model's file an actor was.**
  It names the program and its arguments. So the line from "this
  answer" to "these weights, from there" is not drawn yet: it needs
  the kernel to read the file's SHA-256 as a run begins, which for a
  file of many gigabytes takes a while each time, and is a decision
  of its own.
- It does not look into what it fetched. A file of weights is read by
  llama.cpp or whisper.cpp in an actor's process; a run that confines
  its actors confines that. The window's catalogue looks at a file's
  beginning when the file is added to it.
- It does not sign in, and does not take up a fetch that was cut. A
  fetch that is killed leaves its half-written file, under a name
  that begins with a dot; one that is interrupted removes it and
  writes nothing in the log.
- Where a file cannot have two names (FAT, some shares), giving the
  file its name looks and then moves, and one put there between the
  two would be written over.
- It does not choose the hosts. A site's hosts for large files change
  with the site; the refusal names the host that was not allowed.

## What is not known

- No file was fetched from the site most models are on: it is not
  reached from where this was written. The steps it sends a fetch
  through were not seen.
- No file of more than a megabyte was fetched; how a fetch of an hour
  fares on a line that drops was not tried.
- Nothing was tried on Windows or macOS by hand (giving the file its
  name without writing over another is done one way where a file can
  have two names and another where it cannot).
- The window has no button for it yet.
