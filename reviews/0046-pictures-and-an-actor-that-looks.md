# 0046. Pictures, and an actor that looks

What was reviewed: a converter that makes of a picture file its pixels
(`src/palimpsests_script/convert/image.py`); what any actor's program
does with the kernel, as a module of its own
(`src/palimpsests_script/adapter.py`); an actor that is handed a
picture and says what is in it, with a toy that has no weights or a
model that takes pictures (`src/palimpsests_script/eye/`); the
`pictures` profile and what `pscript init` does for it
(`src/palimpsests_script/starter.py`, `cli.py`); the decision record
`docs/adr/0015`, and what `docs/INSTALL.md` says of it. The kernel, its
record and the vectors are not changed. The adapter stands between an
actor and the kernel and was reviewed as what is critical is; the
second look was a lesser one.

Who reviewed: an AI reviewer, twice, on copies of the tree, who did
not write it. The first time all of it, and the calls into the model's
library read against the library's source (`llama-cpp-python` 0.3.38),
since no model that takes pictures was to hand: the names and shapes
of what is passed, what comes back piece by piece, where the library
prints. Some thirty kinds of picture file were put through the
converter, and its memory measured. The second time the fixes for what
the first found. The fixes for what the second found were seen by
their author alone, with tests for each.

What held: the converter wrote only the file it was told to, and
nothing when it failed; nothing a file says of itself was in what it
wrote (where and when it was taken, comments, a colour profile); a
file of another kind under a picture's name was refused; of a file
with several pictures the first was written; files cut short were
refused; what it printed held kinds and numbers and none of a file's
words. The calls into the model's library are the library's: the names
of what is passed, the message with a picture as bytes, the pieces of
an answer as they come. What the library prints goes where the kernel
does not listen. What the library says when it fails reaches the
actor's report and no call to the kernel.

What was found, and what was done:

1. The actor looked only at how a picture's bytes began before a model
   was given them. The model's library, given bytes it does not know,
   tries them as other kinds of picture, as sound and as film, and
   starts another program on them; it takes a PPM of sixteen bits and
   one with bytes after its pixels. The decision record said the actor
   checked. *It does now, to the byte, and so does what calls the
   library; a PNG is no longer taken by the actor. Tests.*
2. A JPEG written in passes is held whole in memory however small it
   is read: one of 200 million pixels took 1219 MiB. *Such a file is
   held to the lesser bound as it stands. A test.* The second look
   found the same of a JPEG kept in a run for each colour, which does
   not say what it is. *No file that says it has more than 100 million
   pixels is opened now (694 MiB for such a one), and the lesser bound
   is 32 million, a WebP of 40 million having taken 980 MiB of the 1024
   a converter has. The record says which bound holds which file, with
   what was measured.*
3. Sixteen bits of grey were cut off at eight: nearly all of such a
   picture came out white. *Brought to eight, to the nearest. Tests.*
4. After a picture it could say nothing of, the actor still waited to
   hear an answer, for as long as it was told to wait for anything,
   and then said that no message came. *It ends, as the language actor
   does, and says why. Tests.*
5. Why a model could not look at a picture was kept nowhere but as the
   kind of the failure, and what an actor prints is not shown by a run.
   *The library's words, written as text is, are in the actor's
   report.*
6. A message held for a person was taken for sent, and written out as
   a file. *Told apart; counted; not written out. Tests.*
7. What Pillow warns of a file was printed, with a number from the
   file in it. *Not printed. A test.*
8. `README.md` said there was no program for a document or a picture,
   and that a converter is not bounded in memory. *Corrected.*
9. What a model said was first cleaned too little (letters printed as
   blanks went through), then too much: the fix made blanks of the
   marks and signs of most scripts, and of every emoji. *Any script is
   kept; what is printed as nothing is taken out; what is printed as a
   blank, or is not text, is a blank. Tests in six scripts.*
10. Lesser things, all done: what is carried on from a message is
    cleaned as what is said is; what the model was saying is let go of
    when no more is taken, and a failure in letting go hides neither an
    answer nor a stop; a PPM is taken only written as the converter
    writes it (no leading noughts); the two files of a model are asked
    for together before anything else is; wording in the record.

What was not done:

- **The actor has not been run with a model that has learned
  weights.** What a given model's template does with a system message
  and a picture, whether a picture fits in what the model holds, and
  what the library does under confinement, are not known.
- When the eye ends early the run does not: an actor that waits for
  its word waits as long as it was told to. This is so of every
  profile, and is the kernel's to change.
- Files made to break Pillow were not tried; JPEGs in arithmetic coding
  were not measured.
- A message let through by a person later is not written out as a
  file by the actor that sent it.
- Windows and macOS: by CI alone, and the converter under confinement
  there not at all.
