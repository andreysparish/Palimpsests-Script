# 0024. Asking a source of records outside the run

Status: accepted, 2 January 2027. The first part is built: the rule,
the kernel's calls and events, in both kernels, and the rule said in
the window. The program that asks a source is not built yet, so no
run asks one; see "What is not built".

## Why

Whoever runs several models for a company's work has the company's
records in a database. A model that answers about a policy, a claim
or an account has to be given what the database says of it. Copying
the database into files beside the run is not that: the records
change, and most of them are no business of the run.

The kernel has a rule already for an actor that holds data from
outside: it calls no tool (`0013`). Reading a database looked like a
tool, and a model that reads twice would be stopped by that rule at
its second question. That rule stays as it is: such an actor calls no
tool. Reading what the run's owner keeps is made a thing of its own,
as searching the run's knowledge is (`0014`): the run does it, not the
actor; and what comes back is marked as from outside, so that the
rules that keep such an actor from tools, from stops and from sending
on still hold.

What this lets that was not let before is said plainly, because it is
the price: **an actor that carries what is from outside may ask a
source**, unless a rule says otherwise. What it read can then be in
what it asks: in a text it gives for a query a rule writes, and, where
a rule lets it write what it asks, in the question itself. So a line
in a customer's record can steer the next question to anything the
account may read, and what the actor holds goes to the source with its
question. The source is the owner's own, so nothing leaves the owner's
machines by this; it does reach a place that the rules on messages and
files do not guard.

## What is decided

- **A source is a place where records are kept, named in the run.**
  Where it is and how it is reached are the run's, not the policy's
  and not an actor's: no actor is given the way to a source.
- **A rule says which actor may ask which source what**
  (`[[allow.query]]`). What may be asked is written in the rule, in
  the source's own language, under a name, with places for what the
  actor gives, each of a kind (text, whole number, yes or no). The
  actor names the query and gives what it takes; the kernel holds
  what is given to the names and kinds the rule says. So whoever
  reads the policy reads everything that can be asked, to the letter,
  and the policy's digest covers it.
- **A rule can instead let the actor write what it asks itself**
  (`free = true`). Both are had. Then the policy says only who may ask
  which source; what was asked is in the journal, by its digest, and
  kept.
- **A rule can pass over one who carries a mark it names**
  (`not_with`, as a rule for messages can): "what it writes itself,
  but not once it has read a file that came in" is written so. With
  nothing named, one who carries what is from outside may ask.
- **The kernel does not read the source's language.** It cannot say
  whether what is asked only reads. That is held in two other places:
  by the program that asks the source, which asks in a way the source
  itself holds to reading; and by the rights of the account the
  source is asked with, which is the owner's to give. Where the rules
  are said to a person, this is said of a rule that lets the actor
  write what it asks; of one that writes the question, the question is
  shown whole, for the person to read.
- **What comes back is the names of the columns and rows under
  them**: each thing nothing, yes or no, a whole number, or a text. A
  number that is not whole, a date, and anything else come as text,
  as the source writes them. A rule says how many rows at most (50
  unless said, 1000 at most); the kernel refuses an answer with more,
  and the asking program is to cut and say so. An answer has 64
  columns at most, each named in 128 letters at most, a text in it
  4000 letters at most, and the whole, written as it is kept, 512 KiB
  at most: more could not be handed to the one who asked. A query's
  text is 8000 letters at most, it takes 16 things at most, and a text
  given for one is 1024 letters at most.
- **The one who asked carries a mark from the moment the question is
  let through** (`untrusted:query:<source>`, and the rule's own
  labels), as with a search: it may have read the answer by then. A
  rule may say that what a source says is not from outside
  (`returns_untrusted = false`): the owner's word for the owner's own
  records, and a thing to think about where the records hold what
  customers wrote.
- **Asking is counted** (`queries`), and a budget on it stops who
  asks too much.
- **Three events**: the question let through (who, which source,
  which query or none, the digest of what was asked), the answer (its
  digest, how many rows and columns), and that there was none and
  why. What was asked and what came back are kept beside the journal
  under their digests, like a message's body, and looked at with the
  rest when a journal is checked after its run (`--kept`).

## What this is not

- Not writing to a source. No rule lets that, and none is planned
  before a person can be put between the model and the change.
- Not a way out. A source is the owner's own; one that is someone
  else's service would be a way out for whatever the actor puts in
  its question, and is not what this is for.

## What is not built

- The program that asks a source, under confinement, with the
  address of the source opened to it and nothing else; PostgreSQL
  first. Any source through ODBC is wanted after that, as another
  such program, with no change to the kernel.
- An actor that asks: the language actor is not told of sources yet.
- A profile and the window's way to name a source for a run; the
  window's page of a run does not show these events yet.
- A question open when its actor ends, or the run does, gets no
  record of its end (as with a search). The asking program is to stop
  asking the source then.

## What is not known

- How a model fares at naming a query and giving what it takes, and
  at writing what it asks itself. No model has been tried.
- Whether the bounds are the right ones.
- Whether a query's text names the places it says it takes: the
  kernel does not read it, so a place written wrongly is found only
  when the source is asked.
