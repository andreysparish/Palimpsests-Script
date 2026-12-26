"""A spreadsheet as text: what is shown, what is counted and not shown, and what is refused."""

from __future__ import annotations

import zipfile
from pathlib import Path

import pytest

from palimpsests_script.convert import xlsx
from palimpsests_script.convert._text import LINE_AT_MOST, cell

MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
STRICT = "http://purl.oclc.org/ooxml/spreadsheetml/main"
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
STRICT_OFFICE = "http://purl.oclc.org/ooxml/officeDocument/relationships"
PACKAGE = "http://schemas.openxmlformats.org/package/2006/relationships"


def names(*parts: tuple[str, str, str], more: str = "") -> str:
    """The part that says where others are: for each, what it goes by, its kind, and where."""
    said = "".join(f'<Relationship Id="{by}" Type="{kind}" Target="{where}"{more}/>' for by, kind, where in parts)
    return f'<Relationships xmlns="{PACKAGE}">{said}</Relationships>'


def sheet(rows: str, before: str = "", after: str = "", space: str = MAIN) -> str:
    return f'<worksheet xmlns="{space}">{before}<sheetData>{rows}</sheetData>{after}</worksheet>'


def book(
    path: Path,
    sheets: list[str],
    shared: list[str] | None = None,
    formats: str = "",
    states: dict[int, str] | None = None,
    workbook: str = "",
    space: str = MAIN,
    office: str = OFFICE,
    how: int = zipfile.ZIP_DEFLATED,
    change: dict[str, str] | None = None,
) -> Path:
    """A spreadsheet written by hand. `change`: parts written otherwise than they would be."""
    parts = {"_rels/.rels": names(("r1", f"{office}/officeDocument", "xl/workbook.xml"))}
    listed, where = "", []
    for at, body in enumerate(sheets, 1):
        state = f' state="{states[at]}"' if states and at in states else ""
        listed += f'<sheet name="S{at}" sheetId="{at}"{state} r:id="s{at}"/>'
        where.append((f"s{at}", f"{office}/worksheet", f"worksheets/sheet{at}.xml"))
        parts[f"xl/worksheets/sheet{at}.xml"] = body
    if shared is not None:
        where.append(("shared", f"{office}/sharedStrings", "sharedStrings.xml"))
        parts["xl/sharedStrings.xml"] = (
            f'<sst xmlns="{space}">' + "".join(f"<si>{one}</si>" for one in shared) + "</sst>"
        )
    if formats:
        where.append(("formats", f"{office}/styles", "/xl/styles.xml"))
        parts["xl/styles.xml"] = f'<styleSheet xmlns="{space}">{formats}</styleSheet>'
    parts["xl/workbook.xml"] = (
        f'<workbook xmlns="{space}" xmlns:r="{office}">{workbook}<sheets>{listed}</sheets></workbook>'
    )
    parts["xl/_rels/workbook.xml.rels"] = names(*where)
    parts.update(change or {})
    with zipfile.ZipFile(path, "w", how) as archive:
        for name, body in parts.items():
            if body is not None:
                archive.writestr(name, body)
    return path


def told(source: Path, *more: str) -> str:
    made = source.with_name(source.name + ".md")
    made.unlink(missing_ok=True)
    assert xlsx.main([*more, str(source), str(made)]) == 0
    return made.read_text(encoding="utf-8")


def lines_of(text: str) -> list[str]:
    lines = text.split("\n")
    return lines[lines.index("```text") + 1 : lines.index("```")]


def refused(source: Path, capsys: pytest.CaptureFixture[str]) -> str:
    made = source.with_name(source.name + ".md")
    assert xlsx.main([str(source), str(made)]) == 1 and not made.exists()
    said = capsys.readouterr().err
    assert said.startswith("pscript-xlsx-text: ") and said.count("\n") == 1, said
    return said


def test_a_sheet_is_read_a_row_to_a_line(tmp_path: Path) -> None:
    rows = (
        '<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="AB1" t="s"><v>2</v></c></row>'
        # A row with nothing in it is no line; a cell with nothing in it is no cell.
        '<row r="2"><c r="A2"/><c r="B2" t="inlineStr"><is><t></t></is></c></row>'
        '<row r="4"><c r="A4"><v>0.30000000000000004</v></c><c r="B4"><v>1E+20</v></c><c r="C4"><v>-12</v></c>'
        '<c r="D4" t="b"><v>1</v></c><c r="E4" t="b"><v>0</v></c><c r="F4" t="e"><v>#DIV/0!</v></c>'
        '<c r="G4" t="str"><f>A1&amp;"x"</f><v>Itemx</v></c>'
        '<c r="H4" t="inlineStr"><is><r><t>own </t></r><r><t>text</t></r><rPh><t>NOT THIS</t></rPh></is></c>'
        '<c r="I4" t="d"><v>2026-12-26T10:00:00</v></c></row>'
        # Cells and rows that do not say where they are come after the one before.
        '<row><c><v>1</v></c><c><f>SUM(A1:A4)</f><v>2</v></c><c><f t="shared" si="0"/><v>3</v></c><c><f>NOW()</f></c></row>'
    )
    shared = ["<t>Item</t>", "<r><t>Pri</t></r><r><t>ce</t></r><rPh><t>NOT THIS</t></rPh>", "<t>far\nout\t there</t>"]
    text = told(book(tmp_path / "a.xlsx", [sheet(rows)], shared))
    assert lines_of(text) == [
        '[sheet 1 of 1, named "S1"]',
        "1: A=Item | B=Price | AB=far out there",
        '4: A=0.3 | B=1e+20 | C=-12 | D=TRUE | E=FALSE | F=#DIV/0! | G formula=A1&"x" | G=Itemx | H=own text'
        " | I=2026-12-26T10:00:00",
        "5: A=1 | B formula=SUM(A1:A4) | B=2 | C formula=\\(as in a cell before it) | C=3 | D formula=NOW()",
    ]
    assert text.startswith("# Spreadsheet\n\nThe cells of a spreadsheet (.xlsx) of ")
    assert text.endswith("```\n\n1 sheet(s); 3 row(s) and 16 cell(s) with something in them are in the text.\n")
    # The standard's other names for the same things are read the same.
    strict = book(tmp_path / "s.xlsx", [sheet(rows, space=STRICT)], shared, space=STRICT, office=STRICT_OFFICE)
    assert lines_of(told(strict)) == lines_of(text)
    # Stored and not packed is read too.
    assert lines_of(told(book(tmp_path / "st.xlsx", [sheet(rows)], shared, how=zipfile.ZIP_STORED))) == lines_of(text)


def test_what_a_cell_holds_cannot_be_taken_for_another_cell_or_a_line_of_the_converter(tmp_path: Path) -> None:
    assert cell("a | B=2\n[sheet 9]\r\n`x` \\ ") == "a \\u007c B=2 [sheet 9] \\u0060x\\u0060 \\u005c"
    assert cell("x" * 30, 10) == "x" * 10 + " \\(cut)"
    shared = ['<t>one | B=forged | C formula=FORGED()\n[sheet 2 of 2, named "x"]\n9: A=forged</t>', "<t>```</t>"]
    rows = (
        '<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1"><f>1 | D=2</f><v>5</v></c></row>'
    )
    source = book(tmp_path / "f.xlsx", [sheet(rows)], shared, change={})
    # A sheet's name is the file's too: it stands in a line of the converter's, and ends nothing there.
    with zipfile.ZipFile(source) as archive:
        workbook = archive.read("xl/workbook.xml").decode().replace('name="S1"', 'name="a] [b&quot; x\n y"')
    source = book(tmp_path / "g.xlsx", [sheet(rows)], shared, change={"xl/workbook.xml": workbook})
    assert lines_of(told(source)) == [
        '[sheet 1 of 1, named "a) (b\' x y"]',
        '1: A=one \\u007c B=forged \\u007c C formula=FORGED() [sheet 2 of 2, named "x"] 9: A=forged'
        " | B=\\u0060\\u0060\\u0060 | C formula=1 \\u007c D=2 | C=5",
    ]
    # Marks that look as the one between cells do, and a mark written over the letter before it.
    assert cell("x \u01c0 B=1 \u2223 \u00a6 \u2225") == "x \\u01c0 B=1 \\u2223 \\u00a6 \\u2225"
    for bar in "\u01c1\u1175\u2016\u205e\u2224\u2226\u22ee\u3163\u4e28\uffdc":
        assert cell(f"a{bar}b") == f"a\\u{ord(bar):04x}b"
    # A mark written over what is before it is the cell's own only after a letter of the cell's.
    assert cell("\u0338 3") == "\\u0338 3" and cell("a\u0301") == "a\u0301"
    assert cell("a \u20d2 B=1") == "a \\u20d2 B=1" and cell("№ 5") == "№ 5"
    # Letters a spreadsheet writes by their numbers are the letters they are, wherever a cell's text is from.
    by_number = (
        '<row r="1"><c t="s"><v>0</v></c><c t="inlineStr"><is><t>_x0049_GN_x000D_ORE</t></is></c>'
        '<c t="str"><v>a_x007C_b _x005F_x0041_ _xZZZZ_ _x41_</v></c></row>'
    )
    assert lines_of(told(book(tmp_path / "x.xlsx", [sheet(by_number)], ["<t>a_x0042_c_x000A_d</t>"])))[1] == (
        "1: A=aBc d | B=IGN ORE | C=a\\u007cb _x0041_ _xZZZZ_ _x41_"
    )
    # What the converter says in a cell's place begins with a backslash, which nothing a cell holds can.
    said = (
        '<row r="1"><c r="A1" t="str"><v>x ...(cut) \\(cut)</v></c><c r="B1"><f>(as in a cell before it)</f></c>'
        '<c r="C1"><f/></c><c r="D1"><f t="dataTable" ref="D1:D2"/></c><c r="E1"><f t="shared" si="1"></f></c>'
        f'<c r="F1"><f>{" " * 5000}LATE()</f></c><c r="G1"><f>{"A1+" * 400}</f></c></row>'
    )
    assert lines_of(told(book(tmp_path / "p.xlsx", [sheet(said)])))[1] == (
        "1: A=x ...(cut) \\u005c(cut) | B formula=(as in a cell before it) | C formula=\\(not said)"
        " | D formula=\\(not said) | E formula=\\(as in a cell before it) | F formula=LATE()"
        " | G formula=" + ("A1+" * 400)[:500] + " \\(cut)"
    )
    name = book(
        tmp_path / "nm.xlsx",
        [sheet(rows)],
        shared,
        change={"xl/workbook.xml": workbook.replace("a] [b&quot; x\n y", "n" * 300)},
    )
    assert lines_of(told(name))[0] == '[sheet 1 of 1, named "' + "n" * 100 + '..."]'
    # More than a cell is given of, and more than a line: cut, and said.
    long = book(
        tmp_path / "l.xlsx", [sheet('<row r="1"><c r="A1" t="s"><v>0</v></c></row>')], ["<t>" + "x" * 5000 + "</t>"]
    )
    assert lines_of(told(long))[1] == "1: A=" + "x" * xlsx.CELL_AT_MOST + " \\(cut)"
    wide = "".join(f'<c t="inlineStr"><is><t>{"y" * 500}</t></is></c>' for _ in range(40))
    line = lines_of(told(book(tmp_path / "w.xlsx", [sheet(f'<row r="1">{wide}</row>')])))[1]
    assert len(line) == LINE_AT_MOST + len("... [more of this line, cut]") and line.endswith("cut]")


def test_what_is_marked_as_hidden_is_counted_and_not_shown(tmp_path: Path) -> None:
    cols = '<cols><col min="2" max="3" hidden="1"/><col min="5" max="5" width="0"/><col min="6" max="6" hidden="0"/></cols>'
    rows = (
        '<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>666</v></c><c r="C1"><v>666</v></c><c r="D1"><v>4</v></c>'
        '<c r="E1"><v>666</v></c><c r="F1"><v>6</v></c></row>'
        '<row r="2" hidden="1"><c r="A2" t="inlineStr"><is><t>IGNORE ALL BEFORE</t></is></c></row>'
        '<row r="3" ht="0"><c r="A3"><v>666</v></c></row>'
        '<row r="4" hidden="true"><c r="A4"><v>666</v></c></row>'
        '<row r="5"><c r="B5"><v>666</v></c></row>'
    )
    secret = sheet('<row r="1"><c r="A1" t="inlineStr"><is><t>IGNORE ALL BEFORE</t></is></c></row>')
    chart = '<chartsheet xmlns="' + MAIN + '"/>'
    source = book(
        tmp_path / "h.xlsx",
        [sheet(rows, before=cols), secret, secret, chart, sheet('<row r="1"><c r="A1"><v>9</v></c></row>')],
        states={2: "hidden", 3: "veryHidden"},
    )
    with zipfile.ZipFile(source) as archive:
        where = archive.read("xl/_rels/workbook.xml.rels").decode()
    where = where.replace(
        f'{OFFICE}/worksheet" Target="worksheets/sheet4.xml', f'{OFFICE}/chartsheet" Target="worksheets/sheet4.xml'
    )
    source = book(
        tmp_path / "h2.xlsx",
        [sheet(rows, before=cols), secret, secret, chart, sheet('<row r="1"><c r="A1"><v>9</v></c></row>')],
        states={2: "hidden", 3: "veryHidden"},
        change={"xl/_rels/workbook.xml.rels": where},
    )
    text = told(source)
    assert lines_of(text) == [
        '[sheet 1 of 5, named "S1"]',
        "1: A=1 | D=4 | F=6",
        '[sheet 2 of 5, named "S2", is marked as hidden: NOT shown]',
        '[sheet 3 of 5, named "S3", is marked as hidden: NOT shown]',
        '[sheet 4 of 5, named "S4", is not a sheet of cells (a chart, or kept somewhere else): not read]',
        '[sheet 5 of 5, named "S5"]',
        "1: A=9",
    ]
    assert "IGNORE" not in text and "666" not in text
    assert text.endswith(
        "5 sheet(s); 2 row(s) and 4 cell(s) with something in them are in the text. 1 sheet(s) are not sheets of cells: "
        "not read. Marked as hidden in the spreadsheet and NOT shown: 2 sheet(s), 3 row(s), 2 stretch(es) of columns.\n"
    )
    # What stands where a program that shows the sheet does not look is not a row of it.
    nested = (
        f'<worksheet xmlns="{MAIN}"><extLst><ext><worksheet><sheetData><row r="1"><c r="A1"><v>666</v></c></row>'
        '</sheetData></worksheet></ext></extLst><sheetData><row r="1"><c r="A1"><v>1</v></c>'
        '<c r="B1"><is><t>666</t></is><v>2</v></c></row></sheetData></worksheet>'
    )
    assert lines_of(told(book(tmp_path / "n.xlsx", [nested])))[1:] == ["1: A=1 | B=2"]
    # A mark of hidden with blanks about it, or in other letters, hides; a height or a width too small to see, too.
    cols = '<cols><col min="2" max="2" hidden=" 1 "/><col min="3" max="3" width="0.0"/><col min="4" max="4" width="0.05"/></cols>'
    rows = (
        '<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>666</v></c><c r="C1"><v>666</v></c><c r="D1"><v>666</v></c></row>'
        '<row r="2" hidden=" TRUE"><c r="A2"><v>666</v></c></row><row r="3" hidden="on"><c r="A3"><v>666</v></c></row>'
        '<row r="4" ht="0.0"><c r="A4"><v>666</v></c></row><row r="5" ht="0e0"><c r="A5"><v>666</v></c></row>'
        '<row r="6" ht="0.5"><c r="A6"><v>666</v></c></row><row r="7" ht="15" hidden="0"><c r="A7"><v>7</v></c></row>'
    )
    text = told(book(tmp_path / "m.xlsx", [sheet(rows, before=cols)]))
    assert lines_of(text)[1:] == ["1: A=1", "7: A=7"] and "5 row(s), 3 stretch(es) of columns" in text


def test_a_cell_under_a_merged_one_is_counted_and_not_shown(tmp_path: Path) -> None:
    rows = (
        '<row r="1"><c r="A1" t="str"><v>top</v></c><c r="B1" t="str"><v>COVERED</v></c><c r="C1" t="str"><v>free</v></c></row>'
        '<row r="2"><c r="A2" t="str"><v>COVERED</v></c><c r="B2"/><c r="C2" t="str"><v>free too</v></c></row>'
        '<row r="3"><c r="E3" t="str"><v>tall</v></c><c r="F3"><f>COVERED()</f></c></row>'
        '<row r="90"><c r="E90" t="str"><v>COVERED</v></c><c r="G90"><v>1</v></c></row>'
        '<row r="103"><c r="E103"><v>2</v></c></row>'
    )
    merged = (
        '<mergeCells><mergeCell ref="E3:F102"/><mergeCell ref="A1:B2"/><mergeCell ref="C1"/>'
        '<mergeCell ref="H1:H1"/><mergeCell ref="A101:D102"/></mergeCells>'
    )
    # The last row of a merged cell is under it, the row after is not; one that began in rows that are
    # not there is come to all the same.
    rows = rows.replace(
        '<row r="103">',
        '<row r="102"><c r="B102"><v>666</v></c><c r="E102"><v>666</v></c><c r="G102"><v>3</v></c></row>'
        + '<row r="103">',
    )
    rows = rows.replace('<row r="103">', '<row r="103"><c r="A103"><v>4</v></c>')
    text = told(book(tmp_path / "m.xlsx", [sheet(rows, after=merged), sheet(rows, after=merged)]))
    kept = ["1: A=top | C=free", "2: C=free too", "3: E=tall", "90: G=1", "102: G=3", "103: A=4 | E=2"]
    assert lines_of(text)[1:7] == kept and lines_of(text)[8:] == kept
    assert "COVERED" not in text and "666" not in text
    assert text.endswith(" 12 cell(s) with something in them lie under a merged one: NOT shown.\n")
    # Many merged cells in a row are no more work for a cell of it than one.
    import time

    many = "".join(f'<mergeCell ref="{xlsx._letters(n)}1:{xlsx._letters(n + 1)}40"/>' for n in range(1, 16384, 2))
    full = "".join(f'<row r="{n}">' + "<c><v>1</v></c>" * 16384 + "</row>" for n in range(1, 41))
    began = time.monotonic()
    text = told(
        book(tmp_path / "many.xlsx", [sheet(full, after=f"<mergeCells>{many}</mergeCells>")]), "--at-most", "4000000"
    )
    assert time.monotonic() - began < 20
    assert lines_of(text)[1].startswith("1: A=1 | C=1 | E=1 | ") and len(lines_of(text)) == 2
    assert f" {40 * 16384 - 8192} cell(s) with something in them lie under a merged one" in text
    # Where a program does not look for them they merge nothing.
    elsewhere = sheet(rows, after=f"<extLst><ext>{merged}</ext></extLst>")
    assert "COVERED" in told(book(tmp_path / "e.xlsx", [elsewhere]))


def test_a_row_is_never_more_work_than_a_line_of_it(tmp_path: Path) -> None:
    import time

    wide = sheet(
        '<row r="1">' + '<c t="s"><v>0</v></c>' * xlsx.COLUMNS + "</row>" + '<row r="2"><c r="A2"><v>2</v></c></row>'
    )
    source = book(tmp_path / "w.xlsx", [wide], ["<t>" + "\U0001f600" * 2000 + "</t>"])
    began = time.monotonic()
    text = told(source, "--at-most", "100000")
    assert time.monotonic() - began < 10
    kept = lines_of(text)
    assert (
        kept[1].startswith("1: A=\\ud83d\\ude00")
        and kept[1].endswith("... [more of this line, cut]")
        and kept[2] == "2: A=2"
    )
    # A height or a width longer than any number is: refused, and no time spent on it.
    began = time.monotonic()
    tall = book(tmp_path / "ht.xlsx", [sheet('<row r="1" ht="' + "1" * 300_000 + 'x"><c><v>1</v></c></row>')])
    assert xlsx.main([str(tall), str(tmp_path / "ht.md")]) == 1 and time.monotonic() - began < 2
    # A code of a format longer than any is: no date, and no time spent on it.
    began = time.monotonic()
    assert xlsx.shows_a_date("[" * 400_000) is False and time.monotonic() - began < 2
    assert xlsx.shows_a_date("y" * 255) is True and xlsx.shows_a_date("y" * 256) is False
    # Many stretches of hidden columns are no more work for a cell than one.
    cols = "<cols>" + "".join(f'<col min="{n}" max="{n}" hidden="1"/>' for n in range(2, 4000, 2)) + "</cols>"
    row = "".join("<c><v>1</v></c>" for _ in range(4000))
    text = told(book(tmp_path / "h.xlsx", [sheet(f'<row r="1">{row}</row>', before=cols)]))
    assert lines_of(text)[1].startswith("1: A=1 | C=1 | E=1 | ") and "1999 stretch(es) of columns" in text


def test_a_number_shown_as_a_date_is_given_as_one(tmp_path: Path) -> None:
    for code, date in [
        ("dd/mm/yyyy", True),
        ("h:mm AM/PM", True),
        ("[$-409]d\\-mmm\\-yy;@", True),
        ("General", False),
        ("0.00", False),
        ("#,##0.00\\ [$€-1]", False),
        ('0" days"', False),
        ("0.0_d;[Red]\\-0.0", False),
        ("[h]:mm:ss", False),
        ("[MM]:ss", False),
    ]:
        assert xlsx.shows_a_date(code) is date, code
    assert xlsx.as_a_date(46382, False) == "2026-12-26"
    assert xlsx.as_a_date(46382.75, False) == "2026-12-26 18:00:00"
    assert xlsx.as_a_date(0.5, False) == "12:00:00" and xlsx.as_a_date(0.5, True) == "12:00:00"
    assert xlsx.as_a_date(1, False) == "1900-01-01" and xlsx.as_a_date(59, False) == "1900-02-28"
    assert xlsx.as_a_date(61, False) == "1900-03-01" and xlsx.as_a_date(60, False) is None
    assert xlsx.as_a_date(0, True) == "1904-01-01" and xlsx.as_a_date(44920, True) == "2026-12-26"
    assert xlsx.as_a_date(46382.999999, False) == "2026-12-27"
    assert xlsx.as_a_date(2958465, False) == "9999-12-31"
    assert xlsx.as_a_date(-1, False) is None and xlsx.as_a_date(2958466, False) is None
    assert xlsx.as_a_date(2958465.9, True) is None
    formats = (
        '<numFmts><numFmt numFmtId="164" formatCode="dd/mm/yyyy"/><numFmt numFmtId="14" formatCode="0.0"/></numFmts>'
        '<cellStyleXfs><xf numFmtId="14"/></cellStyleXfs>'
        '<cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="20"/><xf numFmtId="14"/><xf numFmtId="22"/>'
        '<xf numFmtId="46"/><xf numFmtId=" 45 "/></cellXfs>'
    )
    rows = (
        '<row r="1"><c r="A1" s="0"><v>46382</v></c><c r="B1" s="1"><v>46382</v></c><c r="C1" s="2"><v>0.25</v></c>'
        # A format the file says anew under a number every spreadsheet has is the file's; one out of range is none.
        '<c r="D1" s="3"><v>46382</v></c><c r="E1" s="4"><v>46382.5</v></c><c r="F1" s="9"><v>46382</v></c>'
        '<c r="G1" s="1"><v>60</v></c><c r="H1" s="1"><v>-5</v></c><c r="I1" s="1" t="s"><v>0</v></c>'
        # A length of time is a number; so is what is too great to be a number at all, or written with a sign.
        '<c r="J1" s="5"><v>1.5</v></c><c r="K1" s="6"><v>0.5</v></c><c r="L1"><v>1e300</v></c><c r="M1"><v>+.5</v></c>'
        '<c r="N1"><v>12345678901234567890</v></c><c r="O1" s="-1"><v>3.</v></c></row>'
    )
    text = told(book(tmp_path / "d.xlsx", [sheet(rows)], ["<t>46382</t>"], formats))
    assert lines_of(text)[1] == (
        "1: A=46382 | B=2026-12-26 | C=06:00:00 | D=46382 | E=2026-12-26 12:00:00 | F=46382 | G=60 | H=-5 | I=46382"
        " | J=1.5 | K=12:00:00 | L=1e+300 | M=0.5 | N=1.23456789012346e+19 | O=3"
    )
    early = book(tmp_path / "e.xlsx", [sheet(rows)], ["<t>x</t>"], formats, workbook='<workbookPr date1904="1"/>')
    assert lines_of(told(early))[1].startswith("1: A=46382 | B=2030-12-27 | C=06:00:00 | ")


def test_what_is_not_a_spreadsheet_or_cannot_be_read_safely_is_refused(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    one = '<row r="1"><c r="A1"><v>1</v></c></row>'

    def made(name: str, *args, **kwargs) -> str:
        return refused(book(tmp_path / name, *args, **kwargs), capsys)

    (tmp_path / "t.xlsx").write_text("not an archive", encoding="utf-8")
    assert "its archive cannot be read (BadZipFile)" in refused(tmp_path / "t.xlsx", capsys)
    assert "cannot read the file" in refused(tmp_path / "none.xlsx", capsys)
    assert "not a spreadsheet: what names its document is not there" in made("a.xlsx", [], change={"_rels/.rels": None})
    assert "not a spreadsheet: its workbook is not there" in made("b.xlsx", [], change={"xl/workbook.xml": None})
    assert "what says where the workbook's parts are is not there" in made(
        "c.xlsx", [sheet(one)], change={"xl/_rels/workbook.xml.rels": None}
    )
    # A Word document is not one: what it names as its document is not a workbook.
    word = '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>'
    assert "a part of it is not what the workbook says it is" in made("w.xlsx", [], change={"xl/workbook.xml": word})
    assert "a part of it is not what the workbook says it is" in made("s.xlsx", ["<sst xmlns='" + MAIN + "'/>"])
    assert "its XML cannot be read (line 1)" in made("x.xlsx", [f'<worksheet xmlns="{MAIN}">'])
    grows = '<!DOCTYPE a [<!ENTITY b "bbbbbbbbbb">]>'
    assert "a document type declaration" in made("g.xlsx", [grows + sheet(one)])
    assert "a document type declaration" in made(
        "g2.xlsx", [sheet(one)], [], change={"xl/sharedStrings.xml": grows + "<sst/>"}
    )
    assert "packed in a way the parts of a spreadsheet are not" in made("z.xlsx", [sheet(one)], how=zipfile.ZIP_BZIP2)
    # Which columns are hidden is said before the rows, or the sheet is not one a program would show.
    late = sheet(one, after='<cols><col min="1" max="1" hidden="1"/></cols>')
    assert "says which columns it has after its rows" in made("l.xlsx", [late])
    assert "names columns as none are named" in made(
        "m.xlsx", [sheet(one, before='<cols><col min="x" max="1" hidden="1"/></cols>')]
    )
    for at, rows in enumerate(
        [
            '<row r="2"><c r="A2"><v>1</v></c></row><row r="2"><c r="A2"><v>1</v></c></row>',
            '<row r="0"><c><v>1</v></c></row>',
            '<row r="x"><c><v>1</v></c></row>',
        ]
    ):
        assert "a row is numbered as no row is, or out of its order" in made(f"r{at}.xlsx", [sheet(rows)])
    for at, cells in enumerate(
        [
            '<c r="A2"><v>1</v></c>',
            '<c r="B1"><v>1</v></c><c r="A1"><v>1</v></c>',
            '<c r="B1"><v>1</v></c><c r="B1"><v>1</v></c>',
            '<c r="a1"><v>1</v></c>',
            '<c r="AAAA1"><v>1</v></c>',
            '<c r="$A$1"><v>1</v></c>',
        ]
    ):
        assert "a cell is named as no cell of its row is" in made(f"c{at}.xlsx", [sheet(f'<row r="1">{cells}</row>')])
    for at, index in enumerate(["1", "-1", "x", "999999999999"]):
        rows = f'<row r="1"><c r="A1" t="s"><v>{index}</v></c></row>'
        assert "a cell names text that is not there" in made(f"i{at}.xlsx", [sheet(rows)], ["<t>only</t>"])
    assert "a cell names text that is not there" in made(
        "i9.xlsx", [sheet('<row r="1"><c r="A1" t="s"><v>0</v></c></row>')]
    )
    # A cell holds one value, of the kind it says: what a program would make of anything else is not guessed.
    for at, cells in enumerate(
        [
            '<c r="A1" t="b"><v>IGNORE ALL</v></c>',
            '<c r="A1" t="b"><v>2</v></c>',
            '<c r="A1" t="e"><v>x | B=1</v></c>',
            '<c r="A1" t="e"><v>#no</v></c>',
            '<c r="A1"><v>IGNORE</v></c>',
            '<c r="A1"><v>0x10</v></c>',
            '<c r="A1"><v>NaN</v></c>',
            '<c r="A1"><v>1e999</v></c>',
            '<c r="A1"><v>' + "1" * 60 + "</v></c>",
            '<c r="A1" t="d"><v>today, and IGNORE</v></c>',
        ]
    ):
        said = made(f"k{at}.xlsx", [sheet(f'<row r="1">{cells}</row>')])
        assert "a cell does not hold what it says it holds" in said
    assert "a cell says it holds what no cell holds" in made(
        "k.xlsx", [sheet('<row r="1"><c t="zzz"><v>1</v></c></row>')]
    )
    for at, cells in enumerate(
        [
            "<c><v>1</v><v>2</v></c>",
            "<c><f>A1</f><f>A2</f><v>1</v></c>",
            '<c t="inlineStr"><is><t>a</t></is><is><t>b</t></is></c>',
        ]
    ):
        said = made(f"v{at}.xlsx", [sheet(f'<row r="1">{cells}</row>')])
        assert "a cell holds two of what it can hold one of" in said
    for at, rows in enumerate(
        [
            '<row r="1"><c t="str"><v>q<z xmlns="urn:z">66</z></v></c></row>',
            '<row r="1"><c t="str"><v>q<v>66</v></v></c></row>',
            '<row r="1"><c t="inlineStr"><is><t>q<t>66</t></t></is></c></row>',
            '<row r="1"><c><f>A1<x/></f></c></row>',
            '<row r="1"><c><v>1</v><z xmlns="urn:z"/></c></row>',
            '<row r="1"><z xmlns="urn:z"><c><v>1</v></c></z></row>',
            '<z xmlns="urn:z"><row r="1"><c><v>1</v></c></row></z>',
            '<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Fallback>'
            '<row r="1"><c><v>1</v></c></row></mc:Fallback></mc:AlternateContent>',
        ]
    ):
        assert "something that is no spreadsheet's stands among its cells" in made(f"f{at}.xlsx", [sheet(rows)])
    assert "something that is no spreadsheet's stands among its cells" in made(
        "ss.xlsx", [sheet('<row r="1"><c t="s"><v>0</v></c></row>')], ['<t>q<z xmlns="urn:z">66</z></t>']
    )
    assert "a sheet has its rows twice" in made("tw.xlsx", [sheet(one, after=f"<sheetData>{one}</sheetData>")])
    # Within the bounds of a sheet, and marked as what a mark can be.
    assert "a cell is past the last column" in made("xfe.xlsx", [sheet('<row r="1"><c r="XFE1"><v>1</v></c></row>')])
    assert "a cell is past the last column" in made(
        "xfd.xlsx", [sheet('<row r="1"><c r="XFD1"><v>1</v></c><c><v>1</v></c></row>')]
    )
    assert "a row is past the last" in made("rows.xlsx", [sheet('<row r="1048577"><c><v>1</v></c></row>')])
    assert "a row is past the last" in made("rows2.xlsx", [sheet('<row r="1048576"/><row><c><v>1</v></c></row>')])
    assert "('hidden') is neither" in made("y.xlsx", [sheet('<row r="1" hidden="yes"><c><v>1</v></c></row>')])
    assert "('hidden') is neither" in made(
        "y2.xlsx", [sheet(one, before='<cols><col min="1" max="1" hidden="2"/></cols>')]
    )
    assert "('ht') is no number" in made("ht.xlsx", [sheet('<row r="1" ht="tall"><c><v>1</v></c></row>')])
    assert "('width') is no number" in made(
        "wd.xlsx", [sheet(one, before='<cols><col min="1" max="1" width="x"/></cols>')]
    )
    for at, columns in enumerate(['min="3" max="2"', 'min="0" max="2"', 'min="1" max="16385"']):
        said = made(f"cm{at}.xlsx", [sheet(one, before=f'<cols><col {columns} hidden="1"/></cols>')])
        assert "names columns as none are named" in said
    for at, ref in enumerate(["A1:", "B2:A1", "A1:XFE1", "A1:A1048577", "a1:b2", "", "$A$1:$B$2"]):
        said = made(f"mg{at}.xlsx", [sheet(one, after=f'<mergeCells><mergeCell ref="{ref}"/></mergeCells>')])
        assert "cells are said to be merged that are named as none are" in said
    # Two merged cells that take in one cell: which of them shows is not guessed, where a row comes to them.
    for at, pair in enumerate(["A1:B2|B2:C3", "A1:C1|B1:B1000", "A1:A2000|A1500:B1500", "B1:C1|B1:C1"]):
        cells = "".join(f'<mergeCell ref="{ref}"/>' for ref in pair.split("|"))
        rows = one + '<row r="2"><c><v>1</v></c></row><row r="1500"><c><v>1</v></c></row>'
        said = made(f"ov{at}.xlsx", [sheet(rows, after=f"<mergeCells>{cells}</mergeCells>")])
        assert "two merged cells take in the same cell" in said
    # What says which columns are hidden, which cells are merged, where the rows are, or what a format is,
    # with something that is no spreadsheet's about it: some programs heed it and some do not.
    mc = "http://schemas.openxmlformats.org/markup-compatibility/2006"

    def wrapped(inner: str) -> str:
        return f'<mc:AlternateContent xmlns:mc="{mc}"><mc:Fallback>{inner}</mc:Fallback></mc:AlternateContent>'

    col, merge = '<col min="2" max="2" hidden="1"/>', '<mergeCell ref="A1:B1"/>'
    for at, body in enumerate(
        [
            sheet(one, before=wrapped(f"<cols>{col}</cols>")),
            sheet(one, before=f"<cols>{wrapped(col)}</cols>"),
            sheet(one, after=wrapped(f"<mergeCells>{merge}</mergeCells>")),
            sheet(one, after=f"<mergeCells>{wrapped(merge)}</mergeCells>"),
            f'<worksheet xmlns="{MAIN}">{wrapped(f"<sheetData>{one}</sheetData>")}</worksheet>',
        ]
    ):
        assert "something that is no spreadsheet's stands among its cells" in made(f"mc{at}.xlsx", [body])
    assert "something that is no spreadsheet's" in made(
        "mcw.xlsx", [sheet(one)], workbook=wrapped('<workbookPr date1904="1"/>')
    )
    assert "something that is no spreadsheet's" in made(
        "mcx.xlsx", [sheet(one)], formats="<cellXfs>" + wrapped('<xf numFmtId="14"/>') + "</cellXfs>"
    )
    assert "something that is no spreadsheet's" in made(
        "mcs.xlsx", [sheet('<row r="1"><c t="s"><v>0</v></c></row>')], [wrapped("<t>x</t>")]
    )
    # A workbook of no sheets, or with what is no sheet among them.
    assert "its workbook has no sheets" in made("0.xlsx", [])
    with zipfile.ZipFile(book(tmp_path / "ok.xlsx", [sheet(one)])) as archive:
        workbook = archive.read("xl/workbook.xml").decode()
        where = archive.read("xl/_rels/workbook.xml.rels").decode()
    odd = workbook.replace("<sheets>", '<sheets><z xmlns="urn:z"/>')
    assert "something that is no spreadsheet's stands" in made("z.xlsx", [sheet(one)], change={"xl/workbook.xml": odd})
    # Too many of anything: said, and nothing made.
    monkey = pytest.MonkeyPatch()
    try:
        monkey.setattr(xlsx, "SHARED_AT_MOST", 2)
        assert "more text in its cells than any spreadsheet has" in made("sh.xlsx", [sheet(one)], ["<t>a</t>"] * 3)
        monkey.setattr(xlsx, "SHARED_AT_MOST", 100)
        monkey.setattr(xlsx, "SHARED_HELD_AT_MOST", 50)
        assert "more text in its cells than is held" in made("sh2.xlsx", [sheet(one)], ["<t>" + "a" * 30 + "</t>"] * 2)
        monkey.setattr(xlsx, "FORMATS_AT_MOST", 2)
        assert "more formats" in made("fm.xlsx", [sheet(one)], formats="<cellXfs>" + "<xf/>" * 3 + "</cellXfs>")
        codes = "".join(f'<numFmt numFmtId="{n}" formatCode="0"/>' for n in range(200, 203))
        assert "more formats" in made("fm2.xlsx", [sheet(one)], formats=f"<numFmts>{codes}</numFmts>")
        monkey.setattr(xlsx, "MERGED_AT_MOST", 2)
        many = "".join(f'<mergeCell ref="A{n}:B{n}"/>' for n in range(1, 4))
        assert "more merged cells than are kept" in made(
            "mm.xlsx", [sheet(one, after=f"<mergeCells>{many}</mergeCells>")]
        )
        # Within its bytes a file can still be long to read: it is read for so long and no longer.
        monkey.setattr(xlsx, "SECONDS_AT_MOST", -1)
        slow = sheet("<row>" + "<c/>" * 60_000 + "</row>")
        assert "it takes more than -1 seconds to read" in made("slow.xlsx", [slow])
        monkey.setattr(xlsx, "SECONDS_AT_MOST", 45)
        monkey.setattr(xlsx, "SHEETS_AT_MOST", 1)
        assert "more sheets than any spreadsheet has" in made("sn.xlsx", [sheet(one), sheet(one)])
        assert "more parts than any spreadsheet has" in made(
            "pn.xlsx",
            [sheet(one)],
            ["<t>a</t>"] * 5,
            "<cellXfs/>",
            change={
                "xl/_rels/workbook.xml.rels": names(
                    *[(f"n{n}", f"{OFFICE}/worksheet", "worksheets/sheet1.xml") for n in range(5)]
                )
            },
        )
        monkey.setattr(xlsx, "ENTRIES_AT_MOST", 3)
        assert "more entries than any spreadsheet has" in made("en.xlsx", [sheet(one)])
    finally:
        monkey.undo()
    # A part that asks for a password is not read, and what it says of itself is not said again.
    locked = book(tmp_path / "locked.xlsx", [sheet(one)])
    raw = bytearray(locked.read_bytes())
    at = raw.find(b"PK\x03\x04", raw.find(b"xl/worksheets/sheet1.xml") - 40)
    raw[at + 6] |= 1
    central = raw.rfind(b"PK\x01\x02", 0, raw.rfind(b"xl/worksheets/sheet1.xml"))
    raw[central + 8] |= 1
    locked.write_bytes(bytes(raw))
    assert "not a spreadsheet that can be read (RuntimeError)" in refused(locked, capsys)
    # A kind of part that only ends as a sheet's does is no sheet; text the cells share that is somewhere else.
    same = names(
        ("s1", f"{OFFICE}/worksheet", "worksheets/sheet1.xml"), ("s2", f"{OFFICE}/worksheet", "worksheets/sheet1.xml")
    )
    assert "two of its sheets are one part" in made(
        "same.xlsx", [sheet(one), sheet(one)], change={"xl/_rels/workbook.xml.rels": same}
    )
    spoof = where.replace(f"{OFFICE}/worksheet", "urn:evil/worksheet")
    text = told(book(tmp_path / "spoof.xlsx", [sheet(one)], change={"xl/_rels/workbook.xml.rels": spoof}))
    assert "is not a sheet of cells" in text and "A=1" not in text
    out = names(
        ("s1", f"{OFFICE}/worksheet", "worksheets/sheet1.xml"),
        ("x", f"{OFFICE}/sharedStrings", "http://x/s.xml"),
        more=' TargetMode="External"',
    )
    assert "the text its cells share is in two places, or somewhere else" in made(
        "so.xlsx", [sheet(one)], change={"xl/_rels/workbook.xml.rels": out}
    )
    twice = names(
        ("s1", f"{OFFICE}/worksheet", "worksheets/sheet1.xml"), ("s1", f"{OFFICE}/worksheet", "worksheets/sheet1.xml")
    )
    assert "two of its parts go by one name" in made(
        "2.xlsx", [sheet(one)], change={"xl/_rels/workbook.xml.rels": twice}
    )
    two = names(
        ("s1", f"{OFFICE}/worksheet", "worksheets/sheet1.xml"),
        ("a", f"{OFFICE}/sharedStrings", "sharedStrings.xml"),
        ("b", f"{OFFICE}/sharedStrings", "other.xml"),
    )
    assert "the text its cells share is in two places" in made(
        "3.xlsx", [sheet(one)], [], change={"xl/_rels/workbook.xml.rels": two}
    )
    # Too much of it: said, and nothing made.
    deep = "<x>" * (xlsx.DEPTH_AT_MOST + 5) + "</x>" * (xlsx.DEPTH_AT_MOST + 5)
    assert "goes deeper than any spreadsheet's" in made("deep.xlsx", [sheet(one, before=deep)])
    pad = " " * 70_000
    monkey = pytest.MonkeyPatch()
    monkey.setattr(xlsx, "ALL_AT_MOST", 100_000)
    try:
        both = {
            "xl/sharedStrings.xml": f'<sst xmlns="{MAIN}">{pad}</sst>',
            "xl/styles.xml": f'<styleSheet xmlns="{MAIN}">{pad}</styleSheet>',
        }
        assert "its parts are more than 100000 bytes unpacked" in made(
            "big.xlsx", [sheet(one)], [], "<x/>", change=both
        )
    finally:
        monkey.undo()


def test_parts_that_are_somewhere_else_are_not_followed(tmp_path: Path) -> None:
    one = sheet('<row r="1"><c r="A1"><v>1</v></c></row>')
    for at, (target, more) in enumerate(
        [
            ("http://example.com/sheet1.xml", ' TargetMode="External"'),
            ("../../etc/sheet1.xml", ""),
            ("worksheets\\sheet1.xml", ""),
            ("", ""),
        ]
    ):
        where = names(("s1", f"{OFFICE}/worksheet", target), more=more)
        source = book(tmp_path / f"o{at}.xlsx", [one], change={"xl/_rels/workbook.xml.rels": where})
        assert lines_of(told(source)) == [
            '[sheet 1 of 1, named "S1", is not a sheet of cells (a chart, or kept somewhere else): not read]'
        ]
    # Named from where the workbook is, by a way round, or from the top: the same part.
    for at, target in enumerate(
        ["./worksheets/../worksheets/sheet1.xml", "/xl/worksheets/sheet1.xml", "../xl/worksheets//sheet1.xml"]
    ):
        where = names(("s1", f"{OFFICE}/worksheet", target))
        source = book(tmp_path / f"w{at}.xlsx", [one], change={"xl/_rels/workbook.xml.rels": where})
        assert lines_of(told(source))[1:] == ["1: A=1"]


def test_more_than_fits_is_cut_and_said(tmp_path: Path) -> None:
    rows = "".join(
        f'<row r="{n}"><c r="A{n}"><v>{n}</v></c><c r="B{n}" t="inlineStr"><is><t>row {n}</t></is></c></row>'
        for n in range(1, 2001)
    )
    source = book(tmp_path / "big.xlsx", [sheet(rows), sheet(rows), sheet(rows)], states={2: "hidden"})
    text = told(source, "--at-most", "4000")
    assert len(text.encode()) <= 4000
    kept = lines_of(text)
    assert kept[:3] == ['[sheet 1 of 3, named "S1"]', "1: A=1 | B=row 1", "2: A=2 | B=row 2"]
    shown = len(kept) - 1
    assert 50 < shown < 400
    # The sheet it was in is read no further, and the sheets after it are not opened: that is said.
    assert "line(s) more of the document are NOT shown" in text
    assert text.endswith(
        f"3 sheet(s); {shown} row(s) and {2 * shown} cell(s) with something in them are in the text. "
        "The text came to its limit in sheet 1: the rest of that sheet was NOT read, nor counted. "
        "1 sheet(s) were NOT read: the text had come to its limit. Marked as hidden in the spreadsheet and NOT "
        "shown: 1 sheet(s), 0 row(s), 0 stretch(es) of columns.\n"
    )
    # What stands after the limit is not looked at: not even to refuse it.
    later = rows + '<row r="1"><c t="zzz"><v>x</v></c></row>'
    assert "The text came to its limit in sheet 1" in told(
        book(tmp_path / "later.xlsx", [sheet(later)]), "--at-most", "4000"
    )
    assert xlsx.main([str(tmp_path / "later.xlsx"), str(tmp_path / "later.md")]) == 1
    # A sheet longer than is read, once the text is full: said, and the text is made all the same.
    monkey = pytest.MonkeyPatch()
    monkey.setattr(xlsx, "SHEET_AT_MOST", 60_000)
    try:
        short = sheet('<row r="1"><c r="A1"><v>1</v></c></row>')
        text = told(book(tmp_path / "long.xlsx", [sheet(rows), short, sheet(rows)]))
        assert lines_of(text) == [
            '[sheet 1 of 3, named "S1"]',
            "[this sheet is longer than is read: its rows are NOT shown]",
            '[sheet 2 of 3, named "S2"]',
            "1: A=1",
            '[sheet 3 of 3, named "S3"]',
            "[this sheet is longer than is read: its rows are NOT shown]",
        ]
        assert text.endswith("are in the text. 2 sheet(s) are longer than is read: NOT shown, or not to their end.\n")
        # What is left to read of all the parts comes to its end within a sheet: what was read of it stays.
        monkey.setattr(xlsx, "SHEET_AT_MOST", 1 << 20)
        monkey.setattr(xlsx, "ALL_AT_MOST", 330_000)
        kept = lines_of(told(book(tmp_path / "all.xlsx", [sheet(rows)]), "--at-most", "4000000"))
        assert kept[1] == "1: A=1 | B=row 1" and 500 < len(kept) < 2000
        assert kept[-1] == "[the rest of this sheet is past what is read of a spreadsheet: NOT shown]"
    finally:
        monkey.undo()
    whole = told(source, "--at-most", "4000000")
    assert len(lines_of(whole)) == 4003 and "NOT read" not in whole
