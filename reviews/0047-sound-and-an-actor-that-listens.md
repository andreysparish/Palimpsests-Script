# 0047. Sound, and an actor that listens

What was reviewed: the actor of `0046` that looks, made one actor for
any kind of thing with the eye a kind of it
(`src/palimpsests_script/perceive.py`, `eye/actor.py`); a converter
that makes of a sound file its samples (`convert/sound.py`); an actor
that listens, with a toy that has no weights or a model in
whisper.cpp's form (`src/palimpsests_script/ear/`); the `sound` profile
and what `pscript init` does for it; two endings of file names more in
`kernel/src/intake.rs`; the decision record `docs/adr/0016`, and what
`docs/INSTALL.md` says of it. The actor stands between a model and the
kernel and was reviewed as what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The move of the eye was read against the file as it was, and
both were run over 122 descriptions and compared. Some forty sound
files were made and put through the converter, and its memory and time
measured. The speech library (`pywhispercpp` 1.5.3) was read and run,
with the test model of whisper.cpp's own repository, which has no
weights. The fixes for what was found were seen by their author alone,
with tests for each, and run again with the library under confinement.

What held: every file the converter wrote was the one form of WAV, to
the byte; nothing a file says of itself was in it, a cover's picture
included; nothing was printed but kinds and numbers; hours of silence
packed small were refused after as many seconds as it was told to
take, in a fifth of a second; the actor takes only that form, and
gives the model's library numbers; the library printed nothing where
the kernel listens, started no other program and fetched nothing. The
move of the eye changed nothing but what is said below.

What was found, and what was done:

1. The new step of CI made its run where an earlier step of the same
   job had made one, and would have failed. *Another place.*
2. A model that could not listen was taken for one that heard nothing
   said: the library's way of asking does not say when whisper.cpp
   failed, and the actor answered with its line for silence. *It asks
   whisper.cpp itself, and a failure is one. Tests, and a run with the
   library.*
3. A language the library does not know was taken, without a word, as
   leave to tell the language itself: `ua` for `uk` would have gone
   unnoticed. `auto` worked only by being unknown. *Unknown languages
   are refused when the actor starts; `auto` is passed as the library
   means it. Tests, and a run with the library.*
4. The converter was said never to hold a sound whole, and held what
   it wrote whole: 62 MiB for ten minutes, 562 MiB for the longest it
   takes. *It writes as it reads: 26 MiB for ten minutes. What failed
   leaves no file. Tests.*
5. In the move, an eye told to be nothing (`"system": ""`) was newly
   refused, and which of several reasons a description is refused for
   was said in another order. *The first is as it was, with a test; the
   eye's own keys are looked at first, as they were.*
6. The record named four kinds of file and the converter reads more;
   "refused, not cut short" was said without what it does not cover: a
   file that ends early, and the second of two recordings in one file.
   *Said.*
7. Lesser things, all done: a pipe given as the file was waited on
   until the converter's time ran out; a name beginning with `~` was
   read by the library as someone's home; the line for silence could be
   longer than anything the actor may send; the toy's last words were
   lost at exactly as many stretches as it may say; the model was put
   on a graphics card where the library found one, unasked.

What was not done:

- **The ear has not been run with a model that has learned weights.**
- FLAC is not among the files the tests carry; it was read by hand.
- Windows and macOS: by CI alone, without the speech library.
- A stop is not heard within a stretch: the library can be told to
  break off, and is not.
- When the ear ends early the run does not; as in `0046`.
