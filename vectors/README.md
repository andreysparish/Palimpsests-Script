# Vectors

The `kernel-*.json` files are what a kernel in any language is held to. They
are made from the reference kernel and are not kept in the repository:

```
python tools/gen_vectors.py --files
```

`MANIFEST.sha256` is kept. It pins what the files must be, byte for byte, so a
change in what the reference kernel does shows up as a changed manifest and
cannot slip in unseen. `python tools/gen_vectors.py` writes the files and, if
they changed, the manifest.

## A script

```
{"name": "...", "policy": {...}, "actors": [{...}], "ops": [{"t": 0, "op": "start"}, ...]}
```

- `policy` and `actors` are what `parse_policy` and `parse_manifest` take.
- Each call in `ops` has its time `t` in nanoseconds, a 64-bit integer. Time
  moves only between calls. A time below zero reads as zero.
- A call is written exactly as its kind is written — see `_SHAPES` in
  `src/palimpsests_script/script.py`. One that is not is answered with
  `error` and is not made.

Running a script gives:

- `outcomes`: one per call — `ok` with a value, or `denied`, `not_running`,
  `journal_unavailable`, `latched`, `policy_error`, `error`
- `events`: the journal
- `states`, `system`: where every actor and the kernel ended up
- `policy`, `findings`: the policy digest and what the pre-run check found

or `{"script": "invalid"}`, `{"policy": "invalid"}`, `{"actors": "invalid"}`.

Calls that are not kernel calls: `journal` sets whether the journal refuses
writes (`broken`), breaks on the first event of a kind (`fail_kind`), or
breaks when next asked to keep what a record names (`fail_keep`), to hand
a thing over (`fail_give`), to make a file ready to leave (`fail_leave`) or
to let it be seen (`fail_left`);
`actor_exit` tells the kernel that an actor's process has ended by itself.
`arrive`, `arrive_made` and `refuse_file` are what whoever reads files in
tells the kernel: a file as it came, a file as its converter made it, and
a file not taken for a reason the kernel does not judge.
`watchdog_stop` and `watchdog_reset` act on the watchdog from outside the
kernel.

## The files

- `kernel-scripts-NN.json`: scripts with `expect`, the whole result. They are
  spread over several files, in order, only to keep each file small.
- `kernel-checks-NN.json`: `checks`, policies and actors with the expected
  digest and findings, spread over files in the same way
- `kernel-malformed-NN.json`: `malformed`, policies that must be refused,
  spread over files in the same way
- `kernel-refused.json`: `malformed_actors`, `malformed_scripts` and
  `unreadable`, what must be refused, and `readable`, what must not be

In a script the bytes of a thing are nowhere: `put` gives the kernel a
digest, a type and a size, as whoever read the bytes would, and
`refuse_thing` is what that one says when there was nothing to read.
`arrive` is a file that came in, told the same way, and `emit` is an actor
asking for a thing to be written out as a file; the journal of a script
gives a file the name asked for, or one beside it if a file was written
under that name before.

Each item is on one line, so a change shows as changed lines.

A file of scripts holds no `-0`, no number past 1e300 either way, no NaN or
infinity, no text that is not valid Unicode, no table that gives a key twice,
and nests at most 100 levels deep. A reader refuses a file that does. A whole
number too large for 64 bits is read as a fraction.
