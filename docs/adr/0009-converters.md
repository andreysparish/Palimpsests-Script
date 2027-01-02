# 0009. Files made into something else before they come in

Status: accepted.

## Context

A file comes into a run as it is (`0008-files-in-and-out.md`). That serves
text. It does not serve a file an actor cannot read as it stands: a journal
of a run, which is binary; later a PDF, a document, a spreadsheet.

Reading such a file is work on bytes that came from outside, by code that
is large and has been wrong before. It is not the kernel's work, and not
an actor's: an actor that parses the file is one more thing a hostile file
can take hold of, with everything that actor holds and may send.

## Decision

- A rule for files that come in may name a **converter**: `by` (a name:
  small letters, digits, `-` and `_`, beginning with a letter or a digit,
  at most 64), `makes` (one media type, not a pattern) and
  `max_made_bytes` (from 1 to what a thing can be). All three, or none. A file its rule takes is then not
  what comes in: what the converter made of it is. The rule's `types` and
  `max_bytes` are asked of the file as it came; the schema's `file` field
  is asked of what is made, and `max_made_bytes` of its size.
- The kernel runs nothing. It is told of both by whoever read the file in:
  what was made (digest, type, size) and what it was made from (digest,
  type, size). It finds the rule by what the file came as, and refuses: a
  file whose rule names a converter and that was not made into anything; a
  file that was made into something and whose rule names none; another
  type than `makes`; more than `max_made_bytes`. `thing_entered` then also
  says `by`, `from_digest`, `from_type` and `from_size`. Only what was
  made is held; what it was made from is on the record by its digest and
  is not kept. A refusal names the file as it came.
- A kind of file that one rule has made into something else, no other
  rule takes as it is. The first rule that fits is the one that counts,
  and which one fits goes by a file's size, which its author chooses: a
  journal small enough for a rule for `*/*` would come in unread by the
  converter. Such a policy is found before a run (`unconverted`) and does
  not run. Two rules that both have the kind made into something else,
  for different sizes, are as before.
- What the kernel is told and does not judge (`refuse_file`: a converter
  failed, took too long) is recorded as told: `denied` with `what` as
  `file_told`, where the kernel's own refusal of a file says `file`. The
  reason is a line of plain text of at most 200 bytes, about a file named
  and typed as a file is.
- A converter is a program the run is given under that name
  (`[converters.<name>]` with `program`, and if wanted `args`, `wait_ms`,
  `reads`). The policy and the run name the same converters: a run that
  lacks one the policy names does not begin, and neither does one given a
  converter no rule names.
- It is run once for each file, as `<program> <args…> <file> <made>`: the
  file is a copy in a directory of its own, and it writes one file,
  `made`, into another. The two are in a place made for this one
  conversion, under a name nothing that ran before can have known, and
  the place is cleared when the conversion is over: what one converter
  left, a file or a process, has no part in the next. The converter is
  started as an actor's process is: through the launcher, known to the
  watchdog, so that a full stop ends it. In a confined run it reads the
  one directory (and what `reads` names: where its own program lies, on
  top of what the system needs to start any program), writes the other,
  and has no network and no reach to other processes. It is started in
  the directory it writes, with no environment and no input, and what it
  prints goes nowhere.
- What `reads` names is held to what an actor may be given: not the
  journal, its head file or key, the watchdog's directory, or the
  directory of things, nor anything around them. A converter's program
  is one of the run's: no actor is given the place it lies in to write.
- What it made is taken only if it is a file of its own: not a link, and
  where the system counts a file's names, not a second name for a file
  that lies elsewhere.
- It has `wait_ms` to end (30 seconds unless said; from a tenth of a
  second to ten minutes).
  One that ends with anything but 0, does not end in time, writes nothing,
  or writes more than the rule allows, is a file not taken: `denied`, from
  `@in`, with the reason. What was left of earlier conversions is cleared
  when a run begins, no more of it at once than a set amount.
- One file is converted at a time, and no actor is answered meanwhile. The
  kernel says it is alive while it waits, while it copies, and while it
  clears a place away: no more than twenty thousand files of it at once,
  and what is more than that, or cannot be removed, is left where it is
  and said. After one conversion the run looks to everything else it
  looks to, the files that stop or end it among them, before the next.
- No conversion is begun for an actor that is not there to take what
  would be made. That refusal is told (`file_told`): the kernel was asked
  and nothing came in.
- The first converter is `pscript-journal-text`: a journal of a run, or
  of the Palimpsests library, told as Markdown: whether its chain is
  sound, and each record on a line. It reads the chain as the kernel's own
  check does. The records of a journal of the library are read by the
  names of the library's profile for inference; nothing of them is
  checked against it, what is not known is shown by its number, and a
  body sealed under a key is not read. What a journal holds beside a
  run's own events is said in the line with the verdict: events of the
  library, sealed bodies, records of the library's kinds beside a run's
  events, records that were not read, records of a format not known, and
  records of a run's kinds that hold what a run does not put there (a
  header that is not that of the record the journal was opened with, a
  header that says the body is sealed, an opening with a body). A journal
  of the library alone, all of it read, has no such line: its chain is
  sound, and the events say it was held to no profile. What is said of a
  record in brackets is written after what it holds and is never cut
  away; a kind or a profile's name that is not made of what names are
  made of stands in quotation marks. A body of more than 1 MiB is not
  read to be shown, and one of more than 16 MiB is counted as the check
  of the chain counts it. It does not look at the head file or a key, and says so:
  a journal cut off between two records reads as sound to it. Where
  events are not as their profile says, the line with the verdict says
  that too. It ends with 0 whatever it found: the text is what says it.
  What a journal holds was written by actors and by what they read, so
  the text is made to be nothing but itself: only letters, digits, a
  space and listed marks are printed as they are, and all else as JSON
  writes it with a backslash; the records stand in a fenced block that
  no record can close; a record is one line of bounded length; and the
  whole is never longer than it was asked to be (`--at-most`).

## What follows

- What reaches an actor from a file it could not read is text, of a size
  the policy bounds, made by a program that held nothing and could reach
  nothing. It is still from outside and is marked so. A converter can be
  made to write anything the file's author likes: it lowers what a
  hostile file can do to the parser, not what the text can say to a model.
- `makes` is what the policy declares, and nothing looks into what was
  written to see that it is that: a converter said to make text can write
  any bytes, and they come in called text. The kernel's refusals of
  another type and of too much hold whoever tells it; in a run the intake
  tells it the rule's own type and has read no more than the rule allows.
- A policy with no converter has the digest it had, and its journal reads
  as before.
- A slow converter holds every actor for as long as it runs. Bounded by
  `wait_ms`; a run that takes many large files will feel it.
- The journal says that a file came in made, or was not taken. It does
  not say that a conversion began, or that one was cut off by a full
  stop: the watchdog's report names `@convert` among what it ended.
- Where the system cannot keep a confined process in its group (macOS,
  Windows: see `0003`), a process a converter left behind can go on, with
  the reach its converter had: the one place of its own conversion,
  which no later conversion uses. Unconfined, it is a program of the
  person's left running.
- A converter that ends as it is seen to end is collected a moment before
  the watchdog is told to forget it; for an actor the order is the other
  way. For that moment the watchdog holds an id that is no process's.
- In a run that is not confined a converter is a program of the person's
  like any other, with what that person can reach. The run says so when
  it begins.
- What a converter may use of the machine besides time (memory, the size
  of what it writes while it writes it) is not bounded yet: the file is
  read up to the limit after the converter ended.

## Not chosen

- **Converting inside the kernel.** Parsers in the one program that must
  not fail.
- **An actor as converter.** It would hold things, have ports and budgets
  and a place in the topology, all to run once on one file; and its
  output would be one more message to judge, where here it is the file.
- **Converting on the way to each actor.** The same file would be made
  into something else once for each reader, and what a reader got would
  no longer be one thing with one digest.
