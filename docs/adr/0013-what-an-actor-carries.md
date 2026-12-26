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
- Only files of the names it gives are removed by a run, at its
  beginning and at its end.
- A file was chosen, as for a full stop, because it needs nothing but
  what every system has, can be read before it is answered, and leaves
  the kernel with no port to listen on.

## What this does not give

- A way for an operator to take a mark off what was read and vouched
  for, or to put another message in a held one's place while a run goes
  on (the kernel has `replace`; the run does not offer it).
- Proof of who answered: a name in a file is a word, not a signature.
- A thing written out held for an operator: `file_out` has no `hold`.
- Marks on a thing an actor made (`put`) other than its maker's own, or
  marks that wear off.
- A check, before a run, of which actors will come to carry what, and
  which rules will then be closed to them.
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
