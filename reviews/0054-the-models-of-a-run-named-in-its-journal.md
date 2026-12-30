# 0054. The models' files of a run, named in its journal

What was reviewed: the change of `docs/adr/0022`: the operation
`name_model` and the event `model_named` in both kernels, the run
layer that holds each model's file to what the run's description says
of it (`kernel/src/weights.rs`, `kernel/src/run.rs`), the packer's
side (`src/palimpsests_script/weights.py`, `pscript pack`, `init`,
`check-models`), the vectors, the deliberate faults and the documents.
It changes both kernels and the profile of events, and was reviewed as
what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reviewer ran the suites, put 51 scripts of its own
through both kernels, ran the fuzzer over 400 scripts, packed runs
with hostile files and began them, and read the list of faults without
running it. The fixes were seen by their author alone, with a test for
each but one (finding 2).

What held: the two kernels gave the same outcome and the same events
for every script tried, among them `from` as nothing, a number, a
list and empty; characters outside the first plane at the bounds;
`size` as a fraction, a flag, nothing, absent and at the ends of what
a whole number holds; an actor that had exited or been killed; a full
stop; the journal out and back. The fixed profile of release 0.1.0 is
untouched, and a journal with the new event is passed by `--verify`.
In a run the files are checked before the key, the journal, the mark
of a run going and the watchdog are touched; a pipe, a device and a
directory are refused before anything is opened. An old `run.toml`
packs as it did.

## What was found, and what was done

Nothing was found that must be mended before the change could stand.
Eight things were to be mended, and were.

1. **A SHA-256 that the packer was told went into the record as if it
   had been reckoned.** `--model-digest` is taken at its word, and
   under the quick check nothing reads the file. That is the purpose
   of the option; it was not said. The decision record, the install
   guide and the event's description in the profile now say it. A
   mark in the event of which of the two it was is a change to the
   event and is in `DEFERRED.md`.
2. **A run stopped in full between its beginning and the naming of
   its models ended without `run_ended`**, and was reported as not
   begun. It now ends as a run stopped in full does. The moment is
   too short to be made in a test, and there is none: this is from
   reading.
3. **`pscript check-models` waited for ever on a pipe** named as a
   model, and fell over with a trace on a name with a NUL in it, on
   an actor said amiss, and on a file nested too deep. Each is now
   refused or told.
4. **The file beside a model that says where it came from** could end
   packing with a trace (nested too deep), and an address with a name
   and password, or with a token after `?`, went into the record as
   it stood. It is now read only if it is a file; the address is
   recorded without what follows `?` or `#`, and not at all with a
   name or a password in it.
5. **A file that several actors work from was read whole once for
   each.** Once, now.
6. **A link's own name was lost**: a run made of a link names the
   file it leads to. That is kept, and said; where the file came from
   is looked for beside the link too.
7. **A test waited 20 ms for a file's date to change**, which a file
   system that keeps dates by the second does not do. The date is set.
8. **The documents said more than the change does** in three places
   ("does not begin with another in its place", with the quick check
   as it is; the reason given for the change; a heading). Reworded.

Smaller things done: `check_models` is looked at before any file is
read; a `--model-digest` that names no file of the run is said; the
kernels' bounds and the packer's are held together by a test; twelve
more calls in the vectors (`from` and `size` of other kinds,
characters outside the first plane, texts past the bound on any
operator's text); a fault for an actor that is not there; a line of
code that could not be reached is gone; what a refusal says to do no
longer sends one to pack again a file that changed unasked.

## The deliberate faults

59 faults of the Rust side (`tools/faults_weights.py`): the first
run of 60 left three uncaught. One had matched a line of a test and
not of the code, and is caught as it is now aimed. Two changed
nothing that can be seen (a check that the bounds after it make
again; a path that is whole joined to another, which is the path) and
are out of the list. The packer's side has tests and no faults.

## What is left

In `DEFERRED.md`: the mark of a SHA-256 reckoned or told; a warning
when a confined actor's model is not among what it may read; a test
in which a run the packer made is begun by the Rust kernel (done by
hand, on Linux); faults for the packer. Not looked at by anyone:
Windows, macOS, network shares, files of several gigabytes. The
kernel takes as a model's name what no file can be called (a line
break, a `/`): the run layer gives it none such, and a path with a
line break in it is printed as it is, as other paths are.
