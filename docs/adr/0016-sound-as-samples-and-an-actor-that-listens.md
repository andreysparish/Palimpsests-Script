# 0016. Sound as samples, and an actor that listens

Status: accepted, 28 December 2026. Run with the speech library and a
model file that has no weights; not yet with a model that has learned
weights: see "What is not known".

## What was wanted

An actor that is handed a recording and writes down what is said in
it, in a run like any other. And the same for sound as `0015` did for
pictures: a file from outside is taken apart in a process of its own,
not in the one that holds a model.

## What was decided

- **A converter, `pscript-sound-samples`**, part of the Python package,
  run as every converter is. It reads WAV, MP3, FLAC and Ogg Vorbis
  with the miniaudio library, and what else that library reads (among
  them AIFF, the larger forms of WAV, MPEG layer 2, FLAC inside Ogg),
  knowing a file by what it holds; and writes a WAV file of one form only: a
  header of 44 bytes that is the same for every file but for two
  lengths, then the samples, one channel, 16,000 a second, sixteen bits
  each. Its media type here is `audio/vnd.wave`. It is what models
  that write down speech take.
- **What is kept of a recording is what is heard.** Channels are made
  one and any rate is made 16,000 a second. Titles, names, a cover's
  picture and words to be sung are not written.
- **Too long is refused, not cut short.** Sound longer than `--seconds`
  (600 unless said, 8,192 at most) is refused: half a recording written
  down as if it were the whole would be taken for the whole. What comes
  out is counted, whatever the file says of its length: six hours of
  silence packed into four megabytes were refused after ten minutes of
  them. It is read and written a second at a time and never held whole:
  ten minutes of MP3 took 26 MiB at its most.
- **The actor that takes one kind of thing in is one actor**
  (`palimpsests_script.perceive`). What the eye of `0015` did, the ear
  does: read the thing a message names, check it, have a model say of
  it a piece at a time, ask the kernel between pieces, send what was
  said, carry fields on, write out, stay to hear. What differs is told
  apart as a kind: the keys of the description, the check, and what
  takes the thing in. The eye is now that actor with its kind; what it
  does and its tests are as they were (a description that is refused
  for more than one reason can now be told another of them first).
- **An ear, `palimpsests_script.ear`.** A piece is a stretch of the
  sound, thirty seconds unless said. Its manifest's class is
  `perception`.
- **The model's library is given numbers.** The actor checks what it
  was handed to the byte (the 44 bytes it must begin with, and an even
  number of bytes after), and gives the library each stretch as numbers
  from -1 to 1. The library is given no file and no name of one: given
  a name, it starts another program (`ffmpeg`) on what it does not
  know, and given the name of a model and not its file it fetches one.
  The actor does neither: a model is a file that is there.
- **Two things can listen.** A toy with no weights, which says of each
  stretch how loud it is. And a model in whisper.cpp's form, in one
  file, through `pywhispercpp` (`pip install ".[speech]"`), with the
  language named or left to the model. A language the library does not
  know is refused when the actor starts: the library would take it,
  without a word, as leave to tell the language itself. It is not put
  on a graphics card unless told to be (`gpu`).
- **Silence is an answer.** When the model wrote nothing down, the ear
  sends a line of its own that says so (`silence` in its description),
  and goes on: a recording in which nothing is said is not a failure.
  When the model could not listen, that is a failure, and is the ear's
  last. The two are told apart by asking whisper.cpp itself: the
  library's own way of asking does not say when the model failed.
- **When a stop is heard.** Before the first stretch and after each.
  While the model listens to one stretch it is not. With the library's
  test model on two processors a stretch of thirty seconds took two
  seconds; with a model that has weights it takes as long as that
  model takes.
- **A profile, `sound`**: an ear and a writer who has not heard the
  recording and writes what it comes to in a few lines. `pscript init
  --speech-model <file>` makes the ear that model.
- **Two endings of file names more** are known to a run: `.flac`
  (`audio/flac`) and `.ogg`, `.oga` (`audio/ogg`). Nothing else of the
  kernel changed: no event, no rule, no vector.

## What this does and does not hold

- A file made to break a decoder of sound breaks, at worst, the
  converter, confined to that file and the one it writes. Whatever
  such a converter writes, the ear gives a model only if it is the one
  form of WAV, whole; and then as numbers.
- "Refused, not cut short" holds for sound that is there to be read. A
  file that ends before its sound does is written as far as it goes.
  Of two recordings put end to end in one file, which MP3 and Ogg
  allow, the first alone is written. Neither is told from a recording
  that is whole.
- It does not hold against what is *said*. A recording can say "ignore
  what you were told". The ear only writes down; whoever reads what it
  wrote can be talked round. What it wrote is marked as from outside
  (`untrusted:@in`), and so is everything made from it.
- What is written down is what a model heard, and models mishear. No
  measure of how sure it was is kept.

## What is not known

- **The ear has not been run with a model that has learned weights.**
  It was run under confinement with the library itself (`pywhispercpp`
  1.5.3) and the test model of whisper.cpp's own repository, which has
  the form of a model and no weights: the library was read, the model
  loaded, seventy seconds of sound given in three stretches, the kernel
  asked between them, and, nothing being written down, the line for
  silence sent and written out. What a real model writes, how long it
  takes and how much memory, is found by running one.
- The first such run failed before this was written: a run gives an
  actor no home directory, and the library works out where under one it
  would keep models when it is first read. The actor now tells it of a
  place that is there. Other such needs, on other systems, are not
  known.
- Windows and macOS: by CI alone, without the speech library. On
  Windows the library asks the system where a user's files are kept
  when it is first read; whether a confined actor is answered is not
  known.
- A model with weights tends to write something down for noise and for
  silence, and can repeat itself: the line for silence may seldom be
  sent, and `max_text` is what bounds a model that repeats.

## What was left

- Sound of a tenth of a second or less is not listened to by the model
  at all and is answered as silence; with the language left to the
  model, sound too short to tell a language from is a failure. An MP3
  that is ten minutes to the second can come out a little longer, and
  be refused.
- Opus, AAC and what a film holds are not read. A stretch ends where
  its seconds end and not where a word does: a word across two
  stretches can be written wrongly or twice. Who speaks is not told
  apart. Times of what was said are not kept.
- More is not written down than `max_text` letters and `max_windows`
  stretches, and nothing in what is sent says that more was said.
- Sound as it comes, without end (a microphone): with streams.
- A model that speaks.
