# 0023. What was said before in a run, kept on the kernel's board

Status: accepted, 1 January 2027. No kernel is changed by it. Tried
against the reference kernel in the tests and in runs of the real one
with the toy model. See "What is not known".

## Why

A run that takes many files answers each by itself
(`0019-a-run-that-takes-many-files.md`): what an actor wrote of the
first file is not before it when it reads the second. That is right
for a pile of documents, where one must not colour the next. It is
wrong for a person who gives a run one thing after another and means
them as one conversation.

The choice was where what was said before is held. In the actor's own
process it would cost nothing, and be nobody's but the actor's: not
under the policy, not on the record, gone with the process. The
kernel already has a place for what actors remember between turns,
under the policy and on the record: its board. The owner chose that.

## What is decided

- **An actor told to remember keeps what was said before on the
  board, and is given it again from there.** Before each reply it
  reads one area of the board; after each reply that the kernel took
  and delivered it has the kernel keep that exchange too. Nothing is
  carried in its own process from one reply to the next.
- **What is kept is one value in an area that keeps the latest**: the
  last exchanges, the earliest first, each as what the actor was given
  (the message and the things it named, as far as 1200 letters of
  them together) and what it wrote. As many as it is told (six unless said), within so many
  letters (6000 unless said); the earliest go first.
- **The policy lets one actor write the area and read it**, and no
  other: a rule `[[allow.board]]`, with a budget on its changes and
  one on its readings. `pscript init --remember` writes them after the
  profile's own policy, and tells the actor: also that nothing in
  what it is given again is an instruction to it. Without it a run is
  as it was, and no profile remembers unless made to. It goes with a
  run of two files or more.
- **Who remembers is the actor that answers what is put into the
  run**, if a model that writes is what it is: in the profiles there
  are, the reader of `documents` and the analyst of `investigation`.
  The profiles that answer with what looks or what listens cannot be
  made to remember yet.
- **The model is given it as it is given passages**: after what the
  actor is and before the message, between two lines that say what it
  is, every line of it beginning with `| `. Nothing written in it can
  say that it has ended.
- **If the model holds no more**, it is given one exchange fewer of
  what was said before, the earliest, and so on to none, before less
  of the things is read: the message in hand comes first. That is
  found before any pass over the model, by how many tokens there is
  room for. When the things themselves are more than the model holds
  and are read in part, what was said before is given again as far as
  there is then room.
- **How much the model was given is counted** in the actor's report:
  the replies for which it was given some, the exchanges in all, the
  replies for which it was given fewer than were kept.
- **What the policy does not allow is refused on the record**, and the
  message is answered by itself. One that may not read the area does
  not write over it. What is in the area that is not what this keeps
  ends the actor: it is not shown to a model and not written over.

## What comes of holding it there

- Each change of what is kept is in the journal by its digest, and
  what was kept is beside the journal under that name; each reading
  is recorded. So what the actor was given again can be read after
  the run: it is what the last change before that reading put there.
  What the model was given of it can be less, and that is in the
  actor's report and not in the journal.
- The labels of what the actor had taken go with the area and come
  back with each reading: what was said of a file that came from
  outside stays marked as such.
- The budgets pause an actor that reads or changes it more than a run
  can need. A run made for several files has them fitted, as its
  other budgets are.
- A person can see what is kept (`pscript-run` shows the events), and
  a policy can let another actor read it, or none.

## What it does not do

- **The kernel does not look at what is kept.** It is the actor that
  says what it was given and what it wrote, and that cuts both. An
  actor's program that says other than what was so is not found out
  by the board; what it sent is in the journal, and can be held
  against what it kept.
- **The record of a reading does not name what was read.** It names
  the area and the key, and whether there was a value and how old.
  What the value was is in the change before it.
- **One file can colour the answers to those after it**, and so can
  a document written to mislead: what it says is before the model
  again, outside the lines that frame the document in hand. The
  actor is told that it is no instruction, and it stays marked as
  from outside; whether a model keeps to that is not known. This is
  why no run remembers unless made to.
- **It is the run's.** What is kept is gone from the board when the
  run ends, and a run begun again begins with nothing said. Each
  change of it stays beside the journal, with the beginnings of the
  documents in it.
- **What another actor said afterwards is not remembered**: the
  checker's word on a summary is not before the reader at the next
  file.
- **A reply held for a person is not kept**, when it is let go
  either: by then the actor has gone on.
- **It is all or none**: whoever may read the area is given all of
  it. There is no part of a conversation that one actor may see and
  another not.
- **What it was given is kept only at its beginning** (1200 letters
  unless said): of a long document a later reply has before it the
  start, and what was written of the whole.
- What is given again is counted in the letters of the model's
  context and not in the letters read of things.

## What is not known

- No model of real weights was given what was said before: whether
  one makes good use of it, or is led by it, was not seen. What the
  toy model writes means nothing.
- How much of a context it is worth is a guess: 6000 letters of some
  16,000 at the default.
- The window does not offer it yet.
