# 0012. Spreadsheets as text

Status: accepted, 26 December 2026.

## What was wanted

A spreadsheet (`.xlsx`) read by an actor, as a document is (`0010`). It
waited for limits on a process (`0011`): a spreadsheet unpacks to far
more than it is, and a converter is now held to memory and seconds
whatever its run says.

## What was decided

- A converter of its own, `pscript-xlsx-text`, part of the Python
  package, with what Python comes with and nothing else. It writes the
  kind of text the other converters do (`0010`).
- **A row to a line.** The row's number, then each cell with something in
  it as its column and what it holds: `3: A=Rent | B=12000.5`. The cells
  are apart by ` | `, and that mark in what a cell holds is written with
  a backslash, as an end of line in a cell is a blank: what a cell says
  cannot be taken for a second cell, a second row, or a line of the
  converter's own. The marks most like ` | ` are written out too (not
  every letter that is an upright stroke: some are letters), and a mark
  that is written over what stands before it, where that is a blank.
  What the converter says in a cell's place (that it was cut, that a
  formula is not said) begins with a backslash, which nothing a cell
  holds can.
- **A formula is not worked out.** It stands before what the file says
  it came to when it was saved, under a name of its own
  (`B formula=SUM(B2:B4) | B=12.5`). What it came to is the file's word:
  a file can say a sum came to anything. A model is told so in the text's
  first lines.
- **Numbers as they are kept**, to the fifteen digits a spreadsheet
  keeps, not as they are shown: no currency, percent or rounding. The
  exception is a number the file shows as a date or a time, which without
  that is a count of days nobody reads: it is given as a date
  (`2026-12-26`), a time, or both, by the format the cell names. A
  length of time (`[h]:mm`, and the format every spreadsheet has for it)
  is left a number.
- **What is marked as hidden is not shown, and is counted**: sheets,
  rows, columns, and rows and columns too low or too narrow to see
  (less than three quarters of a point, a tenth of a letter). As with a
  document, a model is not to be told in secret what a person is not
  shown. A sheet that says which columns are hidden after its rows,
  where no program looks for it, is refused.
- **A cell under a merged one is not shown, and is counted.** A file
  can keep a value in a cell that a merged cell lies over; no program
  draws it. Which cells are merged a sheet says after its rows, so a
  sheet is read twice: once for that, once for the rows. Two merged
  cells that take in the same cell are refused.
- **Only what a program would show is read, and where programs would
  differ the file is refused.** A part is what the workbook names, by
  the workbook's own list of its parts and by kinds that are a
  spreadsheet's; rows and cells count only where the format has them,
  from the part's first element on. A cell holds one value, of the kind
  it says: a number that is a number, yes or no, one of the names an
  error has, a date written as one. A row or a cell out of its order,
  past the last a sheet has, or named as none is; a second value in a
  cell; something that is no spreadsheet's among the rows, in a row, in
  a cell or within a value, or about what says where the rows are,
  which columns are hidden, which cells are merged, what a format is or
  what text the cells share; two sheets that are one part; a mark of yes
  or no that is neither: each ends the reading. Which of two things a program would show is not
  guessed.
- **Bounds.** Parts stored or deflated only, no document type
  declaration, 64 MiB of a part, 256 MiB of a sheet (which is read as
  it comes and not held) and 768 MiB of all, as they are unpacked; so many sheets, formats, merged cells and shared texts and
  no more; 45 seconds on a processor, since within its bytes a file can
  still be long to read. A row is no more work than the line it
  becomes, however many cells are merged in it: past the
  length of a line its cells are not looked into. Once the text is full
  the sheet being read is read no further and the sheets after it are
  not opened: that is said, and how many rows were left is not, a long
  sheet being long even to count. A sheet longer than is read, or than is
  left to read of all the parts (a sheet counts twice), is not shown,
  or not to its end; that is said where it stands and at the end, and
  the other sheets are read.

## What this does not give

- What a formula comes to. Nothing here works one out, and what the file
  says is not checked against it.
- How a number looks: `0.5` and not `50%`, `1234.5` and not `1 234,50 €`.
- Charts, pictures, boxes of text, comments, headers and footers, the
  names given to cells, what may be entered in a cell, which cells are
  merged (only that the cells under one are left out), tables as such.
- Rows a filter has put away, where the file does not mark them as
  hidden: they are shown. A formula a protected sheet is told not to
  show: it is shown.
- What a merged cell holds, where its first row or column is hidden: a
  program shows it in what is left of the cell, and here it is counted
  with the hidden.
- A file a program opens and this refuses. It reads what is written as
  the format says; some programs take more.
- Text that is there and cannot be seen: letters in the colour of the
  cell, a format that shows nothing, a column too narrow for it.
- Older and other spreadsheets: `.xls`, `.xlsb`, `.ods`, `.csv` (a text
  file: `pscript-plain-text`). A workbook with a password.
- A table of a size a model can hold. A sheet of ten thousand rows is
  cut at what the text may be, and a model with a small window reads
  less than that. A sheet of more than 256 MiB unpacked is not shown
  at all.
