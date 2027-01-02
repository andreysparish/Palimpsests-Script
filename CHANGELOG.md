# Changelog

## Unreleased

The profile of events is at version 2 while this is worked on, and is not
fixed until the next release; a journal of version 1 is still read
against version 1.

- A run's journal says which models' files each actor works from
  (`docs/adr/0022-the-models-of-a-run-named-in-its-journal.md`): a
  record `model_named` for each, with its SHA-256, its name, its length
  and where it was fetched from. What a file is is found when the run
  is packed (`models` in `run.toml`; `pscript init` writes it). As a
  run begins each file is held to that, by its length and date or, if
  the run says so, by reading it whole (`check_models = "sha256"`),
  and the run does not begin if one is not what was said (the quick
  check shows a file replaced or written again, not one changed and
  given its old length and date back).
  `pscript check-models` reads them whole at any time. The profile of
  events has the new event (`pscript-events/2-dev`).
- A policy can say who may ask what of a source of records outside the
  run, a database of whoever runs it
  (`docs/adr/0024-asking-a-source-of-records.md`): `[[allow.query]]`,
  with what is asked written in the rule under a name and what the
  actor gives for it, each of a kind, or with `free = true`, by which
  the actor writes what it asks. The kernels have the calls
  (`query`, `query_free`, `query_answer`, `query_fail`), a count of
  asking for budgets (`queries`), and three events (`query_asked`,
  `query_answered`, `query_failed`, in `pscript-events/2-dev`); the
  one who asked carries `untrusted:query:<source>` from when the
  question is let through, unless the rule says that what the source
  says is not from outside. A rule can pass over one who carries a
  mark it names (`not_with`); without that, an actor that carries what
  is from outside may ask, and what it read can be in what it asks.
  An answer is held to the rule's rows and to 512 KiB. What was asked
  and what came back are among what `--kept` looks at. `pscript rules`
  and the window say these rules, a written question whole. No program asks a source yet, so no run does: this is the
  kernel's part. The policies that must be refused are spread over
  files now, as the scripts are (`kernel-malformed-NN.json`).
- The programs can be given to a person whole. `tools/bundle.py` puts
  together a bundle: a Python of its own with this package and what
  it can use, and the kernel's programs, in a directory that can be
  put anywhere and names no place. `pscript` in it is a small program
  (`pscript-py`) that finds that Python by where it is itself.
  `tools/try_bundle.py` tries a bundle moved, with nothing of the
  machine's own: its Python looks nowhere outside it, each part asked
  for loads, and a run of it is carried out and its journal holds. On
  Windows the Python `pscript` begins is ended if `pscript` is, and the
  kernel's programs carry the C runtime in themselves. The window looks first among the programs it was
  installed with, and CI builds installers of the window with a bundle
  inside (`.deb`, and a Windows installer), kept with each run to be
  fetched. They are not signed, and the window in them has been
  opened by no one yet.
- The window says what a session may do: on its page, the rules of the
  policy it carries, in words under headings (who may say what to
  whom, what comes in and goes out as files, what waits for a person,
  what is kept between answers, what stops whom). `pscript rules
  run.json` gives the policy a packed run carries, rule by rule, as
  JSON for a program to show, named by the digest the kernel prints.
  The same is said where a session is made, before it is made, and
  follows what is asked for there: `pscript rules --profile NAME`,
  with `--files`, `--remember` and `--ask-before-out` as `pscript
  init` takes them, gives the policy a run so made would carry, and
  makes nothing.
- A run can be made to ask before it writes out (`pscript init
  --ask-before-out`, with `--files` of 2 or more; in the window, a
  switch where a session is made, off until turned on): every file an
  actor would write out waits for a person, who lets it through or
  not, and one that still waits when the run ends is never written.
  A file of text that waits is listed with its text, read where the
  kernel's record says and held to the digest in that record, and so
  can be let through from the window once it has been read there.
  `pscript profiles` says which profiles can be made to (`asks_out`).
  `docs/ASKING.md`.
- What a run holds for a person is listed and answered in the window:
  each held message with who sent it to whom, its marks and what it
  says, each file that waits to be written out with what it is said
  to be, and two answers, let it through or not, recorded in the
  journal under the name `window`. Letting through is asked about once
  more, and is offered only for what is shown whole: a file that is
  no text or is long, and a message too long to be shown, are let
  through with `pscript held`, where they can be read. `pscript held --json` lists what is held
  for a program to read, opening no more files than it lists. What came of a held thing is shown in
  the conversation where its holding was. No profile holds anything
  yet: a run holds only what a policy written for it says to.
- In the window a run is called a session, in English and Ukrainian;
  the commands, the journal and the documents keep `run`.
- The window asks, where a run is made from a profile that can
  remember, whether it should: a switch, off until the person turns
  it on, that says who is then given what again, and that an earlier
  file can then colour the answers to later ones. `pscript profiles`
  names, for each profile, the actor that can be made to remember
  (`remembers`), or none.
- A run can be made to remember (`pscript init --remember`,
  `docs/REMEMBERING.md`,
  `docs/adr/0023-what-was-said-before-kept-on-the-board.md`): the
  actor that answers is given again what was said before in the run.
  It is kept by the kernel, on its board, under a rule of the policy
  that the command writes, and each change and reading of it is in
  the journal; nothing is carried in the actor's own process from one
  reply to the next. No kernel is changed. Without `--remember` each
  file is answered by itself, as before: with it, one file can colour
  the answers to those after it.
- The window asks before it closes while a model is being fetched, as
  it does while runs go on, and says what closing costs: the fetch is
  stopped, and a file that has not come whole is not kept. Told to
  keep the window open, it asks again the next time, however soon.
- A run made to take several files (`pscript init --files N`) has
  budgets that fit as many, written into its `policy.toml` with the
  reason beside each: before, such a run was paused after about
  twenty files that came within a minute (its messages), or after
  some seventeen long ones (its steps), and waited for a person, for
  no fault. A run made before this keeps the policy it was made with.
- The window has each model's file of its catalog read whole once,
  away from the page (`pscript model-digest`), shows its SHA-256, and
  hands it over when a run is made, so that making a run does not read
  the file again. A file that changed is read again. A run made of a
  model that is not known yet waits for the reading, for as long as
  the file's length calls for (it was two minutes whatever the
  length).
- A model's file can be brought from the network, under a policy of
  its own (`docs/adr/0021-a-model-fetched-under-a-policy-of-its-own.md`):
  `pscript fetch`. Off unless a fetch policy says `allow = true`; the
  policy names the hosts, whole, and every step a fetch is sent on is
  held against them; only `https`; the file's SHA-256 is given
  beforehand unless the policy says it need not be; where a file came
  from is written beside it and in a log, with what was refused. No
  run, kernel or actor reaches the network, as before. The window
  offers it on its page of models where the policy allows, with how
  much has come and a way to stop; it asks the person, in a box of its
  own, before it fetches, and never writes the policy.
- What is paused is set going again by a person
  (`docs/adr/0020-set-going-again.md`). A run looks for a file `resume`
  in its watchdog's directory, beside `end` and `stop`: it holds who
  asks, and every actor that was paused, holding or switched then goes
  on, whatever set it so, with what was counted against it counted
  afresh, each recorded with that name (`resumed`, an event the profile
  had). Before, a run in which a budget paused an actor could only be
  ended. A run whose actors are not confined says as it begins that one
  of them could write the file. The window shows which actors are paused
  and by what, and has a button for it; it asks under the name `window`.
- Things: bytes the kernel knows by their SHA-256, a media type and a size
  (`docs/adr/0007-things.md`). A rule of the policy says who may have what
  kept (`[[allow.thing]]`); a field of a schema can take a thing (`thing`,
  `thing:image/*`); a message names only things its sender holds, and the
  one it is delivered to then holds them too. A run that keeps things has
  a directory for them (`things`), with a store no actor is given and a
  pair of directories for each actor; an actor has a file kept with `put`
  and gives a thing up with `drop`. Three events more in the profile
  (`thing_kept`, `thing_given`, `thing_dropped`) and a budget on `things`.
  A policy without things has the digest it had.
- Files that come in and go out (`docs/adr/0008-files-in-and-out.md`). A
  rule says what may come in as a file and to which actor
  (`[[allow.file_in]]`), and who may have a thing written out as one
  (`[[allow.file_out]]`). A run's directory of things has `in`, where a
  person puts files, and `out`, where the run writes them; a file that
  comes in reaches its actor as a message from `@in`, marked as from
  outside; an actor has a thing written out with `file_out`, and a file
  that is there is not written over. Two events more in the profile
  (`thing_entered`, `thing_left`) and a budget on `files_out`. A policy
  without rules for files has the digest it had.
- What an actor carries (`docs/adr/0013-what-an-actor-carries.md`): a
  file that comes in is marked as its rule says (`labels` on
  `[[allow.file_in]]`), and a rule for messages or for files written out
  may name marks its sender must not carry (`not_with`, a label or the
  beginning of labels with `*`). Such a rule is passed over for one who
  carries them; a later rule may hold the message for an operator, and
  with none left the kernel refuses and records which marks kept it
  back. A policy that says nothing of marks has the digest it had.
- What a run keeps to be read, first step
  (`docs/adr/0014-what-a-run-keeps-to-be-read.md`): a rule of the policy
  says which actor may search which collection (`[[allow.search]]`), what
  one who was answered carries for it, and how many passages an answer
  may have. The kernel records who asked what (`search_asked`), holds
  the answer to the rule and records which documents the actor was shown
  (`search_answered`), or that it was not answered (`search_failed`);
  `searches` is a counter a budget can name. Three events more in the
  profile, and a denial may name a collection.
- What a run keeps to be read, second step: a run names a directory
  (`knowledge`) with a directory of texts (`.txt`, `.md`) for each
  collection its policy lets be searched, reads them when it begins,
  and answers an actor's `search` with the passages that have the
  question's words (BM25, with a long word found in its other forms),
  each named by its file's digest and the byte it begins at. No actor
  is given the directory. Nothing is added to what the kernel depends
  on.
- What a run keeps to be read, third step: `pscript shelf <collection>
  <document>...` puts a PDF, a Word document, a spreadsheet or a text
  into a collection as a text, and says its digest; a language actor
  whose description says `searches` asks the run's knowledge with a
  field of each message before it answers, and the model is given the
  passages found.
- A file written out can wait for an operator: `hold = true` on an
  `[[allow.file_out]]` rule. The actor is told the hold's number and
  nothing is written; the file is shown in the `held` directory with
  where its bytes can be read, and answered as a held message is.
  Approved, it leaves as it was asked for; rejected, it never does;
  what waits is kept by the run though its actor lets go of it. A rule
  that would let the same out unheld when it is made larger is found
  before a run, as one that would for a mark.
  Three events more in the profile (`file_out_held`,
  `file_out_released`, `file_out_rejected`). A language actor counts
  such a file as waiting (`held_out` in its report), not as a failure.
- An operator can let a held message through with another body in its
  place while a run goes on: `pscript held <dir> --replace <name> --as
  <who> --body <file>`, or a file ending in `.replace` that holds the
  name and the body. The kernel checks the body as it checked the one
  it replaces and records both digests.
- `pscript marks <policy> <actors>`: before a run, which marks each
  actor can come to carry and by what way, and what the rules that name
  marks then close, hold or leave open to it.
- An operator who vouches (`docs/adr/0013-what-an-actor-carries.md`): a
  rule that holds may say which marks an operator may take off what it
  holds (`vouch` beside `hold = true`, on `[[allow.message]]` and
  `[[allow.file_out]]`). Letting a held message or file go, the operator
  names the marks taken off (`pscript held --vouch NAME --as WHO --off
  MARK...`, or a file ending in `.vouch`): the message is delivered
  without them and the file recorded as leaving without them; the
  sender carries what it carried. What is from outside (`untrusted:`)
  is not vouched away, and a message that names things is not vouched
  for. Two events more in the profile
  (`message_vouched`, `file_out_vouched`); what is shown of what is
  held names the marks that may be taken off (`may_vouch`); `pscript
  marks` counts it in. A policy in which nothing may be vouched for has
  the digest it had.
- Finding by meaning (`docs/adr/0014-what-a-run-keeps-to-be-read.md`): a
  run may name an embedder (`[embedder]`: `name`, `dims`, `program`,
  `index`), a program of the user's own that says where texts lie. It
  is started as a converter is, confined; what it says of the passages
  is kept beside the collections and made again when it is not there;
  each question is given to it, and the passages nearest the question
  are put together with those that have its words. A run does not
  begin with an embedder that does not answer; a question it does not
  answer for is searched for by words. The kernel and its record are
  as they were. `kernel/src/run.rs` is two files (`run/kept.rs` has
  what is asked of a journal after its run).
- Pictures (`docs/adr/0015-pictures-as-pixels-and-an-actor-that-looks.md`).
  A converter, `pscript-image-pixels`, makes of a PNG, JPEG, WebP, GIF
  or BMP file its pixels and nothing else the file held (a PPM file),
  no larger than asked; it needs Pillow (`pip install ".[image]"`). An
  actor that looks, `python -m palimpsests_script.eye`, is handed such
  a picture and says what is in it: with a toy that has no weights, or
  with a model that takes pictures in two GGUF files through
  `llama-cpp-python` (`pip install ".[vision]"`). The `pictures`
  profile for `pscript init`, with `--vision-model` and `--mmproj`.
  What every actor's program does with the kernel is a module of its
  own (`palimpsests_script.adapter`). The kernel, the journal and the
  profile of events are as they were. The eye has not been run with a
  model that has learned weights.
- Sound (`docs/adr/0016-sound-as-samples-and-an-actor-that-listens.md`).
  A converter, `pscript-sound-samples`, makes of a WAV, MP3, FLAC or
  Ogg Vorbis file its samples and nothing else the file held (a WAV
  file of one form: one channel, 16,000 samples a second); it needs
  miniaudio (`pip install ".[sound]"`). Sound longer than it is told
  to take is refused, not cut short. An actor that listens,
  `python -m palimpsests_script.ear`, is handed such sound and writes
  down what is said in it, thirty seconds at a time: with a toy that
  has no weights, or with a model in whisper.cpp's form through
  `pywhispercpp` (`pip install ".[speech]"`). The `sound` profile for
  `pscript init`, with `--speech-model`. The actor that takes one kind
  of thing in is one module (`palimpsests_script.perceive`), of which
  the eye and the ear are each a kind. A run knows the endings of file
  names `.flac`, `.ogg` and `.oga`. The ear has been run with the speech
  library and a model file without weights, not with a model that has
  learned them.
- A run that takes many files, read as a conversation
  (`docs/adr/0019-a-run-that-takes-many-files.md`). An actor can be
  told which messages it answers (`answers`): the rest are heard and
  are not turns. `pscript init --files N` makes a run that takes up to
  N files, one after another, and ends when it has answered them all
  or is asked to. The window
  makes such runs, shows what was given and what came of it in one
  place with the models' text read into the page, and gives a word
  written there to the run as a text file. Each file is answered by
  itself: nothing of an earlier one is remembered. Tried with the toy
  models; `pscript profiles` says whether a profile takes text.
- A catalog of models in the window, and a model for each actor
  (`docs/adr/0018-a-catalog-of-models.md`): model files are added from
  the disk, what kind each is (one that writes, a picture part, one
  that writes down speech, one that makes numbers for a search) is read
  from the file itself, and each actor of a new run is given a model of
  the kind that fits it. `pscript init --model-for ACTOR=FILE` gives
  one actor that writes a model of its own; `pscript profiles` says
  which kind of model each actor is given. Tried with model files
  without learned weights; no trained model was read.
- A window (`gui/`, `docs/adr/0017-a-window-beside-the-kernel.md`): a
  program beside the kernel that makes a run from a profile in three
  questions, begins it, shows what it prints as sentences, takes files
  for it, shows what it wrote out, asks it to end or stops it in full,
  and has its journal checked. Of a run it writes the two files a run
  looks for and the files a person gives it, and it opens only the runs
  it made. English and Ukrainian, light and dark. A core in Rust that
  is tested and was run against the real programs, a shell (Tauri 2)
  that CI compiles, and a page that was driven through whole runs in a
  browser; the window itself has not been opened yet.
  A new command, `pscript profiles`, prints the profiles as JSON.
- Fixed, on Windows: the launchers of a run's confined actors changed
  the access list of the same places at the same time, and one actor
  could be left without what it was given and fail when it began. They
  now take turns (a lock file among the user's local application data).
  The release 0.1.0 has the fault: a run of two or more confined actors
  on Windows can, now and then, have one of them fail at its start.
- The project is named Palimpsests Scriptor (it was Palimpsests
  Script). The programs, the packages and the event profile keep their
  names (`pscript`, `pscript-kernel`, `pscript-events`).
- An operator answers what is held while a run goes on: a run that
  names a directory (`held` in `run.toml`) shows each held message there
  as a file and takes a file of the same name ending in `.approve` or
  `.reject`, holding the operator's name, as the answer; `pscript held`
  shows what is held and writes answers.
- A run whose actors are confined does not begin with its journal, head
  file, key, bodies, things, watchdog's directory or what is held in a
  place every confined process can read (where the system keeps its
  programs); a place named through a link to what is not there yet is
  taken as where the link leads.
- Limits on a process (`docs/adr/0011-limits-on-a-process.md`), on
  Linux and macOS: an actor or a converter can be held to so much
  memory, so many seconds on a processor and files of such a length
  (`limits` in `run.toml`), each process by itself. A converter is held
  to limits whatever its run says. `pscript-launch --limit`. The run
  says who is held to what when it begins. On Windows, through a job:
  memory and seconds on a processor, on a process and all it starts
  together; not the length of a file. On Linux and macOS not on the
  whole of what a program starts.
- Spreadsheets as text (`docs/adr/0012-spreadsheets-as-text.md`):
  `pscript-xlsx-text`, with what Python comes with. A row to a line,
  each cell as its column and what it holds; a formula before what the
  file says it came to, not worked out; dates as dates; what is marked
  as hidden, and cells under a merged one, counted and not shown; a
  file not written as the format says, refused. The `documents` profile takes a
  spreadsheet.
- Documents as text (`docs/adr/0010-documents-as-text.md`): three
  converters in the Python package, `pscript-docx-text` (a Word
  document, with what Python comes with), `pscript-pdf-text` (the text
  layer of a PDF, with the `pypdf` library: `pip install ".[pdf]"`) and
  `pscript-plain-text` (a text file). Each writes text that is nothing
  but itself, in a fenced block, never longer than asked, and says what
  it did not read. The `documents` profile for `pscript init`: a reader
  is given a document as text and writes what it says, a checker says
  what in that is not clear. A profile can name a converter of this
  package by its module.
- `pscript-journal-text` reads what the records of a journal of the
  Palimpsests library say, by the names of the library's profile for
  inference: sessions, model loads, tool calls and their outcomes, counts
  over a window, incidents and what was done about them, keys destroyed.
  What it does not know is shown by its number, what is not as long as
  the profile has it is said to be so, the items of a header and of a
  body are told apart, and an item that is there twice is marked; a
  sealed body is not read. What stands in a journal beside a run's own
  events is counted record by record and said in the line read first:
  the library's events, sealed ones, records of kinds a run does not
  write, records of a format not known, and a run's events mixed with
  any of these.
- A language actor in a run that keeps things reads the things a
  message names in the fields it is told name them (`things`), as text,
  up to `read_at_most` letters and less if the model holds less, and
  can have what it wrote leave the run as a file (`writes_out`). An
  actor that could write no reply to a message now ends there, and does
  not take the next; one whose reply did not leave as a file ends with
  5.
- The `investigation` profile for `pscript init`: a journal put into
  `things/in` is made into text, an analyst reads it and writes what it
  finds, a reviewer who has not seen the journal says what in the
  finding is not clear, and both are written into `things/out`.
  `pscript init` looks for the programs a profile needs beside the one
  named with `--program`.
- Files made into something else before they come in
  (`docs/adr/0009-converters.md`). A rule for files may name a converter
  (`by`, with `makes` and `max_made_bytes`); the run is given a program
  under that name (`[converters.<name>]`), and runs it once for each such
  file: confined to the file and the one it writes, with no network, for
  no longer than it is given. What it made is what comes in, and
  `thing_entered` says by what and from what. A converter that fails,
  takes too long or makes too much is a file not taken, on the record,
  as told (`file_told`). A kind of file that one rule has made into
  something else, no other rule takes as it is (`unconverted`). A policy
  without converters has the digest it had.
- `pscript-journal-text`: a journal, of a run or of the Palimpsests
  library, told as Markdown. The first converter, and a program a person
  can run by hand.
- The vectors' one file of checks and refusals is several: the checks
  spread over files as the scripts are (`kernel-checks-NN.json`), and
  what must be refused or read in `kernel-refused.json`.

## 0.1.0 (26 December 2026)

The first release. The profile of events is fixed as version 1
(`pscript-events/1`); journals written since events name a profile and
before this release name version 0. Run by hand with a model that has
learned weights on Linux
(`docs/measured/0002-a-run-with-a-learned-model.md`); on Windows run by
CI alone, and on macOS by CI when it has a machine for it, which is not
one of its gates.

- Kernel against stub actors: typed messages, shared board, tool-call
  authorisation, stop requests, operator actions over held messages.
- Policy as data, with a pre-run check.
- Full manual stop that latches and does not depend on the journal.
- Labels on data from outside that follow it through messages, the board and
  tool results.
- Stops that only escalate; signals gated by the policy; budgets counted
  before the action they bound.
- `pscript check` and `pscript demo`.
- The kernel in Rust (`kernel/`), with `unsafe` forbidden. The Python kernel
  stays as the reference.
- Scripts of kernel calls as shared vectors: both kernels must give the same
  outcomes, journal and final states. Random scripts are run through both.
- Numbers in data crossing the kernel are 64-bit integers; nesting is bounded;
  the words of a refusal are fixed; the `float` schema type is gone. All so
  that a record and a digest are the same in every language.
- A budget's window is whole milliseconds: `window_ms` replaces `window_s`.
- The first call of an actor that is not running is recorded.
- What a full stop cut short during a journal outage is recorded when the
  next run starts.
- A full stop is never refused over a name that cannot be recorded.
- A journal that writes PALA-1 records (`kernel/src/pala.rs`): one chain per
  file, a `BOOT` record at each opening, the file locked while in use, a
  reader that checks the chain and the bodies and tells a torn tail from
  damage.
- The process boundary (`kernel/src/wire.rs`, `kernel/src/broker.rs`): each
  actor is a process reaching the kernel over its own pipes, and a call is
  the call of whoever's pipe it came in on. Operator actions are not on the
  wire. Processes follow the kernel's stops.
- A request that cannot be read as a call is a denial on the record.
- The watchdog as a process of its own (`kernel/src/watch.rs`,
  `pscript-watchdog`): a file named `stop` stops every actor's process
  without the kernel and is the latch that outlives every process; a kernel
  that is silent, gone or unreadable is stopped the same way; a kernel that
  loses its watchdog stops everything itself and sets the latch.
- A journal takes its own file up again after a failed write
  (`PalaJournal::reopen`, `Kernel::repair_journal`); a failed write takes
  back what it put in the file.
- A whole last record with a damaged length is damage and is not cut; room
  for a record whose bytes never arrived is a torn tail; an empty file left
  by a crash can be begun as a journal.
- A file of scripts with a key given twice, or a number past 1e300, is
  refused by both readers; a whole number too large for 64 bits is read as a
  fraction by both.
- A stop rule on a signal that carries `over` or `window_ms` is a finding of
  the pre-run check.
- What an operator puts in place of a held message must be no larger than a
  message may be.
- A process that ends without the kernel having ended it is an `actor_exit`
  on the record, in both kernels, and its actor is held stopped: it is not
  stopped again, switched to, or counted in a full stop. An exit the journal
  could not take, or one after a full stop, is recorded when the journal is
  back or the next run starts.
- A new run starts a process for every actor that has none, and with a
  watchdog a new watchdog, which will not serve while the `stop` file is
  there. A closed broker starts nothing more.
- A kernel that has been reset after a full stop stays ready when a call
  reaches it before the next start.
- The journal reads a last record that arrived only in part, with zeros for
  the rest, as a torn tail.
- A stop whose latch could not be written holds the broker until it is; a
  process whose group could not be signalled is tried again and stays the
  watchdog's until then.
- A whole run as one program, `pscript-run`: policy, actors as processes, a
  PALA-1 journal in a file, the watchdog. `pscript pack` turns a run written
  as TOML into the table it takes. `examples/hello` is a run to try.
- Every actor's program is started through `pscript-launch`, which holds it
  back until the watchdog has its process. When the kernel is gone, broken
  or silent, the watchdog ends everything, also what a full stop left
  running.
- The record of an exit says how the process ended. A run whose actor ended
  by itself with a failure ends with 5.
- An actor that takes no answers any more is not cut off for that: what it
  sent is dealt with until its side closes.
- A run checks what can be known before it touches the journal; programs
  are looked for on the operator's `PATH`; an actor's process starts in the
  description's directory; the run's output never holds the run up.
- A journal taking up its own file never cuts below what it wrote whole.
- The journal keeps its head in a file of its own, written after every
  record: a tail cut off between records, another journal in its place, or
  a journal whose head file is gone, is not continued, and `--verify` says
  so. `--give-head` gives a journal begun without a head file one, and
  `--no-head` reads a journal alone. The id of each opening of the journal
  takes in the system's randomness.
- An actor's process is confined by the operating system on Linux
  (`confine/`, Landlock and a seccomp filter): it reads the system's
  programs, its own program and the paths in `reads`, writes the paths in
  `writes`, makes no socket and does not reach other processes. A run on
  Linux is confined unless it says `confine = "none"`; one that says
  `confine = "required"` does not begin where there is no way. A path given
  to an actor may not take in the journal, its head file or the watchdog's
  directory. This changes what a run on Linux does: one whose actors read
  or write files beside it must name them, and on a kernel older than 6.2,
  or with Landlock off, a run must say `confine = "none"` to begin.
- A `stop` file that cannot be looked at, other than for not being there,
  counts as a stop.
- An actor's process is confined on macOS too, by the system's sandbox: its
  program is started through `sandbox-exec` with a profile that names what
  it may read, run and write and refuses the rest. A run on macOS is
  confined unless it says `confine = "none"`.
- An actor can ask the kernel before each step of its own work (`step`). A
  step that may be taken is not recorded; it is counted, so a policy can
  bound it (`budget = "steps"`), and a paused or stopped actor is told when
  it asks. In both kernels, the vectors and the fuzzer. What is counted
  against a budget is kept only for an actor a rule can stop, and only as
  long as that actor's own rules look back.
- An actor that is a language model (`palimpsests_script.language`,
  `pscript-language-actor`): it asks before every pass over its model, writes each
  message under the grammar of its schema so that the kernel can always
  read it, and takes the highest-scored token the grammar allows. With a
  model that has no weights, for trying it without one, and the
  Palimpsests library's backend over llama.cpp for a model in a file
  (`palimpsests-script[native]`). Example: `examples/language`.
- `pscript pack --reads PATH` names what every actor may read besides its
  own, such as where Python packages are installed.
- An actor's process is confined on Windows too: its program runs in an
  AppContainer, which is allowed the paths given to it and nothing else of
  the user's, and no network. The paths are opened to it by an entry in
  their access lists, which stays. A run on Windows is confined unless it
  says `confine = "none"`.
- Confinement on Linux refuses more: shared memory, semaphores and queues
  by number as well as by name; changing the priority or disk class of all
  of a user's processes at once; a session or process group of its own, so
  that what a confined actor starts cannot leave what a stop ends.
- An actor's process ended from outside by the signal the kernel itself
  ends with is recorded as that, not as ended by the kernel, and the run
  fails (Linux).
- An exit told to a kernel before any start, or after one that failed, is
  recorded by the next start that works.
- On Windows each actor has an AppContainer of its own, though its program
  and paths be another's.
- A tail is not set aside without the head file while that lies beside the
  journal. Making a head file never writes through what lies under the
  name it is first written as. A journal path that is a pipe is refused,
  not waited on.
- A language actor can leave a report when it ends (`report` in its
  description): how it ended and why, and how long its passes over the
  model took. How many tokens it reads in one pass can be set
  (`read_at_once`).
- `tools/model_run.py` runs two language actors on a model in a GGUF file
  under the kernel with one command and says what was measured;
  `tools/make_gguf.py` makes a model file of a given shape with weights
  drawn at random. What was measured with them is in `docs/measured/`.
- The check before a run finds loops that go through the board: an actor
  writes an area, another reads it and passes something on, by a message
  or by an area of its own, round to the first. One is refused
  (`unbounded-board-cycle`) unless a budget is on one of its passes: on a
  sender's messages, a writer's writing (`board_patches`) or a reader's
  reading (`board_reads`). In both kernels and the vectors.
- The check for loops of messages is stricter: a loop is refused when no
  sender in it is under a `messages` budget. Before, a budget on any actor
  of a group that can message each other was taken to cover every loop in
  the group, also one that did not go through that actor.
- A run can be asked to end in order, by an `end` file in the watchdog's
  directory: every actor is stopped on the record, the processes are
  ended, and the run ends with 6. Nothing is latched, so it may be begun
  again; that is for a machine being shut down, where a full stop is not
  what is meant.
- While a run goes on, the file `running` is in the watchdog's directory:
  made before any actor is started, removed when the run has ended in
  order. No run begins while it is there. So a run whose journal failed,
  whose program was ended or failed, or that was cut off by the machine
  losing power, holds the next one off until someone has looked.
- `pscript unit` writes out a systemd unit that begins a run as the
  machine starts and never again after it went wrong: it is not started
  while `stop` or `running` is there, and stopping it asks the run to end.
- `docs/INSTALL.md`: building, a first run, stopping, beginning a run as
  the machine starts, and what a run ends with. A `build` workflow builds
  the programs for Linux, Windows and macOS and the Python package, and
  keeps them as its artifacts; nothing is published.
- Licence: Apache-2.0 (`LICENSE`, `NOTICE`). Outside contributions are taken
  under it and the Developer Certificate of Origin (`CONTRIBUTING.md`).
- A fallback actor's process that ends while an actor a stop reaches is
  still there stops everything: a full stop made by the kernel, in both
  kernels, with the watchdog told and its latch set.
- When a fallback actor's process ends, actors whose processes had ended
  already are told to the kernel first.
- A language actor reads 8 tokens at once unless told otherwise (it was
  32), and may be told of several actors to send to, in turn.
- Profiles, which are policies to begin from with their actors: `pair`,
  `pipeline`, `hierarchy`. `pscript init` makes a run ready from one, for
  the toy model or a model in a file, and can begin it.
- What the journal names by its digest is kept beside it: a message's
  body, what an operator replaced it with, a patch to the board, a tool's
  arguments and its result, one file each, named by the digest. Kept
  before the record is written; what cannot be kept is not recorded, and
  that is the journal failing. `bodies` in a run's file names the
  directory, or says `false`. `pscript-run --kept` says what of what a
  journal names is there and is what it was.
- A run's last record, `run_ended`, says how it ended: `done`,
  `actor-failed`, `asked`, `full-stop`. In both kernels (`end_run`).
- After a full stop a run leaves nothing running: the fallback and operator
  actors are ended as it closes, and it ends at once. It used to hold them
  until they ended by themselves.
- A key for the journal's head file: with `journal_key` in a run's file,
  every mark in the head file carries the HMAC-SHA-256 of it under that
  key, and a head file written without the key is refused, by the run that
  would continue the journal and by `pscript-run --key <file> --verify`.
  A journal kept with a key is not read back without it unless `--no-key`
  says so. A record after the last one the key marked is not taken for
  the journal's: it is set aside with the key before the journal goes on.
  No actor is given the key. `pscript key` makes one, and
  `pscript init` makes one with every run. The head file's form changed
  with it; one made before is not read.
- A profile of events with a version, `profile/pscript-events.json`: which
  events there are and what each one's fields hold. Every event a run
  writes names it (`"profile": "pscript-events/1"`), and `--verify` holds
  every event against it, and does not pass a journal with an event that
  names no profile: a journal written before this is not passed. Version
  1, fixed with this release.
- `pscript task` writes out a task for the Windows Task Scheduler that
  begins a run as the machine starts and has nothing that begins it again,
  and with `--ending` the task that asks the run to end when the machine
  is shut down.
- A second look at the fixes of reviews 0016 to 0023 (review 0024). What
  it changed: the places a run keeps its own things in are named without
  `..`; a token a model's maker added is a mark, with no text, and its
  written form in a text is read as letters; a run whose end could not be
  recorded leaves its mark; a `stop` file that appears while a run is
  being closed is a full stop; the mark in a head file's other place
  counts only if it is the mark before the newest, and with a key a head
  file is begun once the journal's first record is written.
