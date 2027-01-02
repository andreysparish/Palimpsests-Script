# Waiting on the owner

Things that need a decision or an action only the repository owner can take.
Nothing here blocks work on the code.

## Decisions

| # | Question | Default taken meanwhile |
|---|---|---|
| 1 | Licence | Decided: Apache-2.0 (`LICENSE`, `NOTICE`) |
| 2 | Terms for outside contributions | Decided: the project's licence and the Developer Certificate of Origin (`CONTRIBUTING.md`) |
| 3 | Journal events: a profile of their own, or a revision of an existing one | Decided and built: a versioned profile kept in this repository (`profile/pscript-events.json`), named by every event and built into the kernel. Version 1, fixed with release 0.1.0, is kept beside the version being worked on, and a journal is held against the one it names. Not built: `--verify` says how many events follow a profile, not how many follow each; an event that names a profile this program does not have is counted and not judged, so relabelling events in a journal with no key is a way past the profile, which the output says and the exit code does not |
| 4 | Whether message bodies are always stored | Decided and built: digests in the journal; what they are digests of in a directory beside it, kept by default and removable |
| 5 | What the full stop's safe state is for a software-only run | Decided and built: every actor's process ended, nothing going out, a last record in the journal, the `stop` file left for the operator |
| 6 | What follows when a fallback actor's process ends during a run | Decided and built: a full stop, if an actor a stop reaches is still there |
| 7 | Whether a run cut off by the machine losing power begins again by itself | Decided: held off, unless the run asks to be begun again. Not built: it was written and taken out again. That the machine ended a run can only be concluded from nothing saying otherwise, and two reviews each found a way for nothing to be left to say so (review 0021). It needs a design of its own |
| 8 | Where the key for the journal's head file is kept | Decided and built for the first release: a file that no actor is given (`journal_key`). A key held by the machine's hardware is for the release after it |

## Repository settings

| # | Action | Why |
|---|---|---|
| 1 | Protect `main`: require the `ci-complete` check | So a red change cannot land |
| 2 | Allow auto-merge | So a green pull request merges without a manual click |
| 3 | Enable private vulnerability reporting | So `SECURITY.md` can point somewhere |
| 4 | Add a repository description and topics | Discoverability |

Until 1 and 2 are done, changes are committed to `main` directly and CI runs
after the fact.

## Next in the code, no decision needed

- For what a run keeps to be read (`docs/adr/0014`): a model that
  writes its own questions, and asks more than once for a message; a
  document put into a collection by a converter that is confined; a
  starter profile with a collection; what was found held against the documents
  named, afterwards, from a journal; rules that pass over an asker for
  what it carries; the passages asked about before the actors are
  started, and an asking cut short when the run is asked to end; an embedder that stays running between questions
  (each question now waits for the program to start); the record saying
  whether a search was by meaning or by words alone; index files of
  documents that are gone cleared away; an embedder run here with a
  model that learned its numbers, and `at_least` and the putting
  together of the two orders measured on Ukrainian and English texts; a model's
  note proposed for a collection and approved by an operator; a text
  changed or added while a run goes on; an index kept between runs,
  when a collection is too large to read each time; a heading told with
  the passage under it; what a file is called told beside its digest;
  words taken to their root as a language does it, and not by their
  first letters, and letters written as a letter and a mark taken for
  the letter; a search made beside the run's own loop (it is made in
  it, so that other actors wait the tenths of a second the worst one
  takes; the run says that it is alive meanwhile); a file of a
  collection opened so that nothing put in its place a moment before is
  read instead, or holds the start up (who can write in the directory
  can do that).
- For things: `--kept` does not look at the store; nothing removes from
  the store what nobody holds or what a run that was cut off left half
  made there; the kernel answers nobody while it reads a large file into
  the store, and does not hear a stop file until it has (the watchdog
  does); a budget counts how often an actor asks, not how many bytes;
  what a thing is said to be is not held against its bytes; a message
  whose thing is gone from the store stops the run each time its delivery
  is tried, until the thing is put back; the check before a run has no
  finding for a field that takes things no rule lets its senders keep;
  an operator who lets a held message through is not held to what its
  sender still holds, one who replaces it is; a thing
  is copied to each actor it is handed to, where a system that can share
  a file's blocks between copies would not have to; a confined actor can
  ask the system about names in the store and in other actors'
  directories, and on Linux watch them, and so learn that a thing of a
  digest and size is there (names that say nothing, and watching refused,
  would close it); an actor that can make a second name for a file it
  cannot read can, with luck, have the kernel read it: confinement keeps
  it from making one, which is tried from inside a confined actor on
  Linux, macOS and Windows, the last two by CI alone;
  on Windows nothing is asked of how many names a file has; where the
  flags to open a file without following a link are not known (Linux on
  other processors than the five named, other Unix systems) no thing is
  kept at all; a program of the run lying in an actor's `out` directory
  is not looked for; the name of an actor's file is refused if it would
  not be a file's name on every system, Windows included; an
  actor's `out` directory is not emptied between runs; the store's
  failing while a file is read into it is told to the actor as an error
  and recorded as a refusal, where a journal's failing ends the run.
  Not there at all: programs that turn one kind of thing into another,
  labels on things, things that come as a stream.
- For files in and out: what a file is taken for goes by the end of its
  name alone; `in` is looked at twice a second, not watched; a file that
  is still being written is told from one that is done only by its
  standing still between two looks (its length, its time of change, and
  on Unix which file it is), so a writer that stalls for a second has its
  file taken half written; a file refused because its actor was stopped
  is not tried again until it changes; nothing bounds how many files wait
  for an actor; that the kernel tells the watchdog it is alive while a
  file is read in is shown only on a machine slow enough for the silence
  to be seen; a file recorded as come in whose actor is stopped before
  it takes the message is not delivered, and nothing records that;
  `in/taken` and `out` are never emptied; a file taken in and not moved
  out of the way is not taken again in that run, and is in the next; a
  file replaced in `in` between its reading and its moving is moved
  unread; while a large file is read in or made ready to go out the
  kernel answers nobody (it tells the watchdog that it is alive); a thing
  is made ready before the kernel says whether it may leave, if as things
  stand it may, so the one asking that takes an actor over its budget has
  a copy made for nothing; the name an actor asks for is the actor's to choose within
  what may be asked, so it can end in `.exe` or be `desktop.ini`, and is
  not held to the thing's kind; nothing but a budget on `files_out` and
  the rules' sizes bounds how much an actor has written out, and a disk
  that is full ends the run as a journal that cannot be written does; a
  run cut off between the record of a thing's leaving and the file's
  being seen has the record and not the file; the check before a run has
  no finding for a rule for writing out that an earlier one hides, nor
  for a file that is for a fallback or an operator; all empty files are
  one thing, and are not taken in; on Windows a path in `out` can pass
  260 characters, and a file kept by a cloud service as a placeholder
  may not be read; a kernel used as a library with a journal that does
  not write files out records a thing as left with no file; characters
  that show as nothing or as a space and are not in the list of those a
  name may not have (fillers, the spaces other than the space itself,
  marks that choose how a sign looks) make names that look alike; ten
  thousand files under one name in `out` and the next of that name ends
  the run; on Windows a file taken in that is read-only may stay in `in`
  beside its copy in `taken`; where a file has no second names (FAT) a
  file is let be seen by moving it, which a file made there in that
  instant could be replaced by; the language
  actor in this repository does not use files yet; `pscript init` has no
  profile with rules for files.

- For the PALA-1 journal: a head that is witnessed outside the machine,
  or counted by something that cannot be turned back, so that both files
  put back to an earlier state are seen; a signature in place of the one
  secret, so that checking a journal does not take what writing it takes;
  a key held by the machine's hardware; encryption of bodies. The head
  file's marks can be made with a key that is a file.
- For the key: after a loss of power between a record and its mark the
  run waits for a hand (`--set-aside`); a design in which the mark is made
  first would not, and would cost the telling of a last record cut off
  from one that never arrived. Someone who can write only the head file
  can make the last record be set aside by spoiling its mark. A hard link
  to the key under a path given to an actor is not looked for. Whether a
  journal is one that is kept with a key is known from the run's file
  alone: read back without `--key`, a journal and head file put in its
  place that were made without a key pass, and say so. Nothing is asked
  of who owns the key's file or its directory; nothing is asked of who
  may read its file on Windows; the
  key stays in the memory of the run's program for as long as the run
  goes on, and is not wiped from it; a key cannot be changed for another
  in a journal that goes on.
- For the profile of events: it is read by the kernel in Rust and, for
  the reference, by a tool; the Python package does not carry it. Fixed
  as version 1 with these never shown in a vector or a test: an actor of
  class `tool` or `perception` in an event, and a refusal whose `call` is
  null; fourteen of the twenty-three kinds of event are held against the
  profile through the vectors alone, not through a journal a run wrote.
  A journal with no key whose events are relabelled as version 0 is
  counted and not judged, where the chain was rewritten to agree.
- For the process boundary: taking off again what a confined run on
  Windows leaves (a lock file, entries in access lists, the AppContainer's
  registration); on macOS, the system's settings narrowed to what a
  program needs; limits on the whole of what a process starts and on how
  many processes that is (what there is of limits is further down);
  a process in a namespace of its own, so that other processes are not
  there to be reached at all instead of each way to them being refused;
  how a run was confined, on its journal; seeing that a process has ended,
  while its pipes are held open, on systems other than Linux.
- For a language actor: a run with a model that has learned weights
  longer than four short messages, with another model, on a task with a
  use; a run by hand on Windows and on macOS; times on
  other machines, with a graphics processor, and with several models at
  work at once; a run with a model in a file in CI; the chat format a model expects; choosing
  tokens other than by the highest score, with the seed recorded; lists
  and tables in what a model writes; text whose letters are split across
  tokens; one model process for several actors, with a context read once
  and shared; what the model was and how it chose, on the journal; lifting
  a pause in a run, so that a paused actor goes on instead of ending after
  its wait; a message too long for the context answered in some way, not
  left; text given to the model in parts being read as it would have
  been read whole (a SentencePiece tokenizer puts a space before each
  part).
- For a run: what an operator can do while it goes on, beyond stopping
  everything and answering what is held; a limit on how long a run may take; seeing that an actor's
  process has ended before a fallback's exit is told, on systems other
  than Linux, and on Linux in the moment between its pipes closing and
  its process being seen to have ended.
- For the profiles: one that works through the board, with an actor that
  watches and may ask for a stop, once a language actor can read and
  write the board and ask for one; a profile with a human in it, once
  there is an interface for one.
- For the watchdog process: putting the report of a stop made without the
  kernel on the journal of the next run; ending processes without having to
  start one, and ending what left an actor's process group (both come with
  confinement); a start-time check of process ids on systems other than
  Linux; whether the latch was written, on the kernel's record of the stop.
- The total size of the labels on one message is not tied to the largest
  answer.
- Left open by review 0016: a second name for the journal inside a
  directory given to write, and knowing a file by what it is on Windows;
  a place in the head file that reads as zeros counting as spoilt; why the
  launcher could not confine, shown to the operator; on Windows, passing
  over only "it is there already" when an AppContainer is registered,
  saying which path's access list was left alone, and ending a process
  whose wait failed; seeing a process ended from outside on systems other
  than Linux; the wording where the watchdog's directory cannot be looked
  at.
- Tests for fixes that none notices when taken out: the catching up when
  a journal is opened again; the clearing of a place when a record is
  taken back; the second reading of the head file; removing what a failed
  making of a head file left; a `stop` file that cannot be looked at; a
  full stop while actors are being started; lines that never wait; the
  launcher making a path whole; only whole directories being taken from
  `PATH`; programs known by what they are; the one draw in the id of an
  opening.
- Left open by review 0017: counting against a budget in less than one
  look at everything kept; steps let through while
  the journal has failed and nothing has yet found out; the reference
  kernel's cost under large budgets, not measured.
- Left open by review 0018: tests for the two tools (`tools/model_run.py`,
  `tools/make_gguf.py`); a model too large to hold twice in memory while
  its file is made.
- Left open by review 0019: the check for loops takes time that grows
  with the cube of the names in a policy (minutes for a rule with fifteen
  hundred writers and readers); the vectors pin which findings a policy
  has and not their words or order, and the two kernels write a name in
  some older findings with different quotes; a loop whose messages are
  held for an operator is refused like any other.
- Beginning a run as the machine starts on macOS; the systemd unit run
  under systemd itself; the Windows tasks carried out by the Task
  Scheduler, at a start and at a shutdown, with the actors confined:
  they have only been taken by it as written. On Windows a run is asked
  to end by a second task that follows the record of a shutdown being
  asked for, and whether a run has the time to end in order before
  Windows ends it is not known; the wish is made once, so one made as a
  run begins is lost; a sign-out, and a console that is closed, end a run
  without asking; `pscript-run` does not hear Windows say that it is
  shutting down. Looked at once by an AI reviewer, with nothing run on
  Windows: what it found is in the text for Windows in
  `docs/INSTALL.md`.
- Left open by review 0020: a journal that cannot be written when a run
  is to begin is refused with nothing held off; a run asked to end gives
  its actors no time to finish what they are at; an actor's process that
  failed does not hold the next run off; a whole run whose journal fails
  is tested only where a shell can limit a file's size; that a wish to
  end waits for a full stop that is on its way, and that such a stop is
  then what the run ends by, is not reached by any test.
- A journal that had just been closed was sometimes found "in use by
  another journal" by the next opening, in tests that run beside tests
  that start processes: on macOS, and once on Linux. A process being
  started holds every open file of the program that starts it for a
  moment, and with it the lock on a journal that has meanwhile been
  closed. A journal or head file is now tried for half a second before
  it is said to be in use. That this was the cause is concluded from
  where it happened, not shown.
- Left open by review 0022: a test of a run whose journal fails on its
  last record; `--kept` over a journal with a held or a replaced message,
  which no run by `pscript-run` writes yet; that what is kept reaches the
  disk before its record is not shown by any test; what is kept is not
  encrypted, and removing it is not recorded; how much slower a run is
  for keeping, not measured.
- Left open by review 0021: a test with two fallback actors ending
  together, which the telling of earlier exits must not turn in a circle;
  the profiles run with a model that has learned weights, and whether the
  time their actors wait is enough for one.
- Left open by the second look at the language actor, its tools and the
  profiles (review 0024): a description of an actor with a name that is
  not text still ends its program with a trace, not with words; an actor
  that opens an exchange is told to "reply to" someone who has not
  written; a run that could not be made leaves the directories above it
  that were made for it; every actor of a made run may write all of
  `out`, another's report included; `tools/model_run.py` and
  `tools/make_gguf.py` have no tests; a model whose maker added a token
  for a common word reads that word as its letters; an added token of one
  character is still read as itself.
- Left open by review 0023: the mark for no records is the same for
  every journal of one key, and beside an emptied journal it passes; with
  both files removed a run begins a new journal and nothing says there
  was one; events that name another version of the profile are counted
  and not judged; `via`, `how`, `cause`, `what` and `reason` are any
  text; what a loss of power really leaves in a head file kept with a
  key was built by hand and not tried; that the opening after a failed
  write empties a spoilt place before it cuts is not reached by any test,
  nor that a failed mark is taken back only when the head file holds the
  mark before; that opening is refused for good when a mark reached the
  head file, its write said it had not, and the other place is spoilt.
- Left open by the second look at the fixes (review 0024): what a run
  owed its journal when the journal failed before a full stop is written
  after the run's last record, in both kernels; after a full stop made
  because the kernel went silent, the last record names an actor the
  watchdog had ended already; `--kept` goes by the journal alone, and
  does not say so; the numbers of the refused system calls are held
  against their own table; a path is looked at and then opened by name;
  no test reaches a journal that fails together with a full stop, a stop
  that appears while a run is being closed, a mark left after an end
  that could not be recorded.
- A look, by someone other than their author, at the fixes of review
  0024 and of rows 19 to 21 of review 0023.
- Converters (`docs/adr/0009-converters.md`), not done: a
  journal of the Palimpsests library held to the library's profile and
  not only read by its names (`pscript-journal-text` reads what its
  records say, knows the names as of the library at 0.16.1, checks
  nothing of them, and does not read a sealed body); more than one file
  converted at a time, or actors answered meanwhile; a converter on the
  way out; a record that a conversion began, or was cut off by a full
  stop; a converter collected only after the watchdog has forgotten it,
  as an actor is; the profile holding `by`, `from_digest`, `from_type`
  and `from_size` to stand all four together or not at all; `--verify` and
  `pscript-journal-text` saying the same of a journal in one place in
  the code. No test shows: that each reason the intake tells
  the kernel fits what the kernel takes; that what a converter prints goes nowhere
  (more than a pipe holds); that one file is converted at a look; that a
  converter's program does not lie where an actor writes; a converter on
  Windows or macOS run by hand.
- A language actor and things (the `investigation` profile), not done:
  a thing that is longer than the actor is told to read is read from its
  beginning and no further (no reading in parts, of its end as well as
  its beginning, no summary of the rest); how much is read is counted in
  letters and tried, not counted in the model's tokens; a thing is read
  as text whatever its type is; a thing kept and then refused on its way
  out stays held by the actor; an actor that could not answer ends, and
  those that wait for its answer are not told: they wait their time out
  (a run does not end because one actor has); more than one journal a
  run; a reply the model was cut off in is written out with no mark that
  it was; the profile run by hand with a model that has learned weights
  (it was run with the toy model, and with a network of random weights
  for the path alone), and on Windows and macOS. Not held by a test:
  the kernel pausing an actor while it has a thing kept or written out.
- What an actor carries (`docs/adr/0013-what-an-actor-carries.md`), not
  done: a mark taken off an actor, or off anything but a held message
  or file as it is let go; a message that names things vouched for
  (the things it names are not shown beside it, so the kernel refuses);
  a rule with `vouch` that is never come to found before a run; the
  fuzzer's vouching aimed at what is held (it names holds and marks at
  random, and few of its answers are taken); marks taken off and another body put in a
  message's place in one answer; what the run says of a `.vouch` file
  the kernel refused not naming the marks that would not do (the
  record does); another body put in a held message's place shown beside the one
  it replaces before it is taken (the operator writes it and the kernel
  checks it; nothing shows the two together); a body larger than a
  message may be refused by the run with no record of it in the
  journal; what the run says of a held message's answers still speaking
  of two ("both ways at once"); the name of the file `pscript held`
  writes an answer into before it has its own being one that can be
  known; an answer that proves who gave it (a name in a file is a word);
  a held thing written out under another name than was asked for, or
  shown as anything but the path of its bytes in the store; a hold that
  ends by itself after a time; a held thing's file in the store kept
  from being changed by whoever can write there (it is held against its
  digest when it is made ready to leave); the making ready of a large
  held thing, as it is let go, tried with a watchdog of a short silence;
  what is held shown anywhere but in files; a held message's file tried
  on Windows and macOS other than by the tests of the build; a bound on
  how much is shown at once (each look writes what is newly held in the
  run's own loop, which a slow disk makes long); what was shown put back
  when the directory was removed under a run; one directory kept from
  two runs at once; two names of one directory on a system that does
  not tell capitals from small letters; places an administrator of
  Windows has opened to every program; the name of a held message's
  file made of all the message and not of its body alone; an answer's
  file opened so that nothing put in its place a moment before is read
  instead (who can write in the directory can do that); a name written
  by hand in parts more than a moment apart being taken whole; the path of a held thing shown on Windows
  as the system writes it in full (`\\?\C:\...`), not tried there; a rule for files written out that is
  never come to after one that holds all the same, not said before a run; what was made ready for
  a held thing, when its approval then fails, held by no test to be given up; what
  `pscript marks` says before a run made exact (it says what one that carries what came together
  and no more meets: not every set of marks an actor can come to carry at once; for files written
  out it names the rules open to it and not the one that decides, which goes by kind and size); marks in a profile for
  `pscript init`.
- Limits on a process, not done: on Linux and macOS the whole of what a
  program starts (a control group on Linux where a user's program is
  given one); how many processes a program starts, on any system; the
  length of a file on Windows; on Windows, the job's limits run by hand
  on a machine and not only by the tests of the build; memory on macOS; memory in use and not address space; how
  many files a process writes; the limits of an actor that has a model
  worked out from the model's file; a process that came to a limit told
  apart, in the journal and in what the run says, from one that failed
  otherwise; a profile for `pscript init` that says limits for its
  actors; a run begun by the system's administrator, whose processes
  can lift their limits (nothing takes that privilege from them);
  memory on machines other than x86-64 and 64-bit ARM; on macOS, the
  test that a process cannot lift its limits, which did not pass there
  (the tests that a process is held to them did), and why. Not held by a
  test: that the limits are set after the launcher is told to start and
  before it confines itself, and what a run does where nothing can be
  limited, other than by the tests that run on such a system: a
  launcher that could not set a limit, and a converter whose launcher
  failed, are tried nowhere.
- Spreadsheets as text (`docs/adr/0012-spreadsheets-as-text.md`), not
  done: working a formula out, or checking what the file says it came
  to; numbers as they are shown; `.xls`, `.xlsb`, `.ods`; charts,
  boxes of text, comments, names of cells; rows a filter has put away
  told from rows that are shown; a formula a protected sheet hides, not
  shown; what a merged cell holds shown where its first row or column
  is hidden; every letter that looks as the mark between cells written
  out (the commonest are); a part named in other letters than it is
  kept under, read (it is refused); a sheet of more than 256 MiB shown in
  part; a workbook saved by Excel, tried (tried: made by hand, by a
  library, and one saved by LibreOffice); what Excel itself shows,
  compared (LibreOffice was).
- Documents as text, not done: pictures of text (no OCR); the headers, footers, notes and comments of
  a Word document; older Word files (`.doc`), OpenDocument, RTF, HTML,
  e-mail; telling text that cannot be seen on a page from text that can,
  text hidden by a style of a Word document among it; a `|` in a cell
  told from the edge of one; a letter of a font of signs (shown as
  `\ufffd`);
  the order of a PDF's text as the eye reads it, and its tables; why a
  converter failed kept anywhere by the run; `pscript-pdf-text` tried with
  files made to break `pypdf` (it was tried with files written by hand,
  and with a page the library was made to fail on); the `documents`
  profile run with a model that has learned weights, and on Windows and
  macOS under confinement.
- A journal of the Palimpsests library in parts: a later part read by
  itself is said to be one and its chain is not sound from its
  beginning; the parts are not read as one journal.
- `pscript-journal-text`, small things left: how wide the items of a
  WITNESS are is not laid down, and they are read at any width; a line
  cut at its limit can end inside a `\uXXXX`; where a header alone fills
  what is shown of a record, the items of the body are counted with no
  word that they are the body's; an event of more than 1 MiB is not
  shown and its line does not say what it is to its profile; a record
  the chain counts as defective is not marked on its own line; the
  header items of an opening record are not shown.
- Pictures (`docs/adr/0015`), not done: the eye run with a model that
  has learned weights, on any system, with and without a graphics card,
  and under confinement on Windows and macOS; which models it takes;
  how long a look holds a stop off, measured; more than one picture to
  a message or a question, and a second question of the same picture;
  video and sound, a converter each; a model that draws; pictures in
  what a run keeps to be read; the language actor moved onto the
  adapter; `pscript-image-pixels` tried with files made to break
  Pillow (it was tried with files that are not pictures, cut short, and
  of more pixels than it takes); HEIC and TIFF, which phones and
  scanners write; colour profiles, which are not applied: a picture in
  a wide colour space is given as its numbers stand.
- Sound (`docs/adr/0016`), not done: the ear run with a model that has
  learned weights, and on Windows and macOS with the speech library at
  all; Opus, AAC and what a film holds; stretches that end where a word
  does; who speaks, and when; a sign in what is sent that more was said
  than was written down; `pscript-sound-samples` tried with files made
  to break miniaudio (it was tried with files that are not sound, cut
  short, and too long); FLAC is not among the files the tests carry;
  sound without end, which waits for streams; a model that speaks.
- The window (`docs/adr/0017`), not done: opened by a person, on any
  system;
  the lock files of the shell's crates and of the page's packages in
  the repository; of what a run holds, in the window: messages held
  by a run the window makes (its switch holds files written out, and
  no profile holds a message), another body put in a message's place,
  marks vouched for, a held file that is no text or is longer than
  sixteen thousand letters read, or a message so long read whole
  (neither is let through from the window until it is), a file that
  waits when a run is asked to end said before it is ended, a run
  that stays open while something waits (what was written of the last
  file a run takes cannot be answered), the
  answers under a person's own name and not
  `window`, a box of the shell's own before an answer is written, a
  thing answered by its whole digest, and the window's own part of
  the way tried with a kernel (the way from a kernel that holds a file
  to the answer in its journal is tried with `pscript held`, which the
  window asks); of the installers: signing them, one for macOS, an
  AppImage and an `.msi`, the Windows one installed and tried in CI, a
  model's library built for a graphics card, the window opened from
  one by a person, the versions of the packages a bundle's Python
  carries held to a list with their digests (they are as they were on
  the day it was made, and are said in the bundle's `CARRIED.txt`), a
  notice of the licences of all that is carried (the crates, the
  page's packages, the libraries inside the Python and its packages),
  the programs a run names begun isolated as `pscript` in a bundle is,
  `pscript` in a bundle using the bundle's own kernel when begun from
  a terminal, an installer told from another by its version; what a policy lets drawn, and the schemas it names
  said in words; the topology, stops and
  budgets as
  pictures; in the window, how many exchanges a run that remembers is
  given again (it is six, as `pscript init --remember` has it with no
  number; `docs/REMEMBERING.md`), and a run already made set to
  remember or not to; the switch under a heading of its own, and not
  among the models; and of remembering itself: the record of a
  reading of the board naming what was read,
  by its digest; what is kept outliving the run; a reply held for a
  person kept when it is let go; an actor that looks or listens made
  to remember; a model of real weights given what was said before,
  to see what it makes of it; one paused actor set going alone, and not
  all that are paused; the files a run looks for in its watchdog's
  directory (`resume`, `stop`, the answers to what is held) opened so
  that nothing put in their place a moment later is read or waited on;
  a record of a `resume` that found nothing paused; a budget that
  holds an actor back until its window has room, in place of pausing
  it for a person (a run of many files has budgets made to fit it:
  its steps are then loose, and the most a budget can be in a run of
  some 170 files and more; budgets on what else is counted are not
  fitted; a run the person lets take more files than it was made for
  is not thought of);
  a model whose last piece came as the window went is kept in its
  place and is not in the catalog (it is added by hand, and fetching
  it again is refused: it is there); the fetch program can go on for
  up to a minute after the window is gone, until its host sends more
  or its wait ends; the window asks before closing when its close
  button is pressed, and not when it is made to quit some other way;
  tests of how the page follows a
  fetch, other than in a browser by hand;
  whether a model fits in memory; opening a run the window did not
  make; tests of the page in
  a browser as part of CI; macOS; a reader of the screen listened to;
  plainer words for someone new in place of the programs' own; a removed
  run put back in the list; a sign when a run ends while another window
  is looked at.

- **After the models' files are named in the journal** (`model_named`):
  the window's reading of a model's file whole is not stopped when the
  window is closed (the program that reads goes on to the end of the
  file, and what it found is lost), is not held back while a run is
  going on, and a file that could not be read is not said to be so on
  the page (it stays "not known yet" until the file is written again,
  another `pscript` is chosen, or the window is opened again); the SHA-256 the fetch program found as it fetched is not
  taken over, and a fetched file is read once more; a run made at
  once of a model just added reads the file itself while the window's
  own reading of it goes on, so the file is read twice; while a run
  is made of a model that is not known yet the page says only that
  the run is being made, for as long as the reading takes, and it
  cannot be called off; there is no way to ask on the page for a file
  to be read again;
  the record saying whether a SHA-256 was reckoned as the run was
  packed or said by whoever packed it (`--model-digest`), which is a
  change to the event; a warning when a confined actor's model is not
  among what it may read; one file of tests in which a run the packer
  made is begun by the Rust kernel (done by hand); deliberate faults
  for the packer; the
  toy model said in the record by what it is; a record of which
  program an actor is, by its SHA-256, as there is one of its models.
- **After `pscript fetch`**: the log
  of what was fetched kept as a chained journal and not as lines; a
  fetch that was cut short taken up where it stopped (closing the
  window costs what has come; it asks first, and says so); a file that asks
  for a sign-in; what is fetched looked at as a model's file before it
  is kept (the window's catalogue looks when a file is added to it).

## Not started on purpose

- The test that a long search brings no full stop
  (`kernel/tests/shelf.rs`) holds what it says only where one search
  is longer than the silence it sets: on a machine quick enough it
  would pass with the heartbeat taken out (seen once in CI, where the
  fault that takes it out was not caught; caught three times of three
  where this is written). It searches nearly all a run may keep, so
  it cannot be made longer that way: a test that does not lean on the
  machine's speed is wanted.
- **After the rule for asking a source** (`docs/adr/0024`): the
  program that asks a source, confined, with PostgreSQL first; any
  source through ODBC, as another such program; an actor that asks; a
  profile with a source, and the window's way to name one; writing to
  a source, with a person between; a date, a time and a number that is
  not whole as kinds of what an actor gives and of what stands in a
  row (they are texts now); a rule that lets an actor ask only part of
  what a source holds when it writes what it asks itself (that is the
  account's rights now, and nothing of the policy's); the window's
  page of a run showing what was asked of a source; a finding for a
  query whose text names a place it is not said to take; the fuzzer
  reaching answers to searches as it now does answers from a source
  (it says how many of each it came to).
- Funding links and any request for payment.
- Signed release builds.
