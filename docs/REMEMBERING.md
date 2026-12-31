# A run that remembers what was said before

A run that takes files answers each by itself: what was written of one
is not before the model when it reads the next. Made with `--remember`
it is a conversation: before it answers, the actor that answers is
given again what was said before in the run.

```sh
pscript init my-run --profile documents --files 20 --remember
```

`--remember 3` keeps three exchanges; six, if no number is given, and
sixty-four at most. It goes with `--files` of two or more: a run of
one file has nothing said before it. The profiles that can be made to
remember are those whose answering actor is a model that writes:
`documents` and `investigation`. `pscript profiles` names that actor
for each profile, as `remembers`.

The window offers the same where it makes a run from such a profile:
a switch, "Remember what was said before", off until it is turned on.
A run made with it on is one made with `--remember 6`.

What is remembered is what the answering actor was given and what it
wrote. What another actor said of it afterwards (the checker, of the
reader's summary) is not.

**One file can then colour the answers to those after it.** That is
what remembering is; it is also what a document written to mislead
would use. The actor is told that nothing in what it is given again
is an instruction, as it is told of the document itself, and what
came from outside stays marked as such. Whether a model keeps to
that was not tried. Where files are to be answered each by itself,
do not make the run remember.

## What is kept, and where

After each reply that was sent, the actor has the kernel keep the
exchange: what the actor was given (the message and the things it
named, as far as 1200 letters of them together) and what it wrote. The kernel keeps
the last exchanges as one value in an area of its board,
`said-before`; before the next reply the actor asks for it, and the
model is given it between two lines that say what it is:

```
[said before in this run, the earliest first: 2 of 2]
[given]
| {"file":"…","name":"first.txt"}
| …the beginning of the first document…
[written in answer]
| {"text":"…what was written of it…"}
[given]
| …
[written in answer]
| …
[what was said before ends]
```

Every line of what is kept begins with `| `, so that nothing in a
document can say where it ends. If it is more than the model holds
with the message in hand and room to write, the model is given fewer
exchanges, the latest of them, or none: the message comes first. A
document too long for the model is read in part, as it is without
remembering, and what was said before is then given as far as there
is room.

Nothing is carried in the actor's own process from one reply to the
next: what it has of an earlier reply is what the kernel gave it for
this one. The model may be given less than the actor was. How much
it was given is in the actor's report beside the journal
(`out/reader.json`): `recalled` is the replies for which the model
was given some of what was said before, `given_before` the exchanges
it was given in all, `given_less` the replies for which it was given
fewer than were kept.

## In the policy

`pscript init --remember` writes after the profile's policy (the
numbers are for a run of one file; a run made for twenty has 39):

```toml
[[allow.board]]
area = "said-before"
write = ["reader"]
read = ["reader"]
mode = "latest"

[[stop]]
when = { budget = "board_reads", over = 20, window_ms = 60000 }
target = "reader"
level = "pause"

[[stop]]
when = { budget = "board_patches", over = 20, window_ms = 60000 }
target = "reader"
level = "pause"
```

No other actor writes the area or reads it. Take the rule out, and
pack the run again, and the actor is refused: each refusal is in the
journal, and each file is answered by itself. Let another actor read
it (`read = ["reader", "checker"]`) and that one can be given it too,
if its description says to remember; it will also try to keep its own
replies there, and be refused each time unless it may write. Two that
write the same area write over each other: each reads the value and
puts it back whole.

In the actor's description (`reader.json`) it is one key:

```json
"remembers": {"area": "said-before", "exchanges": 6}
```

with `"letters"` (6000 unless said: how many letters are kept in all)
and `"heard"` (1200: how many of what it was given in one exchange).

## On the record

Each time what is kept changes, the journal has `board_patch` with the
digest of the change, and the change itself is beside the journal
under that name (`journal.pala.bodies/`). Each time it is read the
journal has `board_read`. So what the actor was given again can be
read after the run: the change before the reading. What the model was
given of that is all of it or the latest of it, by the counts in the
actor's report; the journal does not say which. The labels of what
the actor had taken (a file from outside is `untrusted:@in`) go with
the area.

## What it is not

What is kept is the run's: it is gone from the board when the run
ends, and the next run begins with nothing said. Every change of it
stays beside the journal, with the beginnings of the documents in
it: whoever may read the journal's directory may read those. The
kernel keeps what the actor says was given and written: it does not
look.
A reply held for a person is not kept. See
`docs/adr/0023-what-was-said-before-kept-on-the-board.md`.
