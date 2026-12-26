"""`pscript-xlsx-text [--at-most <bytes>] <file.xlsx> <text file>`: a spreadsheet as text.

What is read: the sheets of the workbook, in the order the workbook has
them, a row to a line: the row's number, then each cell with something
in it, as its column and what it holds. A formula stands before what the
file says it came to when it was saved; nothing here works a formula
out, so that is the file's word and no more. A number is given as it is
kept, to the fifteen digits a spreadsheet keeps, and not as it is shown:
no currency, no percent, no rounding. A number the file shows as a date
or a time is given as one.

What is not, and is said in the text: sheets, rows and columns marked as
hidden, or of no height or width, and cells that lie under a merged one,
which are counted; sheets that are charts; pictures, boxes of text,
comments, headers and footers, the names given to cells, and how
anything looks. What is in the text may still not be what a person sees:
letters in the colour of the cell, a column too narrow to show what is
in it, a cell a format shows as nothing, rows a filter has put away, are
cells like any other.

Only what a program that shows the file would show is read, and where
the file is not as such a program takes it, it is refused: which of two
things would be shown is not guessed. A cell holds one value, of the
kind it says; rows and cells come in their order and within the sheet's
bounds; nothing foreign stands among them.

The file is a ZIP archive with XML in it, read as a Word document's is
(`docx`): the part the file names as its workbook, the part that says
where the workbook's other parts are, the text the cells share, the
formats, and each sheet, twice: once for which cells are merged, which
a sheet says after its rows, and once for the rows. Each part must be
stored or deflated, none may have a document type declaration, no more
than `PART_AT_MOST` bytes of one are read (`SHEET_AT_MOST` of a sheet)
and no more than `ALL_AT_MOST` of all. Parts the workbook says are somewhere else are not followed. Once the
text is full the sheet being read is read no further, and the sheets
after it are not opened: a long sheet is long even to count.
"""

from __future__ import annotations

import datetime
import heapq
import re
import time
import zipfile
import zlib
from pathlib import Path
from xml.parsers import expat  # nosec B406: a document type declaration ends the reading, see `docx._parse`

from ._text import LINE_AT_MOST, CannotConvert, Text, TooLong, cell, run
from .docx import DEPTH_AT_MOST, ENTRIES_AT_MOST, PART_AT_MOST, RELS_AT_MOST, _main_part, _parse

KIND = "a spreadsheet"
# The most that is read of a sheet, and of all the parts together, as they are after unpacking. A sheet
# is read as it comes and not held, so it may be longer than another part; it counts twice, being read twice.
SHEET_AT_MOST = 256 << 20
ALL_AT_MOST = 768 << 20
# The most sheets a workbook may have, and formats, and the most text its cells may share.
SHEETS_AT_MOST = 1_000
FORMATS_AT_MOST = 100_000
SHARED_AT_MOST = 2_000_000
SHARED_HELD_AT_MOST = 32 << 20
# No more of what a cell holds, of a formula, and of a sheet's name is given than this.
CELL_AT_MOST = 2_000
FORMULA_AT_MOST = 500
NAME_AT_MOST = 100
# The last column and the last row a sheet has.
COLUMNS = 16_384
ROWS = 1_048_576
# The most merged cells of a sheet that are kept.
MERGED_AT_MOST = 100_000
# The most time on a processor that is spent on a file: within its bytes a file can still be long to read.
SECONDS_AT_MOST = 45
# A format's code is no longer than this in any spreadsheet.
CODE_AT_MOST = 255
# A row lower than this, or a column narrower, is not seen.
LEAST_HEIGHT = 0.75
LEAST_WIDTH = 0.1

# The two names the same elements have: as spreadsheets are written, and as the standard's strict form has them.
SHEETS = frozenset(
    (
        "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
        "http://purl.oclc.org/ooxml/spreadsheetml/main",
    )
)
RELATIONS = (
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://purl.oclc.org/ooxml/officeDocument/relationships",
)
RELATIONSHIP = "http://schemas.openxmlformats.org/package/2006/relationships Relationship"
# The formats every spreadsheet has by number that show a number as a date or a time. (46 is a length of time.)
DATES = frozenset((*range(14, 23), *range(27, 37), 45, 47, *range(50, 59)))
# In a format's code: hours, minutes or seconds counted on past a day. A length of time, and no date.
_LENGTH = re.compile(r"\[[hms]+\]", re.IGNORECASE)
# In a format's code: what is said as it stands, and what chooses a colour, a place or a condition.
_NOT_CODE = re.compile(r'"[^"]*"|\[[^\]]*\]|\\.|_.|\*.')
_REF = re.compile(r"([A-Z]{1,3})([1-9][0-9]{0,6})\Z")
_RANGE = re.compile(r"([A-Z]{1,3})([1-9][0-9]{0,6}):([A-Z]{1,3})([1-9][0-9]{0,6})\Z")
_NUMBER = re.compile(r"[+-]?([0-9]+\.?[0-9]*|\.[0-9]+)([eE][+-]?[0-9]+)?\Z")
_ERROR = re.compile(r"#[A-Z0-9/_]{1,18}[!?]?\Z")
_WRITTEN_DATE = re.compile(
    r"([0-9]{4}-[0-9]{2}-[0-9]{2}(T[0-9]{2}:[0-9]{2}(:[0-9]{2}(\.[0-9]{1,9})?)?)?|[0-9]{2}:[0-9]{2}(:[0-9]{2}(\.[0-9]{1,9})?)?)Z?\Z"
)
# A letter written by its number, as a spreadsheet writes those XML cannot hold.
_BY_NUMBER = re.compile(r"_x([0-9A-Fa-f]{4})_")
# The last day a spreadsheet counts to: the end of the year 9999.
_LAST_DAY = 2_958_465
# What the converter says in a formula's place: it begins with a backslash, as nothing a cell holds can.
_AS_BEFORE = "\\(as in a cell before it)"
_NOT_SAID = "\\(not said)"


def _is(attrs: dict[str, str], name: str) -> bool:
    """Whether a mark of yes or no is set. What is neither is not guessed at."""
    said = attrs.get(name, "0").strip().lower()
    if said in ("1", "true", "on"):
        return True
    if said in ("0", "false", "off"):
        return False
    raise CannotConvert(f"not {KIND}: a mark of yes or no ('{name}') is neither")


def _less(attrs: dict[str, str], name: str, least: float) -> bool:
    """Whether a height or a width is said, and is less than can be seen."""
    said = attrs.get(name)
    if said is None:
        return False
    if len(said) > 40 or not _NUMBER.match(said.strip()):
        raise CannotConvert(f"not {KIND}: a height or a width ('{name}') is no number")
    return float(said) < least


def _written_out(text: str) -> str:
    """Text with the letters a spreadsheet writes by their numbers (`_x000D_`) as the letters they are."""
    return _BY_NUMBER.sub(lambda found: chr(int(found[1], 16)), text) if "_x" in text else text


def _column(letters: str) -> int:
    number = 0
    for letter in letters:
        number = number * 26 + ord(letter) - 64
    return number


def _letters(number: int) -> str:
    letters = ""
    while number:
        number, rest = divmod(number - 1, 26)
        letters = chr(65 + rest) + letters
    return letters


def shows_a_date(code: str) -> bool:
    """Whether a format's code shows a number as a date or a time."""
    if len(code) > CODE_AT_MOST or _LENGTH.search(code):
        return False
    return any(letter in "ymdhs" for letter in _NOT_CODE.sub("", code).lower())


def as_a_date(number: float, from_1904: bool) -> str | None:
    """A number of days as the date or the time it counts to, or None if it counts to none."""
    if not 0 <= number <= _LAST_DAY:
        return None
    days = int(number)
    seconds = round((number - days) * 86400)
    if seconds == 86400:
        days, seconds = days + 1, 0
    time = f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02}"
    if days == 0 and (seconds or not from_1904):
        # Less than a day: a time of day, and no day.
        return time
    if from_1904:
        first = datetime.date(1904, 1, 1)
    elif days < 60:
        first = datetime.date(1899, 12, 31)
    elif days == 60:
        # The day spreadsheets count that was not: the 29th of February 1900.
        return None
    else:
        first = datetime.date(1899, 12, 30)
    try:
        day = (first + datetime.timedelta(days=days)).isoformat()
    except OverflowError:
        return None
    return day if seconds == 0 else f"{day} {time}"


class _Depth:
    """How deep a part's XML goes, and what each thing in it is inside of."""

    began = 0.0  # when the file was begun, on the processor's clock

    def __init__(self, root: str) -> None:
        self._root = root
        self.path: list[str] = []  # the names of what this is inside of; "" for what is not a sheet's own
        self._seen = 0

    def into(self, name: str) -> str:
        """Go into an element; its name if it is a spreadsheet's own, else ""."""
        space, _, local = name.rpartition(" ")
        if space not in SHEETS:
            local = ""
        if not self.path and local != self._root:
            raise CannotConvert(f"not {KIND}: a part of it is not what the workbook says it is")
        if len(self.path) >= DEPTH_AT_MOST:
            raise CannotConvert("its XML goes deeper than any spreadsheet's")
        self._seen += 1
        if self._seen % 50_000 == 0 and time.process_time() - _Depth.began > SECONDS_AT_MOST:
            raise CannotConvert(f"it takes more than {SECONDS_AT_MOST} seconds to read")
        self.path.append(local)
        return local

    def out(self) -> str:
        return self.path.pop()

    def inside(self, *names: str) -> bool:
        """Whether what is being read stands in just these, from the part's first on: nowhere else counts.

        Where it would but for something that is no spreadsheet's standing between, some programs take
        it as standing there and some do not: the file is refused.
        """
        if self.path[:-1] == list(names):
            return True
        if "" in self.path[:-1] and [name for name in self.path[:-1] if name] == list(names):
            raise _foreign()
        return False


class _Full(Exception):
    """The text is full: no more of the sheet is read."""


def _foreign() -> CannotConvert:
    return CannotConvert(f"not {KIND} as this reads one: something that is no spreadsheet's stands among its cells")


class _Shared:
    """The text the cells share: one for each `si`, in order."""

    def __init__(self) -> None:
        self.texts: list[str] = []
        self._depth = _Depth("sst")
        self._held: list[str] | None = None
        self._size = 0
        self._all = 0
        self._in_text = False

    def start(self, name: str, attrs: dict[str, str]) -> None:
        if self._in_text:
            # What stands within the letters is shown by no program, or by some.
            raise _foreign()
        local = self._depth.into(name)
        if local == "si" and self._depth.inside("sst"):
            if len(self.texts) >= SHARED_AT_MOST:
                raise CannotConvert("more text in its cells than any spreadsheet has")
            self._held, self._size = [], 0
        elif local == "t" and self._held is not None:
            # Its own text, or a run's of it: not how it is to be said aloud.
            self._in_text = self._depth.inside("sst", "si") or self._depth.inside("sst", "si", "r")

    def end(self, name: str) -> None:
        local = self._depth.out()
        if local == "t":
            self._in_text = False
        elif local == "si" and self._held is not None and self._depth.path == ["sst"]:
            self.texts.append("".join(self._held))
            self._held = None

    def data(self, text: str) -> None:
        if self._in_text and self._held is not None and self._size <= 2 * CELL_AT_MOST:
            if not self._size:
                text = text.lstrip()
            # A little more than is given of a cell, so that it can be said to be cut.
            self._held.append(text[: 2 * CELL_AT_MOST + 1 - self._size])
            self._size += len(self._held[-1])
            self._all += len(self._held[-1])
            if self._all > SHARED_HELD_AT_MOST:
                raise CannotConvert("more text in its cells than is held")


class _Formats:
    """Which of the formats a cell names show a number as a date or a time."""

    def __init__(self) -> None:
        self.dates: list[bool] = []
        self._depth = _Depth("styleSheet")
        self._codes: dict[str, bool] = {}

    def start(self, name: str, attrs: dict[str, str]) -> None:
        local = self._depth.into(name)
        if local == "numFmt" and self._depth.inside("styleSheet", "numFmts"):
            if len(self._codes) >= FORMATS_AT_MOST:
                raise CannotConvert("more formats than any spreadsheet has")
            self._codes[attrs.get("numFmtId", "").strip()] = shows_a_date(attrs.get("formatCode", ""))
        elif local == "xf" and self._depth.inside("styleSheet", "cellXfs"):
            if len(self.dates) >= FORMATS_AT_MOST:
                raise CannotConvert("more formats than any spreadsheet has")
            number = attrs.get("numFmtId", "0").strip()
            builtin = number.isascii() and number.isdigit() and len(number) < 6 and int(number) in DATES
            # What the file says of a number is its own; what it does not say, every spreadsheet's.
            self.dates.append(self._codes.get(number, builtin))

    def end(self, name: str) -> None:
        self._depth.out()


class _Merged:
    """Which cells of a sheet lie under a merged one: said after the rows, so read before them.

    What is asked of it goes down the sheet as the rows do, so what it holds is one row's worth: which
    columns are covered now. A merged cell is put in when its first row is come to and taken out past
    its last; two that take in the same cell are no sheet a program opens.
    """

    def __init__(self) -> None:
        self._depth = _Depth("worksheet")
        self._all: list[tuple[int, int, int, int]] = []  # first row, last row, first column, last column
        self._next = 0  # how many of them the rows have come to
        self._ends: list[tuple[int, int, int]] = []  # of those the rows are in: last row, first column, last column
        self._under = bytearray(COLUMNS + 2)  # which columns are covered in the row come to
        self._first: set[int] = set()  # the columns where a merged cell shows what it holds, in that row

    def start(self, name: str, attrs: dict[str, str]) -> None:
        local = self._depth.into(name)
        if local != "mergeCell" or not self._depth.inside("worksheet", "mergeCells"):
            return
        found = _RANGE.match(attrs.get("ref", ""))
        if not found:
            # One cell alone, as some programs write, merges nothing.
            if _REF.match(attrs.get("ref", "")):
                return
            raise CannotConvert(f"not {KIND}: cells are said to be merged that are named as none are")
        left, top, right, bottom = _column(found[1]), int(found[2]), _column(found[3]), int(found[4])
        if not (left <= right <= COLUMNS and top <= bottom <= ROWS):
            raise CannotConvert(f"not {KIND}: cells are said to be merged that are named as none are")
        if (left, top) == (right, bottom):
            return
        if len(self._all) >= MERGED_AT_MOST:
            raise CannotConvert("more merged cells than are kept")
        self._all.append((top, bottom, left, right))

    def end(self, name: str) -> None:
        self._depth.out()

    def ready(self) -> None:
        """All of them are known: from here on rows are asked about, going down."""
        self._all.sort()

    def at(self, row: int) -> tuple[bytearray | None, set[int]]:
        """For a row further down than the last asked about: which columns are covered in it (None if
        none), and in which of those a merged cell begins, and so shows what it holds."""
        # Out: those the rows are past.
        while self._ends and self._ends[0][0] < row:
            _, left, right = heapq.heappop(self._ends)
            self._under[left : right + 1] = bytes(right - left + 1)
        self._first = set()
        # In: those whose first row is come to, or was passed in rows that are not shown.
        while self._next < len(self._all) and self._all[self._next][0] <= row:
            top, bottom, left, right = self._all[self._next]
            self._next += 1
            if bottom < row:
                continue
            if self._under.find(1, left, right + 1) != -1:
                raise CannotConvert(f"not {KIND}: two merged cells take in the same cell")
            self._under[left : right + 1] = b"\x01" * (right - left + 1)
            heapq.heappush(self._ends, (bottom, left, right))
            if top == row:
                self._first.add(left)
        return (self._under if self._ends else None), self._first


class _Sheet:
    """One sheet, taken as it comes: its rows into the text."""

    def __init__(self, text: Text, shared: list[str], dates: list[bool], from_1904: bool, merged: _Merged) -> None:
        self.text = text
        self.rows = 0  # rows with something in them that are in the text
        self.cells = 0
        self.hidden_rows = 0
        self.hidden_columns = 0  # stretches of columns
        self.under = 0  # cells with something in them that lie under a merged one
        self._shared = shared
        self._dates = dates
        self._from_1904 = from_1904
        self._all_merged = merged
        self._depth = _Depth("worksheet")
        self._hidden = bytearray(COLUMNS + 1)  # which columns are hidden
        self._data = False  # whether the rows have begun
        self._row = 0
        self._shown = False  # whether the row being read is
        self._under: bytearray | None = None  # the columns that lie under a merged cell in the row being read
        self._first: set[int] = set()  # and those of them where the merged cell shows what it holds
        self._line: list[str] = []
        self._long = 0  # how long the line is so far
        self._held = 0  # cells of the row being read that are in the line
        self._column = 0
        self._kind = ""  # of the cell being read: what it says it holds
        self._format = 0
        self._parts: dict[str, list[str]] = {}  # of the cell being read: its value, its formula, its own text
        self._into: str | None = None  # which of them is being read
        self._sizes: dict[str, int] = {}
        self._shared_formula = False

    def start(self, name: str, attrs: dict[str, str]) -> None:
        if self._into is not None:
            # What stands within a value, a formula or the letters is shown by no program, or by some.
            raise _foreign()
        local = self._depth.into(name)
        path = self._depth.path
        if path[:2] == ["worksheet", "sheetData"] and not local and len(path) <= 5:
            # Among the rows, in a row or in a cell: which a program would show is not to be guessed.
            raise _foreign()
        if local == "col" and self._depth.inside("worksheet", "cols"):
            self._col(attrs)
        elif local == "sheetData" and self._depth.inside("worksheet"):
            if self._data:
                raise CannotConvert(f"not {KIND}: a sheet has its rows twice")
            self._data = True
        elif local == "row" and self._depth.inside("worksheet", "sheetData"):
            self._begin_row(attrs)
        elif local == "c" and self._depth.inside("worksheet", "sheetData", "row"):
            self._begin_cell(attrs)
        elif self._depth.inside("worksheet", "sheetData", "row", "c"):
            if local in ("v", "f", "is"):
                if local in self._parts:
                    raise CannotConvert(f"not {KIND}: a cell holds two of what it can hold one of")
                self._parts[local] = []
                if local != "is":
                    self._into = local
                if local == "f":
                    self._shared_formula = attrs.get("t", "") == "shared"
        elif local == "t" and (
            self._depth.inside("worksheet", "sheetData", "row", "c", "is")
            or self._depth.inside("worksheet", "sheetData", "row", "c", "is", "r")
        ):
            self._into = "is"

    def _col(self, attrs: dict[str, str]) -> None:
        if self._data:
            # A program that shows the sheet would have none of it; which columns it would hide is not to be guessed.
            raise CannotConvert(f"not {KIND}: a sheet says which columns it has after its rows")
        if not (_is(attrs, "hidden") or _less(attrs, "width", LEAST_WIDTH)):
            return
        first, last = attrs.get("min", ""), attrs.get("max", "")
        if not all(one.isascii() and one.isdigit() and len(one) < 6 for one in (first, last)):
            raise CannotConvert(f"not {KIND}: a sheet names columns as none are named")
        if not 1 <= int(first) <= int(last) <= COLUMNS:
            raise CannotConvert(f"not {KIND}: a sheet names columns as none are named")
        self._hidden[int(first) : int(last) + 1] = b"\x01" * (int(last) - int(first) + 1)
        self.hidden_columns += 1

    def _begin_row(self, attrs: dict[str, str]) -> None:
        number = attrs.get("r", "")
        if not number:
            self._row += 1
        elif number.isascii() and number.isdigit() and len(number) < 8 and int(number) > self._row:
            self._row = int(number)
        else:
            raise CannotConvert(f"not {KIND}: a row is numbered as no row is, or out of its order")
        if self._row > ROWS:
            raise CannotConvert(f"not {KIND}: a row is past the last a sheet has")
        self._shown = not (_is(attrs, "hidden") or _less(attrs, "ht", LEAST_HEIGHT))
        self._under, self._first = self._all_merged.at(self._row) if self._shown else (None, set())
        self._line, self._long, self._column, self._held = [], 0, 0, 0

    def _begin_cell(self, attrs: dict[str, str]) -> None:
        named = attrs.get("r", "")
        if not named:
            self._column += 1
        else:
            found = _REF.match(named)
            if not found or int(found[2]) != self._row or _column(found[1]) <= self._column:
                raise CannotConvert(f"not {KIND}: a cell is named as no cell of its row is, or out of its order")
            self._column = _column(found[1])
        if self._column > COLUMNS:
            raise CannotConvert(f"not {KIND}: a cell is past the last column a sheet has")
        self._kind = attrs.get("t", "n")
        if self._kind not in ("n", "s", "b", "e", "str", "inlineStr", "d"):
            raise CannotConvert(f"not {KIND}: a cell says it holds what no cell holds")
        number = attrs.get("s", "0").strip()
        self._format = int(number) if number.isascii() and number.isdigit() and len(number) < 8 else -1
        self._parts, self._sizes, self._into, self._shared_formula = {}, {}, None, False

    def end(self, name: str) -> None:
        local = self._depth.out()
        if local in ("v", "f", "t"):
            self._into = None
        elif local == "c" and self._depth.path == ["worksheet", "sheetData", "row"]:
            self._end_cell()
        elif local == "row" and self._depth.path == ["worksheet", "sheetData"]:
            if not self._shown:
                self.hidden_rows += 1
            elif self._line:
                # A row there is no room for is a line that is counted as left out, and no more.
                left_out = self.text.left_out
                self.text.row([f"{self._row}: {self._line[0]}", *self._line[1:]])
                if self.text.left_out == left_out:
                    self.rows += 1
                    self.cells += self._held
                if self.text.full:
                    # What is left of the sheet would only be counted, and a long sheet is long to count.
                    raise _Full
            self._line = []

    def data(self, text: str) -> None:
        if self._into is None or not self._shown:
            return
        size = self._sizes.get(self._into, 0)
        if size <= 2 * CELL_AT_MOST:
            if not size:
                text = text.lstrip()
            kept = text[: 2 * CELL_AT_MOST + 1 - size]
            self._parts[self._into].append(kept)
            self._sizes[self._into] = size + len(kept)

    def _end_cell(self) -> None:
        if not self._shown:
            return
        # Whether there is anything in it, before what it is: most cells of a long row are only counted.
        if not any("".join(part).strip() for part in self._parts.values()) and "f" not in self._parts:
            return
        if self._hidden[self._column]:
            return
        column = self._column
        if self._under is not None and self._under[column] and column not in self._first:
            # Under a merged cell, and not the one that shows: kept by the file, drawn by no program.
            self.under += 1
            return
        if self._long > LINE_AT_MOST:
            # Nothing more of the row is kept: its end is cut.
            return
        value = self._value()
        formula = "".join(self._parts["f"]) if "f" in self._parts else None
        if value is None and formula is None:
            return
        letters = _letters(column)
        if formula is not None:
            # Before what it came to, and under a name of its own: what a cell holds cannot be taken for one.
            # (One that is said once for many cells is not said again in the others.)
            said = cell(formula, FORMULA_AT_MOST) or (_AS_BEFORE if self._shared_formula else _NOT_SAID)
            self._line.append(f"{letters} formula={said}")
            self._long += len(self._line[-1]) + 3
        if value is not None:
            self._line.append(f"{letters}={value}")
            self._long += len(self._line[-1]) + 3
        self._held += 1

    def _value(self) -> str | None:
        """What the cell holds, as it stands in the row; None if nothing. Of its kind, or the file is refused."""
        kind = self._kind
        if kind == "inlineStr":
            return cell(_written_out("".join(self._parts.get("is", ()))), CELL_AT_MOST) or None
        kept = "".join(self._parts.get("v", ())).strip()
        if not kept:
            return None
        if kind == "str":
            # Text a formula came to.
            return cell(_written_out(kept), CELL_AT_MOST) or None
        if kind == "s":
            if not (kept.isascii() and kept.isdigit() and len(kept) < 9 and int(kept) < len(self._shared)):
                raise CannotConvert(f"not {KIND}: a cell names text that is not there")
            return cell(_written_out(self._shared[int(kept)]), CELL_AT_MOST) or None
        if kind == "b" and kept.lower() in ("1", "true", "0", "false"):
            return "TRUE" if kept.lower() in ("1", "true") else "FALSE"
        if kind == "e" and _ERROR.match(kept):
            return kept
        if kind == "d" and _WRITTEN_DATE.match(kept):
            return kept
        if kind == "n" and len(kept) < 60 and _NUMBER.match(kept):
            number = float(kept)
            date = 0 <= self._format < len(self._dates) and self._dates[self._format]
            if abs(number) != float("inf"):
                return (date and as_a_date(number, self._from_1904)) or format(number, ".15g")
        raise CannotConvert(f"not {KIND}: a cell does not hold what it says it holds")


def _name(text: str) -> str:
    """A sheet's name as it stands in a line of the converter's own."""
    kept = " ".join(text[:NAME_AT_MOST].split()).replace("[", "(").replace("]", ")").replace('"', "'")
    return kept + ("..." if len(text) > NAME_AT_MOST else "")


def _workbook(archive: zipfile.ZipFile, part: str, read: list[int]) -> tuple[list[tuple[str, str, bool]], bool]:
    """The workbook's sheets, in its order: each one's name, what it is named by among the parts, whether
    it is hidden. And whether the workbook counts its days from 1904."""
    sheets: list[tuple[str, str, bool]] = []
    from_1904 = [False]
    depth = _Depth("workbook")

    def end(_: str) -> None:
        depth.out()

    def start(name: str, attrs: dict[str, str]) -> None:
        local = depth.into(name)
        if depth.inside("workbook", "sheets"):
            if local != "sheet":
                raise _foreign()
            if len(sheets) >= SHEETS_AT_MOST:
                raise CannotConvert("more sheets than any spreadsheet has")
            by = next((attrs[f"{space} id"] for space in RELATIONS if f"{space} id" in attrs), "")
            # Shown only if it says so, or says nothing: any other word hides it.
            hidden = attrs.get("state", "visible") != "visible"
            sheets.append((attrs.get("name", ""), by, hidden))
        elif local == "workbookPr" and depth.inside("workbook"):
            from_1904[0] = _is(attrs, "date1904")

    read[0] += _parse(archive, part, PART_AT_MOST, start, end, kind=KIND, which="its workbook")
    if not sheets:
        raise CannotConvert(f"not {KIND}: its workbook has no sheets")
    return sheets, from_1904[0]


def _parts(archive: zipfile.ZipFile, workbook: str, read: list[int]) -> dict[str, tuple[str, str]]:
    """What the workbook names its other parts by: for each such name, what kind of part and where."""
    folder, _, file = workbook.rpartition("/")
    names = f"{folder}/_rels/{file}.rels" if folder else f"_rels/{file}.rels"
    found: dict[str, tuple[str, str]] = {}

    def start(name: str, attrs: dict[str, str]) -> None:
        if name != RELATIONSHIP:
            return
        if len(found) >= 4 * SHEETS_AT_MOST:
            raise CannotConvert("more parts than any spreadsheet has")
        space, _, kind = attrs.get("Type", "").rpartition("/")
        if space not in RELATIONS:
            # A kind of part that is no spreadsheet's, whatever its last word.
            kind = ""
        target = attrs.get("Target", "")
        if attrs.get("TargetMode", "").lower() == "external" or "\\" in target or not target:
            # Somewhere else, or named as no part is: not followed.
            where = ""
        else:
            # From where the workbook is, or from the top of the archive; nothing that climbs out of it.
            steps = [] if target.startswith("/") or not folder else folder.split("/")
            for step in target.split("/"):
                if step == "..":
                    if not steps:
                        steps = [".."]
                        break
                    steps.pop()
                elif step not in ("", "."):
                    steps.append(step)
            where = "" if steps[:1] == [".."] else "/".join(steps)
        if attrs.get("Id", "") in found:
            raise CannotConvert(f"not {KIND}: two of its parts go by one name")
        found[attrs.get("Id", "")] = (kind, where)

    read[0] += _parse(archive, names, RELS_AT_MOST, start, kind=KIND, which="what says where the workbook's parts are")
    return found


def convert(source: Path, at_most: int) -> str:
    size = source.stat().st_size
    head = [
        "# Spreadsheet",
        "",
        f"The cells of a spreadsheet (.xlsx) of {size} byte(s), sheet by sheet, a row to a line: the row's number, "
        "then each cell with something in it as its column and what it holds, cells apart by ` | `. A formula "
        "stands before what the file says it came to, as `B formula=...`: nothing here worked it out. Numbers are "
        "as they are kept, not as they are shown (no currency, percent or rounding); a number shown as a date or "
        "a time is given as one. Not in it: sheets, rows and columns marked as hidden and cells under a merged "
        "one (counted at the end), charts, pictures, boxes of text, comments, headers and footers, and how "
        "anything looks. In it like any other cell: what cannot be seen for its colour, its format, the width "
        "of its column or the height of its row, or a filter; and a formula a protected sheet does not show.",
    ]
    text = Text(at_most, head)
    _Depth.began = time.process_time()
    read = [0]
    opened: set[str] = set()
    rows = cells = hidden_sheets = hidden_rows = hidden_columns = under = other = unread = too_long = stopped = 0

    def part(archive: zipfile.ZipFile, name: str, reader, which: str, one: int) -> None:
        """Read one more part, of which so much may be read, within what may be read of all of them."""
        left = ALL_AT_MOST - read[0]
        most = max(0, min(one, left))
        try:
            read[0] += _parse(
                archive, name, most, reader.start, reader.end, getattr(reader, "data", None), kind=KIND, which=which
            )
        except TooLong:
            read[0] += most
            if left >= one:
                raise
            raise TooLong(f"its parts are more than {ALL_AT_MOST} bytes unpacked") from None

    try:
        with zipfile.ZipFile(source) as archive:
            if len(archive.infolist()) > ENTRIES_AT_MOST:
                raise CannotConvert("an archive of more entries than any spreadsheet has")
            workbook = _main_part(archive, KIND)
            sheets, from_1904 = _workbook(archive, workbook, read)
            parts = _parts(archive, workbook, read)
            shared, formats = _Shared(), _Formats()
            # The text the cells share and the formats: one part of each, if any.
            for kind, reader, which in (
                ("sharedStrings", shared, "the text its cells share"),
                ("styles", formats, "its formats"),
            ):
                places = sorted({where for what, where in parts.values() if what == kind})
                if len(places) > 1 or places == [""]:
                    raise CannotConvert(f"not {KIND}: {which} is in two places, or somewhere else")
                if places:
                    part(archive, places[0], reader, which, PART_AT_MOST)
            for at, (name, by, hidden) in enumerate(sheets, 1):
                said = f'sheet {at} of {len(sheets)}, named "{_name(name)}"'
                kind, where = parts.get(by, ("", ""))
                if hidden:
                    hidden_sheets += 1
                    text.mark(f"{said}, is marked as hidden: NOT shown")
                elif kind != "worksheet" or not where:
                    other += 1
                    text.mark(f"{said}, is not a sheet of cells (a chart, or kept somewhere else): not read")
                elif text.full:
                    unread += 1
                else:
                    if where in opened:
                        # One part, shown as two sheets by no program.
                        raise CannotConvert(f"not {KIND}: two of its sheets are one part")
                    opened.add(where)
                    text.mark(said)
                    merged = _Merged()
                    sheet = _Sheet(text, shared.texts, formats.dates, from_1904, merged)
                    # A sheet longer than is read, or than is left to read of all the parts, is not what
                    # keeps the others from being read: it is said where it stands, and at the end.
                    try:
                        part(archive, where, merged, "a sheet", SHEET_AT_MOST)
                    except TooLong:
                        too_long += 1
                        text.mark("this sheet is longer than is read: its rows are NOT shown")
                        continue
                    merged.ready()
                    try:
                        part(archive, where, sheet, "a sheet", SHEET_AT_MOST)
                    except TooLong:
                        too_long += 1
                        text.mark("the rest of this sheet is past what is read of a spreadsheet: NOT shown")
                    except _Full:
                        stopped = at
                    rows += sheet.rows
                    cells += sheet.cells
                    hidden_rows += sheet.hidden_rows
                    hidden_columns += sheet.hidden_columns
                    under += sheet.under
    except expat.ExpatError as error:
        raise CannotConvert(f"not {KIND}: its XML cannot be read (line {error.lineno})") from None
    except (zipfile.BadZipFile, zipfile.LargeZipFile, zlib.error, EOFError) as error:
        raise CannotConvert(f"not {KIND}: its archive cannot be read ({type(error).__name__})") from None
    except (NotImplementedError, RuntimeError, ValueError, LookupError) as error:
        # Whatever it says of itself is the file's words, and is not said again here.
        raise CannotConvert(f"not {KIND} that can be read ({type(error).__name__})") from None
    said = f"{len(sheets)} sheet(s); {rows} row(s) and {cells} cell(s) with something in them are in the text."
    if too_long:
        said += f" {too_long} sheet(s) are longer than is read: NOT shown, or not to their end."
    if stopped:
        said += f" The text came to its limit in sheet {stopped}: the rest of that sheet was NOT read, nor counted."
    if unread:
        said += f" {unread} sheet(s) were NOT read: the text had come to its limit."
    if other:
        said += f" {other} sheet(s) are not sheets of cells: not read."
    if hidden_sheets or hidden_rows or hidden_columns:
        said += (
            f" Marked as hidden in the spreadsheet and NOT shown: {hidden_sheets} sheet(s), {hidden_rows} row(s), "
            f"{hidden_columns} stretch(es) of columns."
        )
    if under:
        said += f" {under} cell(s) with something in them lie under a merged one: NOT shown."
    return text.end(said)


def main(argv: list[str] | None = None) -> int:
    return run(argv, "pscript-xlsx-text", convert)


if __name__ == "__main__":
    raise SystemExit(main())
