# 0006. A key for the journal's head file, and a profile of events

Status: accepted.

## Context

A journal keeps a head file: where it stands after its last record. A
reader holding both sees a tail that was cut off and a journal that was put
in another's place. Nothing in the head file said who wrote it, so whoever
could write both files could make them agree.

What an event's body says was this project's own, and nothing in a record
said which form of it the record was written in. Whoever reads a journal a
year on would have to know which version of the program wrote it.

## Decision

### The key

- A run may name a key (`journal_key`): a file of 64 hexadecimal digits.
  Every mark in the head file then carries which key made it and the
  HMAC-SHA-256 of the mark under it, besides the check that says the mark
  was written whole.
- With a key named, a head file is gone by only if every whole mark in it
  is that key's: by the run that continues the journal, and by whoever
  checks it with the key. A journal is kept with a key from its first
  record or not at all, and a head file whose marks are a key's is not
  continued, and no torn tail is set aside by it, without that key.
- The key makes marks, not records, and a record is written before its
  mark. So with a key, a record that lies after the newest mark is not
  taken for the journal's: nobody was told that it was written, and
  anyone who can write the journal could have put it there. The journal
  is not continued and not passed until that record is set aside, with
  the key, as a torn tail is. Without a key such a record is taken up by
  the next opening, as before.
- With a key, a place of the head file that holds nothing is not taken
  for one that was emptied on purpose, since anyone can empty a place.
  Where a place is to hold no mark, the key's holder writes there that it
  is void, after which mark and with that mark's hashes, so that it says
  nothing in another journal's head file.
- The mark in the other place counts only if it is the mark before the
  newest one, of the same journal. With a key a head file is begun once
  the journal's first record is written: a mark for no records would be
  the same for every journal of that key.
- Reading a journal back without the key is refused when its marks say a
  key made them, unless that is asked for in so many words; it is then said
  that the marks were not checked.
- The key is one more thing no actor is given: a run that gives an actor a
  path that takes it in is refused. Where the system has a way to say so, a
  key that others than its owner can read is not taken.
- HMAC is written out over the SHA-256 the kernel already has, and held
  against the vectors of RFC 4231, so that the kernel takes on no further
  code from outside. The kernel does not make keys: it has no source of
  randomness fit for one. `pscript key` makes one, and `pscript init` makes
  one for every run it makes ready.
- For the first release the key is a file. A key held by the machine's own
  hardware is for the release after it.

### The profile

- The events are set down in `profile/pscript-events.json`: which there
  are, the fields of each and what each field holds, and the sets of values
  that are closed. The file has a version.
- Every event a run writes names the profile and version it was written
  under, in its body.
- The file is built into the kernel. A journal read back is held against
  it: an event that names this profile and does not say what it says is
  told, and the journal does not pass. Events that name another version
  are counted and not judged.
- The reference's events are held against the same file by a second
  reading of it, written apart from the first, over the shared vectors;
  the file may say nothing that no vector shows.
- An event's body is read against the profile only as a run writes one:
  every name once, in order, nothing between. A journal with an event
  that names no profile is not passed either: a run did not write it.
- Until the first release the version is 0 and the file may change. At the
  release it becomes 1 and is fixed: a change after that is a new version.

## What follows

- Someone who can write the journal and its head file and cannot read the
  key can no longer make a changed journal pass, where the reader has the
  key: not by changing a record, the last one included, nor by adding one,
  nor by cutting the last one off.
- Someone who can write the head file can still spoil its newest mark.
  The journal's last record is then one that no mark stands for: the
  journal is not passed and not continued until its operator sets that
  record aside, where it is kept. It is not changed, and not lost without
  anyone doing so by hand.
- After a loss of power between a record and its mark, a run kept with a
  key does not begin again until the record is set aside by hand. Without
  a key it begins.
- With both files removed, a run begins a new journal with the key, and
  nothing says that there was one before.
- A loss of power between a journal's first record and the making of its
  head file leaves a journal that is given a head file by hand, with the
  key.
- A key is for one journal. Another journal kept with the same key, put
  in this one's place with its head file, is the key's own as well.
- The key is one secret for writing and for checking: whoever is given it
  to check a journal could have written the journal's marks. A check that
  needs no secret takes a signature, and a key that is not a file.
- Both files put back together to an earlier state of theirs still agree,
  and the marks are the key's own. That takes a witness outside the
  machine, or a counter that cannot be turned back.
- A key that is lost leaves a journal that cannot be continued, and that
  can be read back only as one whose marks were not checked.
- A process that is not confined, or that runs as the user who owns the
  key, can read the key. On Windows nothing is asked of who may read the
  key's file.
- A head file made before this is not read: its form changed, and nothing
  had been released.
- Holding events against the profile costs reading each event's body when
  a journal is read back; the body of an event longer than 16 MiB is not
  read against it and is told as not following.
