# 0018. A catalog of models, and a model for each actor

Status: accepted, 29 December 2026. The catalog's reading of a file and
the making of a run from it are tried, with model files without learned
weights; the window with it has not been opened: see "What is not
known".

## What is decided

- **The window keeps a catalog of models.** A model is a file on this
  computer that the person pointed to in the system's own dialog. The
  catalog is the shell's (`models.json`, beside its other two files),
  not the page's. The files stay where they are; taking a model out of
  the catalog deletes nothing; a model whose file is gone leaves the
  catalog the next time the catalog is asked for.
- **What a model is, is read from its file, not from its name and not
  from the page.** Two forms are known: GGUF, and whisper.cpp's own
  (told from older files that begin with the same word by the numbers
  that follow it). An adapter for a model is not taken for a model.
  From a GGUF file's description are read what it is built as, what it
  calls itself, how much it holds at once, and whether it is the second
  file of a model that takes pictures or a model that makes numbers of
  text. That gives four kinds: one that writes, a picture part
  (projector), one that writes down speech, one that makes numbers for
  a search. Nothing of a model is loaded or run to find this out. The
  reading is bounded: no more than 32 MiB of a file's start, no more
  than 100,000 entries, no text longer than 64 KiB kept, whatever the
  file says of its own lengths; a file cut short is told as far as it
  was read.
- **A run is made from models of the catalog, one place at a time.**
  Each actor of a profile that writes has a place of its own; an actor
  that looks has two (its model and the picture part); an actor that
  listens has one. A place is offered the models of the kind that fits
  it and no others, or is left to the toy model. The shell makes a run
  only from files that are in its catalog, each in a place for the kind
  the shell read from it: the page's word for what fits is not taken.
  The first model that writes is put into every such place not yet
  chosen for; and the models are asked to hold no more at once than the
  least of them says it can.
- **`pscript init --model-for ACTOR=FILE`** gives one actor that writes
  a model of its own, in place of `--model`; it may be given for
  several. An actor reads its own model's file and no other actor's:
  what a run's description lets each process read follows from this.
  `pscript profiles` says which kind of model each actor is given.
- **A model that takes pictures is a model that writes, with a picture
  part beside it.** The catalog does not guess which models can be
  paired: the person puts the two together, and a pair that does not
  fit fails when the run begins, in the run's own words.

## Why

A person who has several models wants to say which of them does what,
and not to type a path for each run. Reading the kind from the file
keeps a speech model out of a place for one that writes without
trusting a file's name, and keeps the page (which is treated as one
that could go wrong) from saying what a file is.

## What is not known

- No file of a real, trained model was read: the GGUF files were ones
  written here with random weights by the library that reads them, and
  whisper.cpp's test file. Which architectures make numbers for a
  search is told by one entry (`*.pooling_type`) and by `general.type`:
  a model that has neither is taken for one that writes. So are a part
  of a model split over several files, a file with a vocabulary and no
  model, and a model that makes sound; the second file of a model that
  hears is taken for a picture part. Each fails when a run with it
  begins, and not before.
- A file that is replaced after it was added is used as it then is,
  under the name and kind read when it was added, until the catalog is
  next asked for.
- Whether a model fits in this computer's memory is not said: only its
  file's size is shown.
- The catalog does not say what a model was made from or by whom, and
  does not check a file against a known sum.

## What is left for later

Bringing a model from the network, as a policy of its own that is off
unless turned on; a sum of each file kept and written into the journal;
a model that makes numbers for a search put to use from the window;
whether a model fits in memory.
