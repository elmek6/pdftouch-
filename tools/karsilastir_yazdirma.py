"""Python/Rust print-layout parity check (AV-9).

Python: the Qt-free part of `pdfedit/ui/printing.py` (`select_pages`, `grid`, `place`,
`layout`, `with_copies`, `render_scale`, `fmt_mm`). Rust: `pdftouch-print`, through
`cargo run -p pdftouch-print --example dump_yazdirma`.

Contracts:
  * Cases are generated here (no PDF, no printer, no Qt). Floats go both ways as raw bits.
  * A layout that fails (unsupported pages-per-sheet: Python KeyError; zero page side:
    Python ZeroDivisionError) compares only the failure, not the reason.
  * `grid` and `place` are reached through `layout`, so every cell and placement is compared.
  * `fmt_mm` is compared on finite values only: NaN/inf never come from a page size, and the
    two languages spell them differently ("nan" / "NaN").
  * Cases are a fixed-seed sample of the product (page count x range mode x subset x reverse
    x scaling x pages-per-sheet x rotation x auto rotate/centre x position x paper x page
    sizes x copies/collate x dpi), plus every value of each axis with the others at default.
"""

import random
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.ui.printing import (  # noqa: E402
    PrintOptions,
    RangeMode,
    Scaling,
    Subset,
    fmt_mm,
    layout,
    render_scale,
    select_pages,
    with_copies,
)

A4 = (595.0, 842.0)
LETTER = (612.0, 792.0)

AXES = {
    "count": [1, 2, 5, 12],
    "current": ["first", "last"],
    "range": [("ALL", 1, 1), ("CURRENT", 1, 1), ("RANGE", 1, 1), ("RANGE", 2, 4),
              ("RANGE", 0, 99), ("RANGE", 5, 3), ("RANGE", 7, 7)],
    "subset": ["ALL", "ODD", "EVEN"],
    "reverse": [0, 1],
    "copies": [(1, 1), (3, 1), (3, 0), (0, 1), (-2, 0)],
    "scaling": ["FIT", "NONE", "SHRINK", 0.5, 1.5, 1.0],
    "per_sheet": [1, 2, 4, 6, 9, 3],
    "rotate": [0, 90, -90, 180, 270, 450],
    "auto_rotate": [1, 0],
    "auto_center": [1, 0],
    "position": [None, (10.0, 20.0), (-50.0, 1000.0), (200.5, 300.25)],
    "dpi": [(0, 96.0), (0, 600.0), (150, 300.0), (600, 72.0)],
    "area": [(18.0, 18.0, 559.0, 806.0), (18.0, 18.0, 806.0, 559.0),
             (0.0, 0.0, 500.0, 500.0), (12.5, 7.25, 587.0, 777.0)],
    "sizes": ["portrait", "landscape", "mixed", "square", "tiny", "zero"],
}
DEFAULT = {axis: values[0] for axis, values in AXES.items()}


def bits(value):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", float(value)))[0]


def page_sizes(kind, count):
    if kind == "portrait":
        return [A4] * count
    if kind == "landscape":
        return [(A4[1], A4[0])] * count
    if kind == "mixed":
        cycle = [A4, (A4[1], A4[0]), LETTER, (300.0, 300.0), (1190.0, 1684.0)]
        return [cycle[i % len(cycle)] for i in range(count)]
    if kind == "square":
        return [(400.0, 400.0)] * count
    if kind == "tiny":
        return [(0.5, 1.75)] * count
    return [(0.0, 842.0) if i == 0 else A4 for i in range(count)]


def options(case):
    mode, first, last = case["range"]
    copies, collate = case["copies"]
    dpi, _ = case["dpi"]
    scaling = case["scaling"]
    return PrintOptions(
        range_mode=RangeMode[mode], first=first, last=last, subset=Subset[case["subset"]],
        reverse=bool(case["reverse"]), copies=copies, collate=bool(collate),
        scaling=Scaling[scaling] if isinstance(scaling, str) else scaling,
        per_sheet=case["per_sheet"], rotate=case["rotate"],
        auto_rotate=bool(case["auto_rotate"]), auto_center=bool(case["auto_center"]),
        position=case["position"], dpi=dpi)


def current_of(case):
    return 0 if case["current"] == "first" else case["count"] - 1


def case_line(case):
    mode, first, last = case["range"]
    copies, collate = case["copies"]
    dpi, device = case["dpi"]
    scaling = case["scaling"]
    position = case["position"]
    return " ".join(str(v) for v in [
        "CASE", case["count"], current_of(case), mode, first, last, case["subset"],
        case["reverse"], copies, collate,
        scaling if isinstance(scaling, str) else "Z:" + bits(scaling),
        case["per_sheet"], case["rotate"], case["auto_rotate"], case["auto_center"],
        "-" if position is None else "%s,%s" % (bits(position[0]), bits(position[1])),
        dpi, bits(device), ",".join(bits(v) for v in case["area"]),
        ";".join("%s:%s" % (bits(w), bits(h)) for w, h in page_sizes(case["sizes"], case["count"])),
    ])


def dump_python(case):
    o = options(case)
    sizes = page_sizes(case["sizes"], case["count"])
    pages = select_pages(case["count"], current_of(case), o)
    out = ["SEL " + ",".join(map(str, pages))]
    try:
        sheets = layout(sizes, pages, case["area"], o)
    except (KeyError, ZeroDivisionError):
        return out + ["ERR"]
    _, device = case["dpi"]
    for index, sheet in enumerate(with_copies(sheets, o)):
        out.append("SHEET %d" % index)
        for pl in sheet.placements:
            x, y, w, h = pl.rect
            out.append("PL %d %s %s %s %s %d %s %s" % (
                pl.page, bits(x), bits(y), bits(w), bits(h), pl.rotation, bits(pl.scale),
                bits(render_scale(pl, device, o.dpi))))
    return out


def cases():
    result = [dict(DEFAULT)]
    for axis, values in AXES.items():
        for value in values[1:]:
            case = dict(DEFAULT)
            case[axis] = value
            result.append(case)
    rng = random.Random(20261026)
    for _ in range(6000):
        result.append({axis: rng.choice(values) for axis, values in AXES.items()})
    return result


def mm_values():
    values = [0.0, -0.0, 1.0, -1.0, 72.0, 283.4645669, 283.46456692913387, 283.5, 1e-9, 1e9,
              -283.5, 0.7086614173228347, 2.0 / 3.0]
    values += [i * 0.37 for i in range(3000)]
    values += [mm * 72.0 / 25.4 for mm in (0.05, 0.15, 0.25, 0.35, 99.95, 99.94, 100.0, 100.5,
                                           210.0, 297.0, 2.5, 12.45)]
    return values


def main():
    case_list = cases()
    mms = mm_values()
    text = "".join("MM %s\n" % bits(v) for v in mms) + "".join(case_line(c) + "\n" for c in case_list)
    run = subprocess.run(
        ["cargo", "run", "--quiet", "--release", "-p", "pdftouch-print", "--example",
         "dump_yazdirma"], cwd=str(RUST), input=text, capture_output=True, text=True)
    if run.returncode != 0:
        print("Rust dumper failed (exit=%d)." % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1

    expected = ["MM %s" % fmt_mm(v) for v in mms]
    owners = [("MM", i) for i in range(len(mms))]
    for index, case in enumerate(case_list):
        block = dump_python(case)
        expected += block
        owners += [("CASE", index)] * len(block)
    actual = run.stdout.splitlines()
    real = []
    for line in range(max(len(expected), len(actual))):
        python_line = expected[line] if line < len(expected) else "<yok>"
        rust_line = actual[line] if line < len(actual) else "<yok>"
        if python_line != rust_line:
            real.append((line, python_line, rust_line))
    print("%d fmt_mm + %d yerlesim vakasi, %d satir karsilastirildi"
          % (len(mms), len(case_list), len(expected)))
    if real:
        print("GERCEK FARK: %d satir" % len(real))
        for line, python_line, rust_line in real[:10]:
            kind, index = owners[line] if line < len(owners) else ("?", -1)
            detail = case_line(case_list[index]) if kind == "CASE" else repr(mms[index]) if kind == "MM" else ""
            print("--- satir %d (%s %d) %s\n  Python: %s\n  Rust  : %s"
                  % (line + 1, kind, index, detail, python_line, rust_line))
        return 1
    print("FARK YOK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
