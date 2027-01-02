# 0031. Documents as text

What was reviewed: the converters for Word documents, PDFs and text
files (`src/palimpsests_script/convert/`), the `documents` profile and
the starter's naming of a converter by its module
(`src/palimpsests_script/starter.py`), their tests, the decision record
(`docs/adr/0010-documents-as-text.md`), the documents and the CI step.

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change; then a second, on the fixes. Each ran what it claims:
documents of their own making through the converters, on Python 3.13
and 3.12; the same documents drawn by LibreOffice, to see what a person
is shown (Microsoft Word was not to hand); 20,000 random texts through
the writer of the text, twice; some 200,000 damaged PDFs and 139,000
damaged Word files; mutations of the source against the tests; the
profile from end to end, confined, on Linux. Nothing was run on Windows
or macOS, nor with a model that has learned weights.

The fixes to the second look's findings were seen by their author
alone.

What held from the first: the text is never longer than asked, has one
fenced block that nothing in a document closes, no line of a document
begins as the converter's own lines do, and what is not on the list of
letters and marks is written out.

| # | Finding | What was done |
|---|---|---|
| 1 | High. A Word file of 2.5 KB took 3 GB of memory on Python 3.12: a part packed with bzip2 or LZMA is unpacked whole before any of it is counted | Fixed. Only parts stored or deflated are opened, as Word writes them |
| 2 | High. The part read was the one with the usual name, not the one the file names as its document: a model could be given one document and a person shown another | Fixed. The part the file names is read; a file that names none, two, one outside itself, or one that is there twice, is refused; the part is to be a Word document |
| 3 | Medium. What is not read was said at the end of the text, past where a model that reads only the beginning stops | Fixed. Said before the document's lines; counts after them. In the profile the reader reads all a converter writes |
| 4 | Medium. A mark of what a run was before a change of its looks hid text that is shown; a mark in a style, or in a run within a run, did not hide; the mark of a paragraph's end was counted as hidden text | Fixed: a run is hidden by its own properties as they stand now. Second look: that fix let the properties of a part within a box of text hide the box, and put the count of cells out, so that the rest of a document was lost. Fixed again: where the parts of a document stand in each other is counted the same way in and out, whatever is hidden, and what is held at the end is said. Hidden by a style is not found: said in the text and in `DEFERRED.md` |
| 5 | Medium. A document in the standard's strict form came out empty | Fixed |
| 6 | Medium. Failures the converters did not expect ended them with a trace, some in the file's own words | Fixed. A line that says what kind of failure it was, never what the file said of itself |
| 7 | Medium. One long line early in a document left the text empty | Fixed: the last line there is room for is cut to the room. Second look: a megabyte of blanks, or of short lines within one paragraph, lost what came after without a word. Fixed: blanks after blanks are not held, a break within a paragraph is a line of the text at once, and a text file's lines end in any of the three ways lines end |
| 8 | Medium. Files of a few megabytes took more than a gigabyte and many seconds; a PDF of 4 KB took longer than a converter is given | The PDF converter stops opening pages after 45 seconds and says so. The rest waits for limits on a process: in the decision record with the numbers. No `pypdf` before 7.4 is taken, since what bounds a costly PDF is mostly its own limits |
| 9 | Second look, high. What a file says twice, for programs of two kinds, was read once, and the choice could be made to differ from a person's program | Both are read: the model is not shown less than a person may be, and the text says so |
| 10 | Second look, medium. Shown to the model and not to a person: a formula's letters in a hidden run, the code of a field, text in no paragraph | Fixed |
| 11 | Low. Text lost or changed: a hyphen that does not break, a formula's letters, what a tracked change moved away shown, a letter of a font of signs | Fixed; the last is shown as a mark for what cannot be said |
| 12 | Low. Marks written over a letter were written out, so that some scripts could not be read; a backslash in a document could not be told from the converter's own | Fixed: such marks are written as they are, those that are not seen excepted; a backslash is written out. Second look: a few more marks that are not seen, and such a mark before `[`: fixed |
| 13 | Low. A PDF locked with no password was refused; a text file in UTF-16 came out as noise; a text half written was left; the heading named the file by its digest in a run | Fixed; the heading names no file |
| 14 | Low. A `|` in a cell is not told from the edge of one; a run within a hidden run is shown or not by its own word, on which programs differ | `DEFERRED.md`; the second is said in the code |
| 15 | Mutations the tests let through, 24 of 37 the first time and 13 of 21 the second | Tests added for each that was not the same program; the author's own 22 afterwards were all caught |

What was run at the end: the tests of both kernels (none of this changes
them), the converters' tests on Python 3.13, the reviewers' documents
through the fixed converters, and the `documents` profile from end to
end, confined, on Linux, with a Word document, a PDF and a text file.
