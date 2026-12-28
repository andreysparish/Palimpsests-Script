# 0013. What an actor carries, and what that keeps it from

Status: accepted, 26 December 2026. The first step: marks on files that
come in, and rules that pass over one who carries a mark. The second:
an operator approves or rejects what is held while a run goes on.

## What was wanted

A model that has read a document may do as the document says. What it
then writes may carry the document out of the run, or carry the
document's instruction to a model that can do more. Whether a model
obeys is not something a kernel can hold; where it can write is.

The kernel already knows what each actor was handed, since it did the
handing: a file from outside is marked (`untrusted:@in`), a message
carries its sender's marks to whoever receives it, and so do a board's
area and a tool's result. An actor that holds outside data cannot call a
tool or ask for a stop. What was missing: marks of a run's own choosing,
and rules for messages and for files written out that go by marks.

## What was decided

- **A file that comes in is marked as its rule says.** `[[allow.file_in]]`
  may have `labels = ["secret", "client:acme"]`. The file's message
  carries them besides `untrusted:@in`; whoever is handed it carries
  them, and so does whoever is handed anything by that one, for the run.
  A label is a text; one that begins `untrusted:` is the kernel's own
  and a rule cannot give it.
- **A rule may name what its sender must not carry.**
  `[[allow.message]]` and `[[allow.file_out]]` may have
  `not_with = ["secret", "untrusted:*"]`: a label, or the beginning of
  labels where it ends in `*`. For one who carries such a mark the rule
  is passed over, as if it were not there.
- **The first rule that lets it through decides.** A rule further down
  may let the same message through held for an operator (`hold = true`):
  so "one who has read a client's file writes to the planner only
  through an operator" is two rules. With no rule left, the kernel
  refuses and the record names the marks that kept it back. A mark the
  sender itself says its message has counts as one it carries: only a
  program that calls the kernel can say one, an actor's process cannot.
- **A mark is not a way out.** A rule only ever passes someone over, so
  it is safe where the rules after it are no weaker. A rule that holds
  for an operator unless its sender carries a mark, with one after it
  that lets the same through unheld, is found before a run
  (`weaker-after`), and so is a rule after one that passes over the same
  senders (`shadowed-rule`).
- **A label is compared as it is written**: letter for letter, great and
  small apart. So a label has nothing in it that is not seen, no blank
  but a space within it, and a rule that names a mark nothing is ever
  marked with is found before a run (`unmatched-label`): a word written
  wrongly would keep no one back, and say nothing.
- **A mark stays for the run.** It is on the actor, not on what the actor
  writes: an actor that was handed a marked thing is marked whatever it
  sends afterwards. This is coarse, and it is what a kernel that does
  not read what models write can hold.
- **A policy that says nothing of marks is the policy it was**: its
  digest does not change, and neither do the records of its runs.

## An operator's answer, while a run goes on

A held message waits in the kernel. A run that names a directory for it
(`held = "held"`) shows each one there as a file and takes an answer as
a file:

- `7-3fa9c2d1.json` is the message: who sent it, to whom, its schema,
  the marks it carries, and last what it holds, in plain ASCII with all
  else escaped, so that what a model wrote stands after what the kernel
  says of it and moves no terminal. The name is the hold's number and
  the beginning of the message's digest.
- An answer is a file of the same name ending in `.approve` or
  `.reject` that holds the operator's name. The digest in the name makes
  it an answer to that message: a file left from a run before, or made
  for another message, answers nothing. `pscript held <dir>` shows what
  is held, and `--approve <name of the message> --as <name>` writes the
  answer whole; the number alone names no message, since the numbers
  begin again with every run. Both answers at once are neither.
- The kernel records the answer with the name
  (`message_released`, `message_rejected`). The name is what the file
  says, of plain letters only so that it reads as what it is: whoever
  can write in the directory can answer, under any name. The directory
  is the operator's, as the `stop` file is: no actor is given it, and a
  run that would give it to one does not begin. Nor does a run whose
  actors are confined begin with it, or with the journal, its key, the
  bodies or the things, in a place every confined process reads (where
  the system keeps its programs). Actors that are not confined can write
  there as anyone can: the run says so.
- Only files of the names it gives are removed by a run: all of them
  at its beginning, and at its end what it showed.
- A third answer puts another body in the message's place: a file
  ending in `.replace` that holds the operator's name and the body
  (`{"as": "andrii", "body": {...}}`, and nothing else). The kernel
  looks at the body as at the one it replaces, and records both digests
  with the name (`message_replaced`); the message goes on with the
  marks it had, for what it carries is its sender's and not its
  wording's. A body that will not do is refused, and the message stays
  held. Nothing in the file is said twice: readers differ on which of
  two they keep, and what is put in a message's place is what its
  writer saw. More than one answer at once is none.
- A file was chosen, as for a full stop, because it needs nothing but
  what every system has, can be read before it is answered, and leaves
  the kernel with no port to listen on.

## A thing written out, held

A rule for files written out may hold as a rule for messages does
(`hold = true` on `[[allow.file_out]]`), and by the same reasoning: the
first rule that lets it through decides, so one that holds, put after
one that passes a marked actor over, makes what a marked actor writes
out wait for an operator and lets all else go.

- **Nothing is written until it is let go.** The kernel records that
  the thing is held (`file_out_held`, with the name asked for, the
  type, the size, the rule, and what the actor carried), gives the
  actor the hold's number, and has nothing made ready. Holds of
  messages and of things are numbered together, and answered by the
  same two calls.
- **It leaves as it was asked for.** Let go, it is recorded as let go
  and by whom (`file_out_released`) and then as having left
  (`thing_left`), with the marks of the moment it was asked for: what
  the actor has been handed since is not the thing's. The actor may
  have let go of the thing, been paused or ended: an operator has
  looked at the thing itself, and what waits is kept by the run until
  it is answered, whoever else holds it or does not. The name is the
  one asked for, or the next beside it if a file of that name has come
  to stand there meanwhile; the record says which (`as`).
  Not let go, it is recorded so (`file_out_rejected`) and never written.
- **After a full stop nothing held leaves**, approved or not: the run
  is over.
- **Let go, and not to be written, it is held no longer.** If the thing
  is not there to be written when it is let go (its file in the store
  removed or changed), or there is nowhere to write it, the kernel
  records that it was not let out and why (`file_out_rejected`, "could
  not be written out"), and the run goes on: for an actor's own
  unheld `file_out` the same is the run's failing, as it was.
- **If the journal fails as the thing is let go**, nothing is seen in
  the place files are written to, and in the kernel the hold stays; the
  record may then say that it was let go, or that it left, with nothing
  written, and the journal's failing after. A run of `pscript-run` ends
  when its journal fails, so there the thing is not written.
- **What is shown is what the kernel says of it, and where it is.** In
  the directory for what is held the thing has a file like a message's:
  the name, the actor, the type, the size, the marks, the digest, and
  the path of its bytes in the run's store. The bytes are not copied
  there: a thing is as large as a thing may be.
- **A mark is not a way out here either**: a rule that lets out unheld,
  after one that holds unless its actor carries a mark, is found before
  a run. So is one that lets out unheld a larger thing than the rule
  that holds takes: else what is held could be made larger and let out.
- A policy that holds nothing written out is the policy it was: its
  digest does not change.

## An operator who vouches

A mark stays on an actor for the run, and so on all it sends. That is
right for the actor: nothing tells the kernel that a model has put
aside what it read. It is too much for a single message that a person
has read: a summary of a client's file that names no client is held
for ever with the file's marks, and whoever takes it is marked with
them for the rest of the run.

So an operator who lets a held message or a held file go may take
marks off it, and only there. It is for the marks a policy puts on
(a client, a secret): that a thing is from outside is the kernel's own
mark, and it is not taken off.

- A rule that holds says which marks may be taken off what it holds:
  `vouch`, labels or the beginnings of labels, as `not_with` has them.
  A rule that does not hold cannot say it; such a policy is not taken.
  Nor is one whose `vouch` names what is from outside (`untrusted:`),
  by its name or by a beginning that takes it in (`*`, `untr*`): what
  that mark closes (tools, asking for a stop) is closed for the run,
  and no answer opens it. The policy says what may be vouched for and
  the operator says what is: neither alone takes a mark off. A mark
  named there that nothing is ever marked with is found before a run
  (`unmatched-label`), as one named in `not_with` is.
- The answer names the marks (`vouch(hold, operator, labels)`; the file
  `<name>.vouch` holding `{"as": "andrii", "off": ["secret"]}`). Each
  is one the message or file carries and one its rule names: a mark
  that is not is refused on the record (`denied`, with the hold and
  the marks that would not do). One or more are named, each once, as
  text: an answer that is not so said is no answer, and nothing is
  recorded of it. Either way what is held stays held, and nothing is
  taken off in part.
- A message that names things is not vouched for (refused on the
  record): its things go to whoever takes it under the message's
  marks, and what is shown of a held message is its body, not what the
  things hold. What was not read is not vouched for. It can still be
  approved as it is, and a file is vouched for as it is written out,
  where it can be read.
- The marks come off that message or that file, not off its sender. A
  message is delivered without them, so the one that takes it is not
  marked with them by it; a file is recorded as leaving without them.
  The sender carries what it carried, and what it sends next meets the
  same rules. A mark is never taken off an actor.
- It is recorded who vouched and for which marks (`message_vouched`,
  `file_out_vouched`, in the place of `message_released` and
  `file_out_released`); the record of the delivery or of the leaving
  that follows carries the marks that were left. What it was held with
  is in the record of its holding.
- The message's digest is what it was: the body is not touched. A body
  put in its place (`replace`) and marks taken off are two answers, and
  one message gets one of them.
- What is shown of a held message or file names the marks its rule
  lets be taken off (`may_vouch`), so the answer can be written from
  what is read.
- A policy in which nothing may be vouched for is the policy it was:
  its digest does not change.

Before a run, `pscript marks` counts this in: through a rule that
holds and lets marks be taken off, a mark is counted as coming with
those of its company that cannot be taken off, and no more.

## Before a run: what can come to be carried

What an actor carries is known as a run goes; what it can come to carry
is in the policy and the manifests, and can be read off them. `pscript
marks <policy> <actors>` does: for each actor the marks that can reach
it, each with one way it comes (a file coming in, a search, a tool, a
board read, a message through a rule that lets it through), and for
the rules that name marks, who can come to be passed over by them and
what becomes of what they send or write out then: held, let through by
the next rule that names none of them, or refused; and what else is
closed to one that holds outside data (tools, asking for a stop, a
signal that stops an actor). Marks that come together stay together: a
file's own with the mark of what is from outside, what a search gives,
and whatever the one that hands them on carries from the first. A
message carries all its sender carries, so a mark gets through a rule
only if nothing that came with it is named there; and what is said of
a rule is said of one that carries what came together and no more (one
that carries more may be passed over where it is said to be let
through, never the other way). A way that waits for an operator is
given for a mark only where every way does. It is for whoever writes a policy
to read, as `pscript check` is; the kernel asks nothing of it, and a
policy that `check` finds fault with is not worked out.

## What this does not give

- A mark taken off an actor, at any time or by anyone; a mark taken
  off anything but a held message or a held file, at the moment it is
  let go. The mark of what is from outside taken off anything. A
  message that names things vouched for (its things are not shown
  beside it). A rule with `vouch` that the kernel never comes to
  (after another that holds the same, or naming only what its own
  `not_with` names) found before a run. A mark taken off and another body put in the message's place
  in one answer. Marks the operator puts on.
- Proof of who answered: a name in a file is a word, not a signature.
- An operator changing the name a held thing is written under, or
  putting another thing in its place. A held thing shown otherwise than
  by its path in the store (no view of it is made, of whatever kind it
  is). A thing held for as long as is said and then let go or dropped:
  what is not answered waits to the run's end and is not written.
- Marks on a thing an actor made (`put`) other than its maker's own, or
  marks that wear off.
- Before a run, what will be: `pscript marks` says what can be, from
  the policy and the manifests alone. It asks neither what an actor
  would do nor what an operator lets through, so it can name a mark
  that never comes; it does not leave out one that can.
- Anything about what a marked actor writes into a message it may still
  send: a rule that lets it through lets all of it through.
- Marks on anything but messages and files written out. A board's area
  carries the marks of who wrote to it, to who reads it; a tool is
  closed to one who holds outside data (`untrusted:`), and to no other
  mark; a signal is not held by marks at all.
- The marks of a file in the record of its coming in (`thing_entered`):
  they are in the record of its delivery, and follow from its rule.
- Two labels that look alike and are not the same letters (`é` written
  as one letter and as two) told as one.
