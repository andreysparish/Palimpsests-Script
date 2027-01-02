# 0015. Pictures as pixels, and an actor that looks

Status: accepted, 28 December 2026. Not yet run with a model that has
learned weights: see "What is not known".

## What was wanted

An actor that is handed a picture and says what is in it, in a run like
any other: confined, asked-for stops heard, everything on the record.

A picture file is not like text. It is lengths, tables and compressed
blocks, and the code that takes such files apart is where they have done
their harm for thirty years. A model's process holds the model, which is
the most that an actor has; it should not also be where a file from
outside is first taken apart.

## What was decided

- **A converter, `pscript-image-pixels`**, part of the Python package,
  run as every converter is (`0009`): once for each file, confined to
  that file and the one it writes, held to memory and seconds (`0011`).
  It reads PNG, JPEG, WebP, GIF and BMP with the Pillow library and
  writes **PPM** (`P6`): a line that says how wide and how high, and
  three bytes a pixel. There is nothing in such a file to take apart
  wrongly. Its media type here is `image/x-portable-pixmap`.
- **What is kept of a picture is what is seen.** The first picture of a
  file that holds several; turned the way the file says it is to be
  looked at; on white where it is seen through. Where and when it was
  taken, by what, comments and the small copy of itself a file can
  carry are not written, and so do not reach the model or the journal's
  store.
- **Made smaller, never larger.** The longer side is at most `--side`
  (1024 unless said), and the whole at most `--at-most` bytes: the
  picture is halved until it is. A file that says it has more than 100
  million pixels is not opened further; nothing is taken apart into
  more than 32 million. A JPEG is read at a lesser scale, as near above
  twice `--side` as it can be, and stays under that where a PNG of its
  size is refused; not a JPEG written in passes, which is held whole in
  memory however small it is read, and is held to the 32 million as it
  stands. A JPEG kept in several runs through it and not said to be in
  passes is held whole too, and by the 100 million alone.
- **How much memory.** A converter is held to 1024 MiB, and one that
  asks for more fails with nothing written. Measured at their most,
  with `--side` 1024: a WebP of 32 million pixels that is seen through,
  793 MiB; a PNG of the same, 544 MiB; a JPEG in passes of 32 million,
  418 MiB; a JPEG of 100 million in one run, 335 MiB, and in a run for
  each colour, 694 MiB. With `--side` 8192 the PNG took 789 MiB and
  the WebP was refused for want of memory.
- **`--as png`** writes the same pixels as a PNG the converter made
  itself, for a program that does not read PPM. It is a file with
  structure again, though none of the file's own. The actor that looks
  does not take it: the model's library reads PPM (its reader was
  called with a PPM picture and gave the pixels back).
- **Sixteen bits of grey** are brought to eight. Colour profiles are
  not applied.
- **An adapter for actors, `palimpsests_script.adapter`.** What every
  actor's program does with the kernel, apart from what the actor is:
  the pipe, asking and waiting out a pause, asking before each piece of
  work whether it may be done, taking a message, sending one, reading a
  thing it was handed, having bytes leave as a file. The language actor
  was written before it and keeps its own code for the same; the pipe
  and the ways an actor ends are the language actor's, used by both.
- **An actor that looks, `palimpsests_script.eye`.** For each message
  it is handed it reads the thing the message names, asks a model its
  one question of it, and sends what the model said. It can carry
  fields of the message on (the file's name), have what it said leave
  as a file, and stay to hear what is answered. A picture it could say
  nothing of is its last. Its manifest's class is `perception`.
- **The model's library is given a whole PPM picture or nothing.** The
  library's reader, given bytes it does not know, tries them as other
  kinds of picture, as sound and as film, and for some starts another
  program (`ffprobe`) on them; it also takes a PPM of sixteen bits, and
  one with bytes after its pixels. So before a model is given anything
  the actor checks it to the byte: `P6`, a size, `255`, and exactly
  three bytes a pixel. What is anything else is not looked at, and is
  counted as a picture it could say nothing of.
- **Two things can look.** A toy with no weights, which says how large
  a PPM picture is and what colour most of it is: a run can be tried and
  tested with nothing but Python. And a model that takes pictures, in
  two GGUF files (`model` and `mmproj`), through `llama-cpp-python` and
  llama.cpp's own way of giving a picture to a model. The prompt is the
  one the model's file carries. The picture goes to the library as
  bytes, not as a file's name.
- **When a stop is heard.** The actor asks the kernel before the
  picture is given to the model, and after each piece of the answer. A
  pause or a stop is heard there. While the model takes the picture in,
  which is one call into its library, it is not: a stop that comes then
  is heard when that call returns. How long that is on a given machine
  is in the actor's report (`longest_between_asks_s`). A full stop does
  not wait for it: the kernel ends the process.
- **A profile, `pictures`**: an eye and a writer. The eye is given the
  pixels and says what is in the picture; the writer, who is not shown
  the picture, writes a caption from that. Both leave as files. `pscript
  init --vision-model <file> --mmproj <file>` makes the eye that model;
  `--model` is, as before, for the actors that write.
- **The kernel is as it was.** No event, no rule and no vector changed.
  A picture comes in by `[[allow.file_in]]` with `by` and `makes`, as a
  document does.

## What this does and does not hold

- A file made to break a picture decoder breaks, at worst, the
  converter: a process that can read that one file and write one other,
  for a bounded time, with bounded memory, and no network. Whatever
  such a converter then writes, the eye gives a model only if it is a
  PPM picture, whole.
- It does not hold against what a picture *shows*. Words in a picture,
  or a picture made to mislead a model, reach the model as pixels and
  can talk it round. The eye's description tells the model that nothing
  in a picture is an instruction; that is said, not enforced. What is
  enforced is the policy: to whom the eye may send, what, and that what
  it says is marked as from outside (`untrusted:@in`), as is everything
  made from it.
- The model's library still reads the PPM, with its own reader, in the
  model's process. For a file checked as above that is a header and a
  run of bytes of the length the header says.
- What the model said is sent as text, in any script: what is printed
  as nothing and only shapes or turns what is beside it is taken out,
  and a letter printed as a blank, or what is not text, is made a
  blank. So with what the actor carries on from the message it answers.

## What is not known

- **The eye has not been run with a model that has learned weights.**
  What was done instead: the calls were written against the installed library's
  source (`llama-cpp-python` 0.3.38: `MTMDChatHandler`, `Llama`,
  `create_chat_completion`), are held by a test that stands in for the
  library and checks what it is given, and the library's picture reader
  was called directly with a PPM. Whether a given model's template
  takes a system message and a picture together, whether a picture of
  1024 pixels fits in what the model holds at once (`n_ctx`, 4096
  unless said) beside its answer, how much memory and how long a look
  takes, are found by running it. A model whose file carries no
  template of its own is not taken by the library.
- When a model cannot look at a picture, why is in the actor's report,
  in the library's words; the actor then ends without waiting for an
  answer to what it did not send. The run does not end with it: an
  actor that waits for the eye's word waits as long as it was told to.
- Which models: what the installed `llama-cpp-python` takes with an
  `mmproj` file. None is named here as tried.
- Under confinement the model's library may want to read or write
  somewhere the actor is not let (a cache, a device for a graphics
  card). On a processor alone nothing of the kind is expected; with
  `gpu` it is not known.

## What was left

- One picture to a message, one question to a picture, and no memory of
  earlier pictures.
- Video and sound: a converter each, as here, and frames or samples as
  things. The adapter is meant for them.
- A picture as an *answer* (a model that draws), and pictures in what a
  run keeps to be read (`0014`).
- The language actor moved onto the adapter.
