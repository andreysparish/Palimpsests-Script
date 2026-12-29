# 0049. A catalog of models, and a model for each actor

What was reviewed: the change of `docs/adr/0018`: the reading of a
model's file (`gui/core/src/models.rs`), the shell's commands for the
catalog and its check of a run's models, `pscript init --model-for` and
what `pscript profiles` says of each actor, and the page's catalog and
the places of a new run. The reader of a model's file takes whatever
file a person points to, and the shell's commands stand between a page
and the files of a computer: both were reviewed as what is critical is.

Who reviewed: an AI reviewer, once, on a copy of the tree, who did not
write it. The reader was given 27 files made to break it (lengths and
counts that lie, nesting past its limit, kinds of value that are not
there, a description longer than is read); the shell's file was
compiled and linted word for word over stand-ins with the libraries'
real signatures; the page was built, tested and driven in a browser.
The fixes were seen by their author alone, with a test for each where
one can be had.

What held: no made file crashed the reader, made it read without end,
or took memory (the worst was 0.43 seconds and 14 MB); the page cannot
put a file into the catalog, and can name nothing to `pscript init`
that is read as anything but a model's file; each actor's process is
let read its own model and no other.

## What was found, and what was done

1. **A file was opened before it was asked whether it is a file**: a
   pipe kept the reader waiting without end, and the shell held its
   catalog meanwhile, so that nothing else could use it. It is asked
   first; and the shell looks at the files with the catalog let go of.
2. **The shell took the page's word for which model fits which
   place**: it checked that a model was in the catalog, not what kind
   it was. It checks the kind it read itself.
3. **Any older model that begins with the same word was taken for one
   that writes down speech.** The numbers that follow the word are
   read, and must be whisper.cpp's.
4. **A name too long to keep, or not text, stopped the reading**, so
   that what a file said after it was not seen. It is passed over.
5. **An adapter for a model was taken for a model.** It is refused,
   and said to be one. An older word for a picture part is known.
6. **A model's own name could turn its line round** in what is shown.
   What turns a line or cannot be seen is taken out of it.
7. **Every model was asked to hold 4,096 tokens at once**, whatever it
   said it could. The models of a run are asked for no more than the
   least of them says.
8. **A run of several actors that write asked for the same model once
   for each.** The first chosen is put into every such place not yet
   chosen for.
9. **Places without an actor's name read as half a sentence**; what
   was chosen stayed when another profile was chosen; a place for a
   model could share its name with an actor called `speech`; models
   could be asked for twice at once; two models of one name were not
   told apart. Each is put right.
10. **Words**: "picture part" now names the file people are given
    (`mmproj`); "writes down speech" is "turns speech into text"; the
    Ukrainian for it no longer reads as recording sound; how much a
    model holds is said as its context.
11. **What `pscript init` printed** called the others' model "the toy
    model" when every actor had its own, and gave a path as typed.
12. **The documents** said the catalog keeps a wrong kind out of a
    place (then the page's doing alone), and that a model whose file
    is gone leaves "by itself". Both say what is so.

After the fixes: the core's 28 tests, the page's 31 and the 781 of the
Python package pass; the reader was run on real GGUF files (random
weights) and whisper.cpp's test file; a run of two actors, each with
its own model file, went to its end under the kernel, each process
confined to its own; the page was driven again at three sizes, light
and dark, with no failure of the automatic checks.

## What was not done

- No trained model's file was read: no real picture part, no real
  model for search.
- The window has still not been opened; the shell is compiled by CI.
- Left: a pipe put in a file's place between the asking and the
  opening still keeps the reader waiting; `models.json` written by
  another program of the same person is believed until the catalog is
  next asked for; a status that appears with its words may not be said
  by a reader of the screen; kinds that are taken for a model that
  writes (see the decision record).
