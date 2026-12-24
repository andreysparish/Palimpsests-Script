# 0005. What the journal names is kept beside it, and a run says that it ended

Status: accepted.

## Context

The journal records that something was said, by its digest: a message's
body, what an operator replaced it with, a patch to the board, a tool's
arguments and its result. From digests alone nothing can be read back, so a
situation cannot be looked into afterwards. The journal cannot hold what was
said either: it is written once and never changed, and what people say may
have to be removed later.

A journal also did not say that a run had ended. One that stopped after an
actor's exit looked the same whether the run had come to its end or the
machine had lost power.

After a full stop the fallback and operator actors were left running until
they ended by themselves, for a fallback that has something to hold safe.
A run of programs alone has nothing of that kind.

## Decision

- What a record names by its digest is kept outside the journal, in a
  directory beside it: one file each, named by the digest, holding the
  canonical text the digest was taken of. The SHA-256 of a file is its
  name, so a file that was changed is seen to have been.
- The kernel gives the thing to the journal to keep before it writes the
  record that names it, in both kernels. A failure to keep is taken as a
  failure to record: the actors go to their safe states and nothing is
  served. What stands under a digest already is left only if it is what
  the digest is of. So no record names something that was not kept when
  the record was written, unless the run was told to keep nothing.
- No actor is given the directory, anything in it or anything it is in,
  and it is apart from the journal, its head file and the watchdog's
  directory: a run that would have it otherwise is refused.
- Keeping is on unless a run says otherwise. A file can be removed; the
  journal still holds, and still says that something was said. That
  something was removed is not recorded.
- Whoever carries a run out tells the kernel when every actor's process
  has ended, and how the run ended. The kernel writes that as the run's
  last record, in both kernels, with who was still there and was ended
  with the run: after a full stop, those the stop spared. Nothing of the
  run is recorded after it. After a full stop it is added and the stop
  stays in effect; a stop that came through the watchdog alone is taken
  up first. With the journal out it is not written.
- After a full stop the run ends every actor's process, the fallback and
  operator actors included, and ends. The kernel's own rule is unchanged: a
  full stop spares them, and whoever holds the processes decides what
  becomes of them.

## Consequences

- Everything a record names for the first time costs two more writes to
  the disk before the record: the file, and its name in the directory.
  What is there already costs one. Not measured.
- What is kept is as readable as the directory is. It is not encrypted.
- A run in whose journal the last record is missing was cut off: by the
  machine, by its program being ended, or by its journal failing.
- A fallback actor that has to go on after a full stop, to hold something
  outside the run safe, has no place in a run as `pscript-run` carries it
  out. That waits for actors that act on something outside.
