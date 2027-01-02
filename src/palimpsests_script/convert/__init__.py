"""Converters: programs that make of a file something an actor can read.

Each is run by a run on one file, before the file comes in: it reads that
file, writes one text, and ends. It is a program of its own, so that
whatever the file's bytes do to the code that takes them apart happens
there, confined, and not in the kernel or in an actor that holds things.

- `pscript-docx-text`: a Word document (`.docx`) as text.
- `pscript-pdf-text`: the text layer of a PDF, with the `pypdf` library.
- `pscript-xlsx-text`: the cells of a spreadsheet (`.xlsx`), a row to a line.
- `pscript-plain-text`: a text file, with what is not text in it written out.

All write the same kind of text: see `_text`.
"""
