#!/usr/bin/env python3
"""Exercise the headless binary on reordered orders, then verify the XLSX independently."""
import string
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

NS = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
S = "{" + NS + "}"
COLUMNS = string.ascii_uppercase[:20]
EDITED = {1, 1401, 2901, 3200, 4999, 6000, 9999}
TEMPLATE = Path(__file__).resolve().parents[1] / "testdata/AA.xlsx"


def make_book(path, revised):
    # Keep the fixture self-contained. Reuse only the package structure and styles.
    ids = [10001, *range(9999, 0, -1)] if revised else range(1, 10001)
    strings = ["订单号"] + [f"字段{c}" for c in COLUMNS[1:]]
    rows = ['<row r="1">' + ''.join(
        f'<c r="{c}1" t="s"><v>{i}</v></c>' for i, c in enumerate(COLUMNS)
    ) + '</row>']
    for r, key in enumerate(ids, 2):
        cells = [f'<c r="A{r}" t="s"><v>{len(strings)}</v></c>']
        strings.append(f"PO-{key:05}")
        for i, c in enumerate(COLUMNS[1:], 2):
            value = key * i + int(revised and key in EDITED and c == "E")
            cells.append(f'<c r="{c}{r}"><v>{value}</v></c>')
        rows.append(f'<row r="{r}">{"".join(cells)}</row>')
    table = ''.join(f'<si><t>{v}</t></si>' for v in strings)
    replacements = {
        'xl/sharedStrings.xml': f'<sst xmlns="{NS}" count="{len(strings)}" uniqueCount="{len(strings)}">{table}</sst>',
        'xl/worksheets/sheet1.xml': f'<worksheet xmlns="{NS}"><sheetData>{"".join(rows)}</sheetData></worksheet>',
    }
    with ZipFile(TEMPLATE) as template, ZipFile(path, 'w', ZIP_DEFLATED) as book:
        for name in template.namelist():
            book.writestr(name, replacements.get(name, template.read(name)))


def cells(book, sheet=1):
    strings = [''.join(si.itertext()) for si in ET.fromstring(book.read("xl/sharedStrings.xml"))]
    xml = ET.fromstring(book.read(f"xl/worksheets/sheet{sheet}.xml"))
    values, styles = {}, {}
    for cell in xml.iter(S + "c"):
        coord = cell.get("r")
        kind = cell.get("t", "n")
        value = cell.findtext(S + "v")
        assert cell.find(S + "f") is None
        values[coord] = (kind, strings[int(value)] if kind == "s" else value)
        styles[coord] = int(cell.get("s", "0"))
    return values, styles


def check(binary, directory):
    old, new = directory / '初稿.xlsx', directory / '修订.xlsx'
    make_book(old, False)
    make_book(new, True)
    original = old.read_bytes(), new.read_bytes()
    command = [binary, "--headless", old, new, "--output", directory / "reports"]
    plain = subprocess.run(command + ["--no-comments"], capture_output=True, check=True, encoding="utf-8")
    assert plain.stdout.splitlines()[0] == "200000 differences", plain.stdout
    aligned = subprocess.run(command + ["--key", "A"], capture_output=True, check=True, encoding="utf-8")
    count, excel, log = aligned.stdout.splitlines()
    assert count == "47 differences", count
    assert (old.read_bytes(), new.read_bytes()) == original
    with ZipFile(new) as book:
        expected, _ = cells(book)
    edits = {f"E{10002 - key}": key for key in EDITED}
    with ZipFile(excel) as book:
        result, styles = cells(book)
        assert result == expected and len(result) == 200020
        removed, _ = cells(book, 2)
        assert removed["A2"] == ("s", "PO-10000") and removed["U2"] == ("n", "10001")
        for i, c in enumerate(COLUMNS[1:], 2):
            assert removed[c + "2"] == ("n", str(10000 * i))
        style = ET.fromstring(book.read('xl/styles.xml'))
        fills, xfs = style.find(S + 'fills'), style.find(S + 'cellXfs')
        highlighted = {i for i, xf in enumerate(xfs) if any(
            color.get('rgb') == 'FFFFF0BD' for color in fills[int(xf.get('fillId'))].iter(S + 'fgColor')
        )}
        assert {c for c, i in styles.items() if i in highlighted} == set(edits) | {c + "2" for c in COLUMNS}
        comments = {}
        for name in book.namelist():
            if 'comment' in name.lower() and name.endswith(".xml"):
                for node in ET.fromstring(book.read(name)).iter(S + 'comment'):
                    comments[node.get("ref")] = ''.join(node.itertext())
        assert comments.keys() == edits.keys()
    text = Path(log).read_text(encoding='utf-8')
    assert "匹配 9999 行，其中 9999 行位置变化，新增 1 行，删除 1 行" in text
    assert "总差异：47，新增：20，删除：20，修改：7" in text
    for address, key in edits.items():
        for marker in (f"PO-{key:05}", f"E{key + 1} → {address}", "字段E"):
            assert marker in comments[address] and marker in text
    print("PASS: 按坐标 200,000 处，按主键 47 处。新表 200,020 格、已删除行、高亮、批注、日志和原件均已核对。")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="diff-excel-alignment-") as tmp:
        check(Path(sys.argv[1]).resolve(), Path(tmp))
