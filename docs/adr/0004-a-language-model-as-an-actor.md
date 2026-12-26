# 0004. A language model as an actor: it asks before every token, and writes under a grammar

Status: accepted.

## Context

Until now every actor was a stand-in: a program that makes the calls a model
would make. A model that writes text is different in two ways that matter to
the kernel.

It is slow, and it is in the middle of something for most of its life. A
stop that waits for the actor's next message waits for as long as the model
goes on writing. The kernel can end the process, and does for a stop that is
meant to be final, but a pause that ends the process is not a pause.

And what it writes is text. A message to the kernel is a table of a set
form. A model asked to write such a table mostly does, and sometimes does
not, and what it then wrote is a refusal on the record and nothing done.

The Palimpsests library, which reaches the model, chooses each token itself
and always the highest scored. It has no way to hold the choice to a form.

## Decision

- An actor has a call, `step`, with which it asks the kernel whether it may
  take the next step of its own work. A step that may be taken leaves
  nothing on the record. It is counted, like messages and tool calls are,
  so a policy can bound it: `budget = "steps"`. An actor that is paused or
  stopped is told so when it asks.
- A language actor asks before every pass over its model. A pass gives one
  token to write; what the model is to read first is given to it in
  stretches of 8 tokens, or as many as its description says, a pass
  each. So a pause reaches it between two
  passes, and the count of the steps it asks for is kept by the kernel and
  not by the actor. What is counted is passes, not tokens written: reading
  a long message costs steps too.
- This is asked of the actor, not forced on it: an actor that does not ask
  is not stopped by `step`. What forces is what was there before: the
  kernel refuses every other call of a paused actor, and ends the process
  of a stopped one. The language actor in this repository asks, and its
  process is confined.
- The decode loop is the actor's own. It is written against the primitives
  the library's backend gives (text to tokens and back; one pass that gives
  a score for every token), not against the library's scheduler. The
  library is not changed, and is not needed to run without a model in a
  file.
- What the model writes is held to the form of the message's body, token by
  token: the fixed stretches are written for it, and where a value goes
  only tokens whose text may be written there are considered. Of those the
  highest scored is taken; of equals, the lowest token. There is no chance
  in it: the same model, built the same way on the same machine, given the
  same messages writes the same.
- Text is given a number of tokens it may take, and ends sooner when what
  the model would most say next is one of its own marks (the end of its
  turn), which have no text. A number, or true-or-false, is always the
  model's own, whatever it takes: none is made up for it. If the model has
  no token to begin one with, nothing is written and nothing sent.
- The model's marks are neither read out of text nor written into it. Text
  that spells one out is given to the model as letters, so a message cannot
  speak to the model in the model's own control words.
- The grammar is the one fixed way of writing a body whose fields are text,
  whole numbers and true-or-false. Text takes no quote, backslash or control
  character, so nothing needs escaping and nothing can end the text early.
  A schema with a list or a table in it is not written by a model.
- Each actor is a process of its own with its own model. Two actors on one
  file of weights share it as the operating system shares any file read by
  two processes. They share nothing of what the model has been given.
- Each reply is written from what the actor was told to be and the message
  it answers. Nothing of earlier turns is kept in the model.
- A message too long for the model's context, or one the model cannot
  answer in the form, gets no reply. The actor takes no more, and ends
  with a failure of its own (4) so that the run does not end as if all
  were well; so it does when the kernel refuses to send what it wrote. An actor that waited out its time for a message, or for a
  pause to be lifted, ends with 3; one stopped for good, with 0.
- A model without weights is in the repository, scored by a fixed rule, so
  that everything around a model is tried in CI without one.

## What this does not give

- No run with a model in a file is in this repository's tests: building
  llama.cpp takes longer than all the rest of CI. The actor has been run
  with it by hand, on files with a real tokenizer and weights drawn at
  random (`docs/measured/0001-a-pause-and-a-model.md`), and never with a
  model that has learned weights.
- How long a pause takes to reach a model is one pass, of one token or of
  a stretch read, and depends on the model and the machine. Measured once:
  a stretch of 32 read takes four to six times as long as a token, so it
  is what a stop waits for longest; read 8 at once the run was no slower
  and a stop waited less than half as long, and 8 is what is read at once
  unless a description says otherwise. What an actor can do before its first
  step it does then (turning its vocabulary into text), so that it is not
  time between two asks in which a stop is not heard. How many are read at once can be set
  in an actor's description (`read_at_once`): fewer is a shorter wait and
  a slower reading.
- A paused actor waits for a set time (`wait_s`) and then ends. Nothing in
  `pscript-run` lifts a pause yet, so under it a pause of a language actor
  ends that actor after its wait. The same time is how long it waits for a
  message, so it has to cover another actor loading its model.
- A step is not an effect and writes nothing, so it does not find out that
  the journal has failed: an actor under no budget goes on being let
  through until something that does write is asked for.
- What is counted against a budget is looked through at every step. A
  budget of a hundred thousand steps costs nothing that shows beside a
  token; one of a million costs a few per cent, and holds the kernel for
  most of a millisecond at each step. A million is the most `over` can
  be.
- A SentencePiece tokenizer puts a space before the first word of a text
  that follows other text. So what the model reads between the parts of a
  message is not letter for letter what it would have read in one piece.
  What is sent is not touched by it.
- Nothing an actor prints reaches whoever runs it. An actor says how it
  ended, and why, in a file its description names (`report`).
- One process for each actor means the same weights are mapped twice and
  each actor's context is its own. Sharing a context between actors (one
  model process, a slot for each actor, a prefix read once) is what the
  library's scheduler is for, and is not used.
- Models that expect their own chat format get plain text here.
- A token whose text is part of a letter (a piece of a character that takes
  several bytes) is never chosen, so some text cannot be written by some
  models.
- What model an actor was, by the digest of its file, and how its tokens
  were chosen, can be printed (`--describe`) and is not on the journal.

## Consequences

- The kernel has one more call and one more counter, in both kernels, in
  the vectors and in the fuzzer.
- A policy can now say how much a model may write in how long.
- A message from a language actor is always one the kernel can read. It can
  still be refused: for who it is to, or for a body that the policy's
  schema does not take.
