# A run that asks before it writes out

A run made from a profile writes what its models say into `things/out`
as soon as they have said it. A run can be made to ask first: every
file an actor would write out then waits for a person, who reads it
and lets it through or does not.

```
pscript init desk --profile documents --files 200 --ask-before-out
pscript-run desk/run.json
```

In the window it is a switch where a session is made, "Ask me before a
file is written out", off until it is turned on.

## What it does

- Every rule of the profile's policy for files written out
  (`[[allow.file_out]]`) is given `hold = true`, and the run is given a
  directory, `held`, where what waits is shown. Nothing else of the
  policy is changed: what an actor may write out, of what kind and how
  large, is as the profile has it.
- An actor that would write a file out is told that its file waits,
  and goes on. Nothing is written to `things/out`.
- What waits is shown and answered with `pscript held desk/held`
  (`docs/INSTALL.md`), or in the window, on the session's page. Let
  through, the file is written out as it was asked for
  (`file_out_released`, then `thing_left`); refused, it is never
  written (`file_out_rejected`). Each answer is in the journal with the
  name it was given under; the window answers under the name `window`.
- `pscript held desk/held --json` gives, with each file of text no
  larger than 64 KiB, its text: read where the kernel's record says,
  and given only if its bytes are those the record names by its
  digest, the one the record's file is named by. The window shows
  that text only if it lies in the run's own store, and lets a file
  through only if it showed all of it (sixteen thousand letters at
  most, and nothing in it but letters, tabs and ends of lines). Any
  other file is read where it is kept and answered with `pscript
  held`. When it is let through the kernel reads the bytes again and
  writes them out only if they are still those it named.
- What is shown is what would be written where the actors are
  confined. An actor that is not confined can write where the records
  are, and then it can answer them too: the kernel says at its
  beginning what an actor is not confined in.

## What it is not

- A run ends when its actors have answered the last file it takes,
  whether or not something still waits: what was written of that last
  file cannot be answered, and is not written out. So it is for a run
  made to take more files than it will be given (`pscript init`
  refuses it for a run of one; the window makes runs of two hundred),
  which stays open until it is asked to end, when everything has been
  answered.
- A file that still waits when the run ends is never written out. The
  run says as it ends how many were not answered, and in the journal
  their holding has no answer. Their bytes stay in the run's store.
- Refusing a file does not unsay it: what the actor wrote was sent to
  the next actor as the policy lets it, and a run made to remember
  (`docs/REMEMBERING.md`) keeps it and gives it again.
- It holds files, not messages: what one actor sends another goes on
  as the policy lets it. A rule that holds messages is written into
  the policy by hand (`docs/INSTALL.md`).
- It does not make what is written true. A person who lets a file
  through has read it; the models that wrote it are the same.
- Which profiles can be made to ask is said by `pscript profiles`
  (`asks_out`): those that take files and write some out.
