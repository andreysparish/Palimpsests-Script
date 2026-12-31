# Installing and running

How to build and run what is in the repository. Release 0.1.0 has no
published builds: it is built from source. The workflow `build` builds
the programs for Linux, Windows and, when it has a machine for it, macOS,
and keeps them for a time as its artifacts, for whoever is signed in;
they are not signed.

## What is needed

| | Linux | macOS | Windows |
|---|---|---|---|
| To build the programs | Rust 1.89 or later | the same | the same, with the MSVC tools |
| To pack a run, and for the actors of the examples | Python 3.11 or later | the same | the same |
| For an actor's process to be confined | Linux 6.2 or later, with Landlock on | `sandbox-exec`, which the system has | Windows 10 or later |
| For a model in a file | a C++ compiler and CMake, to build llama.cpp | the same | the same |

Where the system has no way to confine a process, a run is refused unless
its description says `confine = "none"`.

## Build

```
git clone https://github.com/andreysparish/Palimpsests-Scriptor
cd Palimpsests-Scriptor
git checkout v0.1.0           # the release; without it, what is being worked on
cargo build --release --locked --manifest-path kernel/Cargo.toml
python -m venv .venv
. .venv/bin/activate          # on Windows: .venv\Scripts\activate
pip install .
```

The build leaves three programs in `kernel/target/release`: `pscript-run`
(carries out a run), `pscript-watchdog` and `pscript-launch` (which
`pscript-run` starts itself, and looks for beside itself). Keep the three
together. `pip install .` gives the `pscript` command, which checks a
policy and packs a run.

The workflow `build` in this repository builds the same and keeps them
for a time as its artifacts, with their digests.

## A first run

```
pscript init my-run --profile pair --start --program kernel/target/release/pscript-run
```

makes a run ready in `my-run/` from a profile (a policy to begin from,
with its actors: `pair`, `pipeline`, `hierarchy`, `investigation` or
`documents`; with
no `--profile` it asks) and begins it. `--model /path/to/model.gguf` makes every actor that
model, after `pip install ".[native]"`; `--model-for author=/path/to/other.gguf` gives one
actor that writes a model of its own, and may be given for several. `--files 20`, in a
profile that takes files, makes a run that takes up to twenty, one after another: it ends when it has answered
them all, or when it is asked to (`touch my-run/watch/end`). The budgets of such a run's
policy are made to fit as many files (below). `--remember` makes it a conversation: the
model is given again what was said before (`docs/REMEMBERING.md`). Without `--start` it says how to
begin the run. Or, from the examples:

```
cd examples/language
pscript pack run.toml --reads "$VIRTUAL_ENV" -o run.json
../../kernel/target/release/pscript-run run.json
../../kernel/target/release/pscript-run --verify journal.pala
```

Two actors, each a model without weights, exchange four messages under
the kernel; the journal is in `journal.pala`, and the last command says
whether it holds. With a model in a GGUF file:

```
pip install ".[native]"
python tools/model_run.py /path/to/model.gguf
```

On Windows, building the model's library (llama.cpp) has been seen to
fail for reasons that are not this project's, on a system whose language
is not English or whose user's name is not in Latin letters:

- Clone into a directory whose path is Latin letters only, as
  `C:\pscript-src`, and set `TEMP` and `TMP` to such a directory, as
  `C:\tmp`: a path with other letters in it is written into a build file
  in one encoding and read in another.
- If the build ends with `MSB8084`, set
  `CMAKE_ARGS=-DCMAKE_VS_GLOBALS=UseStructuredOutput=false`.
- With Smart App Control on, `rustc.exe` was not let start and the built
  `llama.dll` was not let load (`os error 4551`): nothing here could be
  built there, nor a model run. On such a machine a run can be made
  under WSL2, whose kernel has Landlock.

## Stopping a run

They are files in the watchdog's directory of the run (`watch` in the
examples).

- `stop`: a full stop. Every actor's process is ended, by the watchdog and
  whatever the kernel is doing; the fallback and operator actors, which a
  full stop spares, are ended by the run as it closes. Nothing is left
  running. The file stays, and no run begins there until someone removes
  it. The run ends with 3.
- `end`: the run is asked to end in order. Every actor is stopped on the
  record, the processes are ended, the file is removed, and the run ends
  with 6. Nothing holds the next run off.
- `resume`: every actor that is paused, holding or switched goes on,
  whatever set it so (a budget that was overrun, a signal, another
  actor's request that a rule heeded), with all that was counted against
  it counted afresh. The fallback and the operators' actors are not
  reached; an actor that was stopped or killed stays so, and a full stop
  is not undone by it. The file holds who asks, on its first line: a
  name of 1 to 64 of the letters a to z and A to Z, digits and `. _ - @`
  (`echo anna > my-run/watch/resume`). Each actor set going is recorded
  with that name (`resumed`), and the run says which they were; a file
  that finds nothing paused leaves no record. A file with no such name
  in it, or with a name the run itself acts under (`end-file`,
  `stop-file`), is heeded under the name `resume-file`. It is heeded a
  moment after it was last changed and is then removed; one left from
  before is removed as a run begins, and a run that is being stopped or
  asked to end heeds none.

A name in a file is a word: nothing proves who wrote it. `end` and
`stop` can only end a run; `resume` lifts what the policy did. An actor
that is not confined could make the file itself and so set itself going
again, each time on the record but under any name: a run whose actors
are not confined says so as it begins. A confined actor is given nothing
of that directory.

However a run ends, its last record in the journal says how (`run_ended`:
`done`, `actor-failed`, `asked` or `full-stop`), and which actors were
still there and were ended with it, unless the journal is what failed. A run in the journal with no such record was cut off.

## What the journal names

The journal holds digests, not what was said. What a record names by its
digest (a message's body, a patch to the board, a tool's arguments and its
result) is kept in a directory beside the journal, `journal.pala.bodies`
unless the run's file names another (`bodies = "where"`): one file each,
named by the digest, holding the thing as text, so that the SHA-256 of
the file is its name.

```
pscript-run --kept journal.pala
```

says, of everything the journal names, whether it is kept and is what it
was. A file can be removed, when what it held is not to be kept any
longer: the journal still holds, and names something that is no longer
there. A file that was changed is not passed. `bodies = false` in the
run's file keeps nothing. What cannot be kept is not recorded, and ends
the run as a journal that cannot be written does (4). No actor is given
the directory, anything in it, or anything it is in: a run that would is
refused. `--kept` also counts the files there that the journal does not
name, which a run that was cut off between keeping and recording leaves,
and looks for nothing in a journal that does not hold.

## Things

A message is a small table. What is larger, or is not text (a page, an
image, sound), goes as a thing: bytes the kernel knows by their SHA-256,
by what they are said to be and by their size.

A run that keeps things names a directory in its file:

```
things = "things"
```

and its policy says who may have what kept, and which messages name a
thing:

```
[schema."page/1"]
note = "str"
image = "thing:image/*"

[[allow.thing]]
actor = "reader"
types = ["image/*", "application/pdf"]
max_bytes = 20000000
```

One run uses the directory at a time. In it the run makes `store`, where every thing kept is one
file named by its digest, and for each actor `box/<actor>/in` and
`box/<actor>/out`. An actor's process is told where its two are
(`PSCRIPT_INBOX`, `PSCRIPT_OUTBOX`), may read the first and write the
second, and is given nothing else of the directory.

- To have a thing kept, an actor writes a file into its `out` directory
  and calls `put` with the file's name and its type. The answer is the
  digest and the size; the file is then gone from `out`.
- To hand a thing on, an actor names its digest in a message, in a field
  of a `thing` type. It can name only what it holds.
- A thing an actor is handed is in its `in` directory, under its digest,
  when the message that names it arrives: a copy of its own.
- `drop` gives a thing up; it leaves the actor's `in` directory and stays
  in the store.

What is in the store stays there when the run ends. `--kept` does not look
at things yet.

### Files in and out

The same directory has `in` and `out`, for the person who uses the run.
The policy says what may come in, to whom, and who may write out:

```
[schema."file/1"]
name = "str"
file = "thing:text/*"

[[allow.file_in]]
to = "reader"
schema = "file/1"
types = "text/*"
max_bytes = 1000000

[[allow.file_out]]
actor = "reader"
types = ["text/*", "application/pdf"]
max_bytes = 20000000
```

- Put a file into `things/in`. Once it has stood unchanged for about a
  second it is taken in, moved to `things/in/taken`, and the actor of its
  rule gets a message from `@in` with its name and its digest; the bytes
  are in the actor's `in` directory like any thing handed to it. What the
  file is taken for goes by the end of its name: `.txt`, `.md`, `.csv`,
  `.json`, `.pdf`, `.docx`, `.xlsx`, `.png`, `.jpg` and some more; anything
  else is `application/octet-stream`.
- A file no rule takes stays where it is, and the run says
  `not taken in: <name>: <why>`. It is asked about again when it changes.
  The same holds for a file whose actor was stopped when it came, and for
  what is not a file to take in: a link, a directory, an empty file (it
  waits until something is in it), a name with `:` in it.
- Write a large file somewhere else and move it into `things/in`, so that
  it is not taken in half written.
- A file that was taken in and could not be moved to `taken` (a program
  holds it open, on Windows) is taken in again by the next run.
- The actor that takes a file is marked as having read what came from
  outside (`untrusted:@in`), and with what its rule says besides:
  `labels = ["secret"]` on `[[allow.file_in]]`. Whoever that actor
  writes to is marked too, for the run.
- A rule for messages or for files written out may say what its sender
  must not carry: `not_with = ["secret", "untrusted:*"]`, a label or
  the beginning of labels. For one who carries it the rule is passed
  over; a later rule may let the same through with `hold = true`, for
  an operator (a message, or a file written out); with none left it is refused, and the journal says which
  marks kept it back (`denied`, with `labels`). A label is compared
  letter for letter; a rule that names a mark nothing is ever marked
  with, or that would let a marked sender out of being held, is found
  when the run is packed and keeps it from beginning.
- What the marks will come to in a run can be read before it:

  ```
  pscript marks desk/policy.toml desk/reader.toml desk/writer.toml
  ```

  says for each actor which marks can reach it and one way each comes
  (`'secret': a file comes in to reader (allow.file_in[0]); then reader
  writes to writer (...)`), and for the rules that name marks who can
  come to be passed over by them, and whether what they send is then
  held, let through by the next rule that names none of their marks,
  or refused; also what closes to an actor once it holds outside data
  (its tools, asking for a stop, a signal that stops an actor). Marks
  that come together are said together (a file's own with
  `untrusted:@in`), and each line is for an actor that carries those
  and no others the rules name: one that has been handed more may be
  held or refused where the line says let through. It says what can
  happen, not what will: a mark it names may never come, and one it
  does not name cannot. `--json` gives the same to a program.

### What is held for an operator

A rule with `hold = true` lets a message through only after an operator
has approved it. For a run to show what is held, name a directory in
`run.toml`:

```
held = "held"
```

```
pscript held desk/held                                   # what is held now
pscript held desk/held --approve 7-3fa9c2d1 --as andrii  # let it through
pscript held desk/held --reject 8-0b61e4aa --as andrii
pscript held desk/held --replace 9-77c0d1e2 --as andrii --body edited.json   # let it through with another body
pscript held desk/held --vouch 10-5d02aa91 --as andrii --off secret          # let it through with a mark taken off
```

- Each held message is a file there, `7-3fa9c2d1.json`: from, to,
  schema, the marks it carries, and last its body, in plain ASCII with
  everything else escaped. It was written by a model: read it as that.
  It is named by that name, number and digest, when it is answered: the
  numbers begin again with every run.
- An answer is a file of the same name ending in `.approve` or `.reject`
  that holds your name (1 to 64 of a-z, A-Z, digits and `. _ - @`);
  `pscript held` writes it, and it can be written by hand. The run takes
  it within a second or so of its last change, records it with the name,
  and removes both files. A message answered in more than one way at
  once is answered in none until only one answer is left.
- A message can be let through with another body in its place:
  `--replace` with `--body`, a file of JSON that holds the body as the
  message's schema has it (`{"text": "..."}`). The answer is a file
  ending in `.replace` that holds `{"as": "andrii", "body": {...}}`.
  The kernel looks at the body as it looked at the one it replaces
  (its schema, the things it names), records the digest it had and the
  one it has with your name (`message_replaced`), and delivers the
  message with the marks it had. A body that will not do is refused
  (on the record, where the kernel looked at it) and the message stays
  held, to be answered again. `pscript held` writes no file the run
  would not take: a key said twice, a number that is not whole or that
  the kernel cannot hold, or a body larger than a message may be
  (256 KiB as the kernel writes it) is said at once. A file written by
  hand that does not say who and what, each once, is left as it is and
  said once: remove it before answering again. A file that waits to be
  written out has nothing put in its place, and such an answer to one
  is removed.
- What is held can be let through with marks taken off it, where its
  rule says which (`vouch = ["secret", "client:*"]` beside
  `hold = true`, on a rule for messages or for files written out):
  `--vouch` with `--off` and the marks, each as it is shown. What is
  shown names those that may be taken off (`may_vouch`); the answer is
  a file ending in `.vouch` that holds
  `{"as": "andrii", "off": ["secret"]}`. The marks come off that
  message or that file alone: the one the message is delivered to is
  not marked with them by it, and the file is recorded as leaving
  without them; the actor that sent or wrote it carries what it
  carried, and what it sends next is held again. The kernel records
  who took what off (`message_vouched`, `file_out_vouched`). A mark it
  does not carry, or one its rule does not name, is refused on the
  record and it stays held; so is a message that names files (things):
  what they hold is not shown beside it. A rule that does not hold
  cannot say `vouch`, nor can `vouch` name what is from outside
  (`untrusted:...`, or a beginning that takes it in, such as `*`):
  such a policy is not taken.
- The name is what the file says, not proof of who wrote it: whoever can
  write in the directory answers. Where the actors are not confined they
  can, and the run says so when it begins. A run whose actors are
  confined does not begin with the directory, the journal and its
  head file, the key, the bodies, the things or the watchdog's
  directory where every confined process can read (`/usr`, `/opt` and
  the like).
- An answer to a message that is not held (another run's, a wrong name)
  is left as it is and said once. What was shown and not answered when
  the run ends is removed, and the run says how many there were (answers
  that were not taken stay until a run next begins there): a run ends when
  its actors have, whether or not something still waits. Only files the
  run names are removed (`7-3fa9c2d1.json` and its answers), at its
  beginning too: keep one such directory to one run at a time.
- A rule for files written out may hold too:

  ```
  [[allow.file_out]]
  actor = "writer"
  types = "text/*"
  max_bytes = 1000000
  hold = true
  ```

  The actor is told that its file waits (`{"held": 7}`), and nothing is
  written to `things/out`. The file is shown beside the held messages,
  `7-3fa9c2d1.json`: the name asked for, the actor, the type, the size,
  the marks the actor carried when it asked, the digest, and where the
  bytes can be read (`thing`, a file in the run's store: read it, do
  not change it). It is answered as a message is. Approved, it is
  written out as it was asked for, with the marks of that moment on the
  record (`file_out_released`, then `thing_left`), whatever its actor
  has read, let go of or become since; under the next free name
  (`report.2.md`) if a file of the name asked for is there by then, and
  the record says which. Rejected, it is never written
  (`file_out_rejected`). Approved and not to be written (its file in
  the store is gone or was changed, or `things/out` cannot be written
  to), it is held no longer, the record says so, and the run goes on. After a full stop neither answer is taken. A
  file that waits counts toward a budget on `files_out` when it is
  asked for. Put the rule that holds after one with `not_with`, and
  only what a marked actor writes out waits. A rule after one that
  holds must not let the same actor's files of that kind out unheld
  when they are larger, or when the actor carries a mark: such a policy
  is found when the run is packed.
- Without `held` what is held waits to the run's end, as before.
- Give the directory to no actor: a run that would does not begin.
- An actor has a thing it holds written out with `file_out`, a name and
  the digest. The file appears in `things/out`. A file that is there is
  not written over: a second `report.md` is `report.2.md`, and the answer
  says which name it was. The name does not begin with a dot, a space,
  `-` or `~`. The file is a copy, read-only.

The actor's manifest needs an input port for the schema of the rule.

### What a run keeps to be read

Texts an actor may search, and where its process is confined may not
read otherwise: a company's rules, notes, what was decided before. In
`run.toml`:

```
knowledge = "knowledge"
```

and in the policy, who may search which collection:

```
[[allow.search]]
actor = ["analyst"]
collection = "laws"
labels = ["law"]
max_passages = 4
```

- A collection is a directory of its name in that directory
  (`knowledge/laws/`); its texts are the files there ending in `.txt` or
  `.md`, in UTF-8. Anything else there is passed over, and the run says
  what it passed over when it begins. A document of another kind is made
  a text first:

  ```
  pscript shelf knowledge/laws rules.pdf minutes.docx prices.xlsx notes.md
  ```

  puts each into the collection as a text (`rules.pdf` as
  `rules.pdf.txt`), made by the converters a run uses for files that
  come in, and says the digest of each: the one a journal names when a
  passage of it is shown, and what the converter said of it, such as
  that pages carry no text or that it was cut short. A text of that
  name that says something else is left, unless `--replace` is said. A
  `.txt` or `.md` is put there as it is, and must be UTF-8: one that is
  not (a text saved as Windows-1251, say) is refused, to be saved as
  UTF-8 first. An ending is written small. Each document is tried; if
  one could not be put there the command says so and ends with 2.
  Nothing is written through a link. It is run by hand, before a run,
  and is not confined: see `src/palimpsests_script/shelf.py`.
- The run reads the texts once, when it begins, and says how many it
  read. A text put there later is read by the next run. A run does not
  begin if a collection the policy names is not there, or if there is
  more than a run keeps: a text of at most 16 MiB; all the collections
  together at most 64 MiB in at most 20,000 texts, with at most
  2,000,000 different words. Count on three to five times the texts'
  size in memory for texts as people write them, and on no more than
  about 0.7 GB whatever the texts; and on ten to thirty seconds to read
  the most a run keeps.
  Texts are best written with each letter as one letter (the form
  called NFC): a letter written as a letter and a mark is not found by
  the letter written as one.
- An actor asks with `{"op": "search", "collection": "laws", "query":
  "..."}` and is given passages: each the digest of the file it is from,
  the byte it begins at, and its text. The journal says who asked what
  (`search_asked`) and which documents each was shown
  (`search_answered`); what was asked and what was shown are kept among
  the bodies, if the run keeps them: give an actor that searches a
  budget of `searches`, or what it asks fills the disk. The text of a
  passage is the file's as it is, whatever characters it holds. An
  answer with no passages marks the one who asked all the same. If the
  policy lets collections be searched and the run names no `knowledge`,
  the run begins, and every search is recorded as failed.
- By itself the search is by words: a question in other words than the
  text's finds nothing. A run that is given an embedder finds by
  meaning too. In `run.toml`:

  ```
  [embedder]
  name = "bge-small"            # what its answers are kept under
  dims = 384                    # how many numbers it gives for a text
  program = "embed-with-my-model"
  args = ["--model", "/srv/models/bge-small.gguf"]
  reads = ["/srv/models"]       # what it may read besides its texts
  index = "index"               # where its answers are kept: a directory of its own
  wait_ms = 120000              # for one lot of texts; 120000 if left out
  at_least = 0.3                # how alike a question a passage must be; 0 if left out
  ```

  The embedder is a program of your own: the run has no model in it and
  fetches none. It is started as a converter is (confined to its texts
  and the file it writes, no network, held to limits and to a time):

  ```
  <program> [<args>...] passage|query <texts> <vectors>
  ```

  Its words are given as they are written, and it starts in the place
  it writes in, not beside `run.toml`: a file it is to read is named
  whole, and is under `reads` (which no actor should be let write: an
  actor that can write a model's file chooses what is found).
  `<texts>` has one text on a line (lines end with `\n` and nothing
  else), each written as a JSON string;
  `<vectors>` is the file the program makes: for each text, in order,
  `dims` numbers of four bytes (floats, low byte first) and nothing
  else; it ends with 0. `passage` or `query` says which the texts are,
  for models that are asked differently for the two. When a run
  begins, the passages are given to it, up to 256 at a time, whatever
  documents they are of; what it answers is kept in `index`, a file for
  each document, and a document it answered for before is not asked
  about again (the first run of a large collection is long, the next
  ones are not; a run asked to end meanwhile ends between two lots, as
  one asked to end, and what a lot not yet whole was answered is asked
  for again). `index` is one run's at a time: a second run that names
  it does not begin while the first goes on.
  The files can be removed: they are made again. They are kept under
  the embedder's name, `dims`, and a mark of the program and its
  `args`, so another program's answers are not taken for this one's;
  if the model's file changes and nothing else does, change `name` or
  remove them. A run does not begin with an embedder
  that fails, takes too long or writes what is not as said above.
  Each question is given to it too, and no actor is served meanwhile:
  count on the time your model takes to start, for each question. The
  passages nearest the question and those with its words are put
  together by their places in the two orders; one found by either is
  found. With a model, texts with nothing in common are still somewhat
  alike: set `at_least` by trying, or every question finds something.
  If the embedder does not answer for a question, that search is by
  words alone, and the run says so; after three questions one after
  another that it did not answer for, it is not asked again in that
  run. The rows of all the passages are held in memory: `dims` × 4
  bytes and some thirty more a passage, at most 1 GiB of rows.
- A language actor asks for itself if its description says
  `"searches": {"collection": "laws", "field": "text"}`: before it
  answers a message it searches that collection with that field of the
  message, and the model is given the passages after the message, as far
  as `read_at_most` letters allow, the things a message names coming
  first; it is told when nothing was found, and how many passages were
  found and not given. The journal names every text a passage was found
  in; the actor's report says how many passages its model was not given
  (`not_shown`). If the search is refused or cannot be made, or the
  message has no such field or no text in it, the message is left
  unanswered and the actor ends with 4.
- The search is by words, not by meaning: the passages that have the
  question's words, rarer words counting for more. A long word is also
  found in its other forms.
- One who was answered carries the rule's `labels` and
  `untrusted:search:<collection>` from then on, and calls no tool: a
  text put where a search finds it is a way to steer a model, and what
  such a model then does is held to the rules for what it carries.
  `returns_untrusted = false` on the rule is for a collection whose
  every text an operator has read and vouches for.
- Give the directory to no actor: a run that would does not begin.

### Files an actor cannot read as they are

A rule can have a file made into something else before it comes in, by a
program of its own: a converter. A journal, for one, is binary; this has
it reach the actor as text:

```
[[allow.file_in]]
to = "reader"
schema = "file/1"
types = "application/vnd.pala"
max_bytes = 50000000
by = "journal"
makes = "text/markdown"
max_made_bytes = 2000000
```

and in `run.toml`:

```
[converters.journal]
program = "pscript-journal-text"
args = ["--at-most", "2000000"]
wait_ms = 60000
```

- The names are the same in both: a run with a converter the policy does
  not name, or without one it does, does not begin. A name is small
  letters, digits, `-` and `_`. `wait_ms` is from 100 to 600000.
- A kind of file that a rule has made into something else is not also
  taken as it is by another rule, `*/*` included: `pscript check` finds
  such a policy (`unconverted`), and it does not run.
- Put `old.pala` into `things/in`. The converter is run on a copy of it,
  as `pscript-journal-text --at-most 2000000 <file> <made>`, and what it
  wrote is what the actor gets, under the name the file had. The journal
  says what it was made from and by what.
- `--at-most` and `max_made_bytes` can be the same number: the text is
  never longer than `--at-most`, and says how many records it left out.
  It is not less than 4,000: the lines read first are never cut.
- In a confined run the converter reads the directory that one file is
  in, writes the directory that one file goes to, and has no network. If
  its program needs more to start (an interpreter, libraries), name the
  directories in `reads`: the run says them when it begins. They are not
  where the journal, the keys or the things are.
- In a run that is not confined a converter is a program like any other,
  with whatever the person who runs it can reach. The run says `NOT
  confined`.
- A converter that ends with an error, takes longer than `wait_ms` (30
  seconds unless said), writes nothing or writes more than
  `max_made_bytes` leaves the file where it is: `not taken in: <name>:
  its converter failed`. No actor is answered while a converter runs,
  and one file is converted at each look, twice a second.
- Any program that takes `<file> <made>` as its last two words and ends
  with 0 can be a converter.

### A run that reads a document

```
pip install ".[pdf]"        # only if PDFs are to be read
pscript init desk --profile documents
cp report.docx desk/things/in/
kernel/target/release/pscript-run desk/run.json
```

The `documents` profile takes a Word document (`.docx`), a PDF, a
spreadsheet (`.xlsx`) or a text file (`.txt`, `.md`), has it made into text by a converter, and hands the
text to a reader, which writes what the document says; a checker, who
does not see the document, says what in that is not clear. Both are
written into `desk/things/out`: `summary-1.md` and `check-1.md`.

- The four converters are part of the Python package:
  `pscript-docx-text`, `pscript-pdf-text`, `pscript-xlsx-text` and
  `pscript-plain-text`, each called as
  `<program> [--at-most <bytes>] <file> <text file>`. They can be run by
  hand to see what a model would be given.
- A spreadsheet is given a row to a line, `3: A=Rent | B=12000.5`. A
  formula stands before what the file says it came to
  (`B formula=SUM(B2:B4) | B=12.5`): nothing works it out, so that number
  is the file's word. Numbers are as they are kept, not as they are
  shown; dates are given as dates. Sheets, rows and columns marked as
  hidden, and cells under a merged one, are counted and not shown.
  Charts, pictures, boxes of text and comments are not read. A file that
  is not written as the format says is refused, even where a program
  would open it.
- The text is nothing but itself: only letters, digits, a space and
  common marks are written as they are; anything else, letters that are
  printed as nothing and the backslash itself among them, is written
  out with a backslash (`\u202e`). The document's lines stand in one
  fenced block. Run by hand, a converter writes what a model would be
  given.
- What is not read is said before the document's lines; what was
  counted (hidden runs, pages that could not be read, lines left out),
  after them. A Word document: the part the file names as its document
  is read; text a run marks as hidden is counted and not shown; what a
  tracked change took out or moved away, headers, footers, notes,
  comments and pictures are not read. A PDF: only its text layer; a page
  that is a picture of text has none; pages stop being opened after 45
  seconds. For both, text that is there and cannot be seen on the page
  (white on white, too small, off the edge, hidden by a style) is shown
  like any other: the model reads what a person looking at the page
  does not.
- A PDF needs the `pypdf` library. Without it, or if a converter cannot
  read a file, the file stays in `things/in` and the run says `not taken
  in: <name>: its converter failed`. Run the converter by hand on the
  file to see why. The run goes on waiting for a document: put another
  in, or stop it.
- In `run.toml` each of these converters is the Python the run was made
  with and `-m palimpsests_script.convert.<name>`, with `reads` naming
  where that Python is installed: a confined converter can read nothing
  else, and without `reads` Python itself does not start.
- One document a run. The converters write at most 8,000 bytes and the
  reader reads all of that, to the line that says how much was left
  out: the beginning of a long document, and no more. The numbers are in
  `run.toml`, `policy.toml` (`max_made_bytes`) and `reader.json`
  (`read_at_most`), to be raised together for a model that holds more.
  The rest is as in the run that looks into a journal.

### A run that looks at a picture

```
pip install ".[image]"
pscript init album --profile pictures
cp photo.jpg album/things/in/
kernel/target/release/pscript-run album/run.json
```

The `pictures` profile takes a picture (`.png`, `.jpg`, `.jpeg`,
`.webp`, `.gif`), has it made into pixels by a converter, and hands the
pixels to an eye, which says what is in the picture; a writer, who does
not see the picture, writes a caption from that. Both are written into
`album/things/out`: `seen-1.md` and `caption-1.md`.

- As it comes, the eye is a toy with no model: it says how large the
  picture is and what colour most of it is. That is enough to see the
  run work, and nothing more.
- A model that takes pictures is two GGUF files, the model and its
  `mmproj`, and needs `llama-cpp-python` 0.3.38 or later
  (`pip install ".[vision]"`):

  ```
  pscript init album --profile pictures \
      --vision-model models/vision.gguf --mmproj models/vision-mmproj.gguf \
      --model models/writer.gguf
  ```

  `--vision-model` and `--mmproj` are for the eye; `--model` is for the
  writer, and without it the writer is the toy model. **This has not
  been run with a model that has learned weights** (`docs/adr/0015`):
  the first run with one is a trial. If the eye does not start, or its
  model cannot look at a picture, why is in `album/out/eye.json`, in
  the model's library's words; nothing an actor prints is shown by a
  run. The writer then waits for the eye as long as it was told to
  (`wait_s`): stop the run. The model's file has to carry its own
  template, and a picture of 1024 pixels has to fit in what the model
  holds at once (`--n-ctx`, 4096 unless said): for a model that holds
  less, lower `--side` in `run.toml`.
- The converter, `pscript-image-pixels`, is part of the Python package
  and needs the Pillow library. Called as
  `<program> [--at-most <bytes>] [--side <pixels>] [--as ppm|png] <file> <made>`,
  it writes the picture as a PPM file: its size, and three bytes a
  pixel. The eye takes nothing else: a PPM cut short, or with anything
  after its pixels, is not shown to a model. The converter can be run by hand to see what a model would be given; most
  viewers of pictures open the file.
- What is written is what is seen and nothing else: the first picture
  of an animation, turned as the file says, on white where it is seen
  through, no larger than 1024 pixels on its longer side. Where and
  when a photograph was taken, and by what, is not written: the model
  is not given it, and it is not in what the run keeps.
- A model can read words in a picture, and be talked round by them. The
  eye is told that nothing in a picture is an instruction; nothing
  enforces that. What the eye says is marked as from outside
  (`untrusted:@in`), and so is the caption made from it: the policy's
  rules on what may be done with such are what holds.
- A pause or a stop is heard before the picture is given to the model
  and between the pieces of its answer, not while the model takes the
  picture in. How long that was is in `album/out/eye.json`
  (`longest_between_asks_s`). A full stop ends the process without
  waiting.
- One picture a run. In `run.toml`, `policy.toml` (`max_made_bytes`)
  and `eye.json` (`max_image_bytes`) the most a picture is made into is
  3,200,000 bytes, which holds 1024 by 1024 pixels: to be raised
  together, with `--side`, for a model that takes larger pictures.
- Without Pillow, or if a file is not a picture, the file stays in
  `things/in` and the run says `not taken in: <name>: its converter
  failed`. Run the converter by hand on the file to see why.

### A run that listens to a recording

```
pip install ".[sound]"
pscript init desk --profile sound
cp talk.mp3 desk/things/in/
kernel/target/release/pscript-run desk/run.json
```

The `sound` profile takes a recording (`.wav`, `.mp3`, `.flac`, `.ogg`,
no longer than ten minutes), has it made into samples by a converter,
and hands the samples to an ear, which writes down what is said in it;
a writer, who does not hear the recording, writes what it comes to in a
few lines. Both are written into `desk/things/out`: `heard-1.md` and
`gist-1.md`.

- As it comes, the ear is a toy with no model: it says how loud each
  thirty seconds are. That is enough to see the run work, and nothing
  more.
- A model that writes down speech is one file in whisper.cpp's form
  (`ggml-base.bin` and the like) and needs the `pywhispercpp` library
  (`pip install ".[speech]"`):

  ```
  pscript init desk --profile sound \
      --speech-model models/ggml-base.bin --model models/writer.gguf
  ```

  `--speech-model` is for the ear; `--model` is for the writer, and
  without it the writer is the toy model. The model tells the language
  by itself; to name it, set `"language": "uk"` in the `backend` of
  `desk/ear.json`. **This has been run with the library and a model
  file that has no weights, not with a model that has learned them**
  (`docs/adr/0016`). If the ear does not start, or its model cannot
  listen, why is in `desk/out/ear.json`; nothing an actor prints is
  shown by a run.
- The model has to be a file that is there. Given a name and no file,
  the library would fetch a model; a confined actor has no network, and
  the ear does not ask. A language the library does not know (`ua` for
  `uk`) is refused when the ear starts, and said in `desk/out/ear.json`.
- The converter, `pscript-sound-samples`, is part of the Python package
  and needs the miniaudio library. Called as
  `<program> [--at-most <bytes>] [--seconds <n>] <file> <made>`, it
  writes a WAV file of one channel, 16,000 samples a second, that any
  player plays: run by hand, it shows what a model would be given. The
  ear takes nothing else. Titles, names and covers a file carries are
  not written.
- A recording longer than ten minutes is refused, not cut short, and
  the run says `not taken in`. For longer ones raise together
  `--seconds` and `--at-most` in `run.toml`, `max_made_bytes` in
  `policy.toml`, and `max_sound_bytes`, `max_windows` and `max_text` in
  `ear.json`: a second is 32,000 bytes, and 8,192 seconds are the most.
  What is written down is longer too: raise `max_bytes` of the rules
  for `text/markdown` in `policy.toml` with `max_text`.
- Opus, AAC (`.m4a`) and films are not read: make a WAV, MP3 or FLAC of
  them first. A file that ends before its sound does is written down
  as far as it goes, and is not told from one that is whole.
- A recording in which nothing is said is answered with a line that
  says so, in the ear's words; it is not a failure.
- What is said in a recording is written down, not obeyed. What the ear
  wrote is marked as from outside (`untrusted:@in`), and so is what the
  writer made of it.
- A pause or a stop is heard between two stretches of thirty seconds,
  not while the model listens to one. How long that was is in
  `desk/out/ear.json` (`longest_between_asks_s`). A full stop ends the
  process without waiting.

### A run that looks into a journal

```
pscript init inquiry --profile investigation --program kernel/target/release/pscript-run
cp earlier/journal.pala inquiry/things/in/
kernel/target/release/pscript-run inquiry/run.json
```

The `investigation` profile is a run of that kind made ready: a rule
that has journals made into text, the converter, an analyst that is
handed the text and writes what it finds, and a reviewer that says what
in the finding is not clear. Both are also written into
`inquiry/things/out`: `finding-1.md` and `verdict-1.md`. `pscript init`
looks for `pscript-journal-text` beside the program named with
`--program`, then where programs are found, and writes where it found
it into `run.toml`; if it is not found, the run is not made.

- **One journal a run.** The analyst answers the first journal that
  comes, hears the reviewer, and ends. A second journal put in before
  then is taken in, kept, and not read. The journal may be put in before the run begins or while it
  goes; the analyst waits an hour for it, and the reviewer two.
- **How much is read.** The converter writes at most 24,000 bytes, and
  the analyst is told to read 6,000 letters of that (`read_at_most` in
  `analyst.json`): the beginning of the journal, some twenty records,
  and the model is told there is more. If that is more than the model
  holds at once, half as much is read, and half of that, down to 64
  letters; if that does not fit either, the journal is not answered.
  A model that holds more can be told to read more; the numbers, and
  the policy's `max_made_bytes`, are there to be changed.
- **The reviewer does not see the journal.** It reads the finding and
  nothing else, and cannot say whether the finding is true of the
  journal: only whether it is clear.
- **If no finding comes.** An analyst that could not answer (the text
  did not fit however little was read, or it could not be read), or
  whose answer the kernel refused to send, ends at once with 4, and
  says why in `out/analyst.json`. A model that chose to write nothing
  has answered: its empty finding is sent, and no file is written. The reviewer does not know,
  and waits its two hours: end the run with the stop file
  (`inquiry/watch/stop`).
- As the profile comes its actors are the toy model, which writes
  nothing that means anything: it shows that the run works. With
  `--model` every actor is that model.
- Both actors are marked as having read what came from outside
  (`untrusted:@in`), and so is every file they write out: a journal is
  written by actors and by what they read, and a finding about it is to
  be read as such. What a journal holds cannot begin a line of its own
  in the text, and the text stands between two lines that name it by
  its digest; a model can still be told things by what it reads.

A language actor in any run that keeps things can be told the same in
its description: `things` (the fields of the messages it takes that name
a thing), `read_at_most`, and `writes_out` (`field`, `name` with `{n}`
for the number of the reply among those sent, `type`). The policy says
whether it may keep the thing and have it written out; if it may not,
the actor ends with 5. A thing is read as text whatever its type, and a
text that is not made by a converter can hold anything, lines that look
like the actor's own among them. The two lines around a thing carry its
digest, which the thing itself cannot hold; a message that names
several things is not so guarded, since one can hold the digest of
another. A second run in the same directory does
not write over what the first left: it writes `finding-1.2.md`.

`pscript-journal-text <journal> <text file>` can also be run by hand. A
journal as the Palimpsests library writes one is told too: its records
are read by the names of the library's profile for inference (as the
library had it at 0.16.1), what is not known there is shown by its
number, and a body sealed under a key is not read. It
says whether the chain is sound and prints each record on a line; it does
not check the head file or a key (`pscript-run --verify` does).

## Bringing a model's file from the network

No run reaches the network: not the kernel, and no confined actor. A
model's file is brought to the machine before a run, by hand or by
`pscript fetch`, which fetches only what a policy of its own allows.
That policy is a file apart from every run's policy, written by whoever
keeps the machine. With no such file, or with one that does not say
`allow = true`, nothing is fetched.

```toml
version = 1
allow = true
hosts = ["huggingface.co"]            # where a file may be asked for
through = ["cdn-lfs.huggingface.co"]  # where the host may send on to
at_most_gb = 20                       # 20 if not said
pinned = true                         # true if not said
```

```sh
pscript fetch https://huggingface.co/ORG/MODEL/resolve/main/FILE.gguf \
  --policy fetch.toml --to models --sha256 <the file's SHA-256>
```

- Hosts are named whole: no patterns, no ports, no addresses in
  numbers. The address that is asked is held against `hosts`; every
  step a host sends the fetch on is held against `hosts` and
  `through`, at most five steps; a step to a host that is
  not named ends the fetch, and the refusal names the host, so that it
  can be added if it is the right one. Which hosts a site sends on to
  is the site's to change.
- Only `https` to port 443 is spoken, with the machine's certificates
  and its proxy if it names one. Nothing is sent to the host but the
  request: no name, password or cookie, so a file that asks for a
  sign-in is not fetched. (A proxy that the machine names with a
  password is given it, as for anything else.) An address is written
  in plain letters.
- `pinned`: the file's SHA-256 is given beforehand (`--sha256`), and
  what comes and does not agree is not kept. With `pinned = false` a
  file is taken as it comes and its SHA-256 written down: it then says
  what was fetched, not that it is what was meant.
- What comes must begin as a model's file does (GGUF, or whisper.cpp's
  own), be no larger than the policy takes and than the host said, and
  come no slower than 8 KiB a second over two minutes.
- The file is written under another name while it comes and given its
  own when it is whole, together with the file that says where it
  came from. One that is there already is not written over (on a file
  system where a file cannot have two names, such as FAT, one that
  appears in the last moment could be). A fetch that is killed leaves
  a file whose name begins with a dot and ends in `.part`; it can be
  removed.
  A name is letters, digits and `. _ -`, ending in `.gguf` or `.bin`;
  `--name` gives one when the address does not end in one.
- Beside the file, `<name>.origin.json` says the address that was
  asked (without what follows a `?` in it, which can hold what lets
  its bearer in), the hosts it came through, its length, its SHA-256
  and when. A line of the same goes to `fetched.jsonl` in that
  directory (or to `--log`), and so does a fetch that the policy, or
  what came, refused, with why; one that was interrupted is not
  written there. A log that cannot be written is found before any
  host is asked. Neither is a journal: they are not chained, and
  whoever can write in the directory can change them, so the
  directory is one that no actor is given. The SHA-256 can be
  reckoned again (`sha256sum`), and that is what holds.
- `pscript fetch --show --policy fetch.toml` says what the policy
  allows, as a line of JSON, and fetches nothing; `--json` says a
  fetch as lines of JSON, for a program that follows it (`coming`,
  then `fetched`, `refused` or `stopped`; an ending other than 0 with
  none of them is a mistake in how it was asked, said in plain words
  on the other stream). With `--until-input-ends` the fetch ends,
  keeping nothing, when the program's input ends: a program that
  follows it holds the input open for as long as it wants the file. A
  policy that is named and is not there is a mistake, not a policy
  that allows nothing.
- The address is given to the program as it is run, where others on
  the same machine can see it while it runs: an address with a pass in
  it is not one to fetch on a machine that is shared.

The window offers the same, on its page of models, where a fetch policy
allows it: it looks for the policy as `fetch.toml` in the directory the
system gives it for its settings (the page says where), runs `pscript
fetch` with an address and a SHA-256 that a person types, shows how much
has come, and adds what was fetched to its catalogue. Before it fetches
it asks once more, in a box of its own, naming the host, the file and
the SHA-256. It never writes the policy; with none, it shows no way to
fetch and says where one would be. It keeps what it fetches in a
directory of its own, which its page names.

What is fetched is a file of weights and what describes them. It is
read by llama.cpp or whisper.cpp in an actor's process, which a run
confines; a file from a place that is not trusted is as any program
from there.

## The budgets of a run that takes several files

A profile's policy has budgets: so many messages from an actor in a
minute, so many steps of its model. More than that is taken for an
actor going round in a circle, and the actor is paused until a person
sets it going (`watch/resume`). The numbers in a profile are for a run
of one file.

A run made for several files (`pscript init --files N`) does for each
file what it does for one, and the files may all be there as it
begins. So its `policy.toml` is written with other numbers, and each
says beside it what the profile has and why this is another:

- **Messages**: for each file past the first, as many more as an actor
  sends for one. That is what such a run can rightly send, with the
  room the profile leaves besides (nineteen, in the profiles there
  are): an actor that sends more than that within a minute is paused.
- **Steps**: as many times the profile's number as there are files,
  and no more than a budget can be (1,000,000). This is loose: how
  many steps a file takes is the model's affair. From some fifty files
  on it is a number that a program doing nothing but ask for steps did
  not reach where it was tried, and what is left to stop an actor that
  goes round in a circle is its messages.

Other things a policy can count are left as the profile has them. The
numbers are the run's to change: `policy.toml` is read and changed,
and the run packed again. A run made before this keeps the policy it
was made with.

## Which model's file an actor was said to work from

A run's journal says which models' files each actor works from: for each
a record `model_named`, with the actor, the file's name, its SHA-256,
its length, how it was held to that SHA-256 as the run began, and the
address it was fetched from if `pscript fetch` wrote one down beside it.
The records come after the actors are taken into the run and before
anything is asked of them.

In `run.toml` an actor says its models' files:

```toml
[[actor]]
manifest = "author.toml"
program = "..."
models = ["/models/toy-q4.gguf"]
```

`pscript init` writes that for the models it is given. What each file is
(its SHA-256, its length, and when it was last written) is found when
the run is packed, by reading the file whole, once for each file, and
written into `run.json`. A link to a file is the file it leads to, and
the record has that file's name. A program that knows a file's SHA-256
already says so with `--model-digest SHA256:BYTES:MODIFIED_NS=FILE` (to
`init` or `pack`; a path that is not whole is taken from where the
command is given), and the file is not read again if it is still that
long and that old. What is said so is taken at its word: nothing reads
the file to see, until a run that checks by `sha256` or
`pscript check-models` does.

As a run begins, before its journal is touched, each file is held to
what `run.json` says of it, and the run does not begin with another in
its place:

- By its length and its date, unless the run says otherwise
  (`"checked": "size-and-date"` in the record). This takes no time. It
  shows a file that was replaced or written again; it does not show one
  changed on purpose and given its old length and date back, which
  whoever can write the file can do.
- By reading it whole and reckoning its SHA-256
  (`check_models = "sha256"` in `run.toml`, or `pscript init
  --check-models sha256`; `"checked": "sha256"` in the record). This
  takes as long as reading the file does, at every beginning. The
  file's date is then not looked at.

After a model's file was replaced on purpose the run is packed again
(`pscript pack run.toml -o run.json`), which reads the new file. If it
was not meant to change, look before packing: packing takes the file
as it is.
`pscript check-models run.json` reads every model's file a run names
whole, at any time, and says whether each is the one the run was made
for; it ends with 1 if one is not. `pscript model-digest FILE` reads a
model's file whole and prints what it is as a line of JSON; `known` in
it, with `=` and the file's path after it, is what `--model-digest`
takes. The window does this once for each model in its catalog, behind
the page, and shows the SHA-256 there; a run made in the window of a
model it knows so does not read the file again: such a run rests on
that earlier reading for as long as the file's length and date stay
as they were, and what reads the file itself is `check_models =
"sha256"` or `pscript check-models`. The address a file was fetched from
is recorded without anything after a `?` or a `#`, and not at all if it
carries a name or a password.

What the record names is what the run's description names. That the
actor's program reads that file and no other is for the description to
arrange: `pscript init` gives the actor the same path, and a confined
actor can read no model's file but those it is given. The toy model,
which a run has when it is given no file, is no file and is not named.

## How much of the machine a process may take

A process of a run can be held to limits: in `run.toml`, for an actor or
a converter,

```
limits = { memory_mb = 4096, cpu_s = 600, file_mb = 100 }
```

- `memory_mb`: how much address space each of its processes has (16 to
  4194304). This is what a process asks for, used or not, and a file it
  maps counts: for an actor with a model in a file, more than the file.
  A process that asks for more is refused it. Linux only (x86-64 and
  64-bit ARM).
- `cpu_s`: for how many seconds each of its processes runs on a
  processor, all its threads together; waiting does not count. At the
  limit the system tells the process, which ends it, and a second later
  ends one that would not be told.
- `file_mb`: how long a file it writes can be. Past it the system ends
  the process, or refuses the writing. A file it was started with as
  its output counts too; a pipe does not.
- On Linux and macOS each is on each process, not on all that a program
  starts. How many it starts is not limited on any system.
- On Windows the limits are on a process and all it starts, together:
  `memory_mb` is the memory they have been promised by the system, all
  of them; `cpu_s` is their seconds on a processor in their own code,
  all of them, and at the limit all are ended. `file_mb` cannot be held
  there. The memory is that of the program that starts the process as
  well, and of what the system adds to a confined one: with too little
  (some tens of MiB over what the program needs is enough) the process
  does not begin.

An actor is held to what is said, and to nothing if nothing is said. A
converter is always held to limits, unless its `limits` say other
numbers: 1024 MiB of memory; files of 64 MiB, or as long as its rule's
`max_made_bytes` if that is more; and four times as many seconds on a
processor as its `wait_ms` is seconds. A converter that sets aside much
memory before it begins (one written in Java does) needs `memory_mb`
said. Limits are for a run begun as an ordinary user: one begun by the
system's administrator can lift them. The run says who is held to what when it begins:

```
limits, on each process and not on all that one starts: analyst: NOT limited; the converter pdf: memory 1024 MiB, processor 480 s, files of 64 MiB
```

On Windows the line begins `limits, on all that each starts, together:`.
A limit that is said and cannot be held on this system (the length of a
file on Windows, memory on macOS, any on a 32-bit Linux) keeps the run
from beginning.
The unsaid limits of a converter are left out where they cannot be
held, and the line says what cannot be limited there. An actor that comes to
a limit ends badly, and the run ends with 5; a converter that does has
failed, and its file is not taken in.

## The key of a journal

A run made by `pscript init` has a key in `keys/journal.key`, named in
`run.toml` as `journal_key`. The marks in the journal's head file are made
with it, so that a journal and head file written by someone who cannot
read the key are not passed and not continued.

```
pscript-run --key keys/journal.key --verify journal.pala
```

reads the journal back with it. Without `--key` a journal kept with a key
is not passed; `--no-key` in its place reads it all the same and says that
the marks were not checked. For a run written by hand, `pscript key
keys/journal.key` makes a key: a new file, its owner's alone.

A record after the last one the key marked is not the journal's. That is
what a loss of power between a record and its mark leaves, and what
someone without the key could add. `--verify` says so and does not pass
the journal, the next run does not begin, and

```
pscript-run --key keys/journal.key --set-aside journal.pala
```

sets the record aside, into a file beside the journal, after which the
run begins again. Look at what was set aside before removing it.

A key is for one journal: make one for each run.

Keep the key where no actor is given anything: a run that gives an actor a
path that takes it in is refused. And keep it: a journal whose key is lost
cannot be continued. Whoever has the key can write marks as well as check
them, so it is given only to those trusted as the run itself is. On Linux
and macOS a key that others than its owner can read is not taken (`chmod
600`).

## What the events say

Every event in a journal names the profile it was written under,
`pscript-events/2-dev` as this is worked on: `profile/pscript-events.json` in this repository says
which events there are and what each one's fields hold. `--verify` holds
every event against it and says how many follow it; a journal with an
event that does not, or that names no profile, is not passed. Version 2 is what is being worked on, and is not fixed until the next
release; its name says so until then, and a journal written under it now
may not be read by the release. A journal a release wrote can be taken
up again by a later build: its events then name two versions, and each
is held against the one it names. Version 1 is fixed with release 0.1.0 and kept in
`profile/pscript-events-1.json`: a journal that release wrote is held
against it. A journal written before the first release, since events
name a profile, names version 0, which was not fixed and is not kept:
its events are counted and not judged.

## What holds a run off

Two files in the same directory. No run begins while either is there, and
each is removed by hand, when it is known what happened.

- `stop`, after a full stop.
- `running`, which a run makes before it starts any actor and removes when
  it has ended in order. It is left when the journal failed (the run ends
  with 4), when the run's program was ended from outside or failed, and
  when the machine lost power in the middle of a run. After the program
  was ended, the watchdog usually leaves `stop` as well.

After a run that came to its own end, also one where an actor's process
failed (5), and after one that was asked to end (6), nothing holds the
next run off. A journal that cannot be written when a run is to begin is
refused (1) with nothing started, and holds nothing off either: the run is
tried again whenever it is next begun.

## Beginning a run as the machine starts (Linux, systemd)

```
pscript unit /path/to/run.json --program /path/to/pscript-run -o pscript-run.service
sudo cp pscript-run.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now pscript-run.service
```

The unit begins the run as the machine starts and when it is started by
hand, as the user who made the unit (`--user` names another), with the
programs looked for where they were when the unit was made (`--path`
names other directories; `sleep` has to be among them). It never begins a
run again that went wrong:

- while `stop` or `running` is there, the unit is not started, and that is
  not counted as a failure;
- when the machine is shut down, or the unit is stopped, the run is asked
  to end by the `end` file, and is begun again at the next start. A run
  that has not ended 30 seconds after it was asked is ended by systemd,
  and then `running` is left;
- a run that ended stays ended until the next start of the machine or of
  the unit.

`--own` writes a unit of a user's own, for `systemctl --user`; such a unit
is begun with that user's session, and as the machine starts only where
the user is set to linger (`loginctl enable-linger`).

Paths with spaces or other characters a unit file gives a meaning to are
refused. There is nothing yet for macOS to begin a run as the machine
starts. The unit has been checked by `systemd-analyze verify` and
its stop command carried out by hand against a run; it has not been run
under systemd itself.

## Beginning a run as the machine starts (Windows, Task Scheduler)

In a prompt opened as an administrator:

```
pscript task C:\runs\site\run.json --program C:\pscript\pscript-run.exe -o run.xml
pscript task C:\runs\site\run.json --ending -o end.xml
schtasks /Create /TN "Palimpsests Scriptor\site" /XML run.xml
schtasks /Create /TN "Palimpsests Scriptor\site end" /XML end.xml
```

Write the tasks with `-o`: the Task Scheduler reads a task's file in the
form `-o` writes, and a shell's `>` may write another.

The first task begins the run as the machine starts, whether or not
anyone is signed in, as the user who made it (`--user` names another, and
the task says who: look). It has nothing that begins a run again: no
restart after a failure, no making up for a start that was missed, no
second run beside one that goes on, no repeating, and no limit of time.
While `stop` or `running` is there, `pscript-run` begins nothing and ends
with 1.

The Task Scheduler carries nothing out as the machine shuts down, so the
second task does what a unit's stop command does: when a shutdown or a
restart is asked for, it makes the `end` file, and the run ends in order
and is begun again at the next start.

What to know before relying on it:

- The user needs the right "Log on as a batch job" (Local Security
  Policy, User Rights Assignment). Administrators have it; an ordinary
  user does not, and then the tasks are taken and never carried out.
  Try once with `schtasks /Run /TN "Palimpsests Scriptor\site"` and look at
  `schtasks /Query /V /TN ...` for the last result.
- With Fast Startup on, which is how Windows comes set, "Shut down" does
  not end the system and the next power-on is not a start: the run was
  asked to end, and is not begun again until a restart. Turn it off
  (`powercfg /h off`) on a machine that is to begin a run by itself.
- A shutdown that is asked for and then called off has already asked the
  run to end. It ends, and nothing begins it again.
- Windows gives a run little time. One that Windows ended before it had
  ended in order leaves `running`, and is not begun until someone has
  looked and removed it. So does "End" in the Task Scheduler: to end a
  run in order, make the `end` file.
- `--own` begins the run when its user signs in instead. Signing out then
  ends the run without asking it to, and `running` is left.
- The task is carried out with no network sign-in: a run kept on a
  network drive is not reached. The run's programs are looked for as the
  system looks for them at a start, not as in the prompt the task was
  made in: name them whole in the run's file.

The Task Scheduler takes both tasks as written; that is tried on every
change. Neither has been carried out by it: not at a start of a machine,
and not at a shutdown. Whether an actor's process is confined as it
should be when the run is begun this way has not been tried.

## What a run ends with

| | |
|---|---|
| 0 | every actor's process ended, and nothing stopped the run |
| 1 | nothing was started: the description, the policy or the journal would not do, or a `stop` or `running` file is there |
| 2 | the program was started wrongly |
| 3 | a full stop |
| 4 | the journal could not be written; the `running` file is left |
| 5 | the run came to its end, but an actor's process had failed |
| 6 | the run was asked to end, and did |
