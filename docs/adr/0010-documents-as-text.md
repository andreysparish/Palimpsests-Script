# 0010. Documents as text

Status: accepted, 26 December 2026.

## What was wanted

A person has a Word document, a PDF or a text file and wants an actor to
read it. The actor is a language model: it reads text. Whoever wrote the
document chose every byte of it, and the code that takes such files apart
is where faults are most often found.

## What was decided

- Each kind of document has a converter (`0009`): a program of its own,
  run on one file before the file comes in, confined to that file and the
  one it writes. `pscript-docx-text`, `pscript-pdf-text`,
  `pscript-plain-text`. They are part of the Python package and not of
  the kernel: a fault in one is a fault in a confined process that holds
  nothing, and a file it cannot read is a file that is not taken in.
- All three write the same kind of text, by the rule the journal's text
  has: only letters, digits, a space, listed marks and the marks written
  over a letter as they are, all else as JSON writes it with a
  backslash, the backslash itself included; the document's own lines in
  one fenced block that nothing in them can close; never longer than
  asked, and saying what was left out. A line that begins with `[` is the
  converter's own (where a page begins): a document's line that begins so
  has the mark written with a backslash.
- A text file goes the same way. Text is not given to a model as it is
  because it is called text: letters that are printed as nothing are what
  an instruction to a model is hidden in.
- A Word document is a ZIP archive with XML in it. The part read is the
  one the file names as its document, which is what a program that shows
  the file shows: not a part that only has the usual name. It is read as
  it comes, and no more of it than 64 MiB unpacked; only parts stored or
  deflated are opened, since other ways of packing are unpacked whole
  before any of it can be counted; a part with a document type
  declaration is refused, since that is where XML is made to grow without
  end or to name other files. This is written with what Python comes
  with, and needs nothing else.
- A PDF is taken apart by the `pypdf` library, which is asked for only by
  those who want PDFs read (`pip install "palimpsests-script[pdf]"`). It
  is written in Python alone, so a fault in it is an error and not a
  process doing what it will. Writing a reader of PDF here was weighed
  and not done: it would read fewer files and read them worse.
- What a converter does not do is said in the text it writes, before
  the document's lines, where a model that reads only the beginning
  still reads it: a Word document's text that a run marks as hidden is
  counted and not shown, what a tracked change took out is not shown,
  headers, footers, notes and comments are not read; a PDF's pages that
  are pictures carry no text; and for both, text that cannot be seen on
  the page for its colour, size or place, or because a style hides it,
  is text like any other. In the `documents` profile the reader reads
  all a converter writes.
- The `documents` profile is a run of that kind made ready: a reader that
  is given a document as text and writes what it says, and a checker.
  A profile names a converter of this package by its module; it is then
  run by the Python the run is made with, and may read where that is
  installed and nothing more.

## What this does not give

- Nothing bounds the memory or the time of the processor a converter
  uses, beyond the time it is given to end in (`wait_ms`): a file made to
  be costly costs until then, and files of a few megabytes were made
  that take more than a gigabyte. That waits for limits on a process.
  What bounds a PDF made to be costly is mostly `pypdf`'s own limits,
  which is why no version before 7.4 is taken.
- A converter that fails says why on its standard error, and a run does
  not keep that: the run says `its converter failed`.
- No pictures are read: no OCR. No spreadsheets: they wait for limits on
  a process, since a spreadsheet unpacks to far more than it is.
- Text that is there and cannot be seen is shown. Telling what a person
  would see on the page takes drawing the page.
- A document's text is still what its author wrote, and a model that
  reads it may do as it says. The actor that reads it is marked as having
  read what came from outside, and so is all it writes.
