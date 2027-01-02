# 0034. Spreadsheets as text

What was reviewed: the converter of spreadsheets
(`src/palimpsests_script/convert/xlsx.py`), what it shares with the
others (`_text.py`: `cell`, `Text.row`; `docx.py`: the reading of a part
of an archive, now told what kind of file it reads), its tests
(`tests/test_convert_xlsx.py`), the `documents` profile taking a
spreadsheet, and the documents (`docs/adr/0012-spreadsheets-as-text.md`).

Who reviewed: an AI reviewer, on a copy of the tree, who did not write
the change; then a second, on the converter as it was after the first's
findings, which was most of it written anew. Each ran what it claims:
files made by hand to break it, some thousands made at random and
others spoilt at random, files written by a library and the same saved
again by LibreOffice, each given to LibreOffice to see what a person
is shown; time and memory under the limit a converter has; changes of
single lines of the source against the tests. On Linux. Nothing was
opened in Excel: what is said of Excel is from what is known of it.

The fixes to the second look's findings were seen by their author
alone.

What held from the first: nothing a cell, a formula or a sheet's name
holds was taken for a line of the converter's, a second cell, a second
row or a formula; the text was never longer than asked; 18,000 spoilt
files gave no failure that was not one line and no file; nothing
outside the archive was read.

| # | Found | What was done |
|---|-------|---------------|
| 1 | A cell under a merged one, which no program draws, was given | A sheet is read twice; such cells are counted and not shown |
| 2 | A value that is not of the kind its cell says (text in a cell of yes or no, of an error, of a number) was given as text; two values in a cell were joined; text within a value's own element was given | A cell holds one value of its kind, or the file is refused |
| 3 | `hidden=" 1"` was not hidden; heights and widths near nothing were shown; cells past the last column and rows past the last row were read | Marks are read with their blanks, or refused; too low or too narrow is hidden; past the sheet is refused |
| 4 | A row of 16,384 cells of long text took more than its converter's time, from a file of 2 KB | Past the length of a line a row's cells are not looked into |
| 5 | The code of a format, made long, took time by the square of its length | A code longer than any is, is no date |
| 6 | Many stretches of hidden columns were looked through for every cell | One mark for each column |
| 7 | The format every spreadsheet has for a length of time was read as a date | It is a number |
| 8 | Rows with a look and nothing in them were counted as lines left out | Once the text is full the sheet is read no further, and that is said |
| 9 | `(as in a cell before it)` was said of formulas that are not said for other reasons; a formula after many blanks was lost | Said only of a formula shared with a cell before; else `(not said)`; blanks before it are dropped; both begin with a backslash, which nothing a cell holds can |
| 10 | A kind of part was known by its last word alone | By its whole name |
| 11 | Rows within what is no spreadsheet's were dropped with nothing said; a workbook of no sheets was read | Refused |
| 12 | A sheet of more than 64 MiB refused the file, though little of it was wanted | A sheet may be 256 MiB; a longer one is said not to be shown, and the others are read |
| 13 | Marks that look as the one between cells, and a mark written over the blank before it, could make one cell look two | The commonest are written out |
| 14 | By the second: columns said to be hidden, or cells said to be merged, within what is no spreadsheet's were not heeded, and a program heeds them; so with where the rows are, the first day, a format | Refused |
| 15 | By the second: many merged cells in a row were gone through for every cell of it: 94 s from a file of 9 KB | Which columns are covered is kept as the rows go down; two merged cells over one cell are refused |
| 16 | By the second: a height or a width, made long, took time by the square of its length | Its length is looked at first |
| 17 | By the second: within its bytes a file of nothing but empty cells took 146 s | No more than 45 s on a processor is spent on a file |
| 18 | By the second: where a sheet's name and not a row filled the text, what was said of the sheets not read pointed at nothing | Said as it is |
| 19 | By the second: more marks that look as the one between cells; a mark written over a blank within a cell | Written out |
| 20 | By the second: letters a spreadsheet writes by their numbers (`_x000D_`) were given as written | Given as the letters they are |
| 21 | By the second: `1e999` was given as `inf`; two sheets that are one part were read twice | Refused |

Left as they are, and said in the decision record and among what is
deferred: what a merged cell holds where its first row or column is
hidden is not shown, and a program shows it; a formula a protected sheet
hides is shown; not every letter that is an upright stroke is written
out; a part named in other letters than it is kept under is refused,
and a program opens it; rows a filter put away are shown.

Tests the second look found wanting, added: the last row of a merged
cell; cells under merged ones counted over more than one sheet; a
height of many digits; each limit on how many of a thing there are.
