"""Python/Rust page-range and document-metadata parity check.

Contracts:
  * Cases are generated here and sent to both implementations; no PDF is read or made.
  * A successful parse compares selected zero-based pages; any failure compares only
    failure, not the implementations' different error wording.
  * Python str.strip() removes U+001C..U+001F but Rust str::trim() does not. Inputs
    beginning with these four characters are included and their mismatches are known.
  * Metadata compares PageSize names, raw dimension bits and labels, Anchor names,
    and InfoField names, labels and PDF keys.
"""

import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.ui.document import (  # noqa: E402
    Anchor,
    InfoField,
    PageSize,
    parse_page_range,
)

BILINEN = {
    "control-%04x-%d" % (codepoint, count)
    for codepoint in range(0x1C, 0x20)
    for count in (1, 3, 50)
}


def bits(value):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", float(value)))[0]


def hx(value):
    return value.encode("utf-8").hex()


def metadata():
    lines = []
    for size in PageSize:
        width, height = size.size
        lines.append(
            "SIZE %s %s %s %s" % (size.name, bits(width), bits(height), hx(size.label))
        )
    lines.extend("ANCHOR %s" % anchor.name for anchor in Anchor)
    lines.extend(
        "INFO %s %s %s"
        % (field.name, hx(field.label), hx(field.pdf_key))
        for field in InfoField
    )
    return lines


def cases():
    expressions = [
        "1-3, 5, 8-",
        " 2 ",
        "3;5",
        "",
        "0",
        "5-2",
        "1-999",
        "abc",
        "-",
        "1,,2",
        "١٢-٣٤",
        "1-٣",
        "½",
    ]
    result = [
        (expression, count, None)
        for count in (1, 3, 50)
        for expression in expressions
    ]
    result.extend(
        (chr(codepoint) + "1", count, "control-%04x-%d" % (codepoint, count))
        for codepoint in range(0x1C, 0x20)
        for count in (1, 3, 50)
    )
    return result


def dump_python(case_list):
    out = metadata()
    for index, (expression, count, _) in enumerate(case_list):
        try:
            pages = parse_page_range(expression, count)
        except ValueError:
            out.append("RANGE %d ERR" % index)
        else:
            out.append("RANGE %d OK %s" % (index, ",".join(map(str, pages))))
    return out


def main():
    case_list = cases()
    input_text = "".join(
        "CASE %d X%s\n" % (count, hx(expression))
        for expression, count, _ in case_list
    )
    command = [
        "cargo",
        "run",
        "--quiet",
        "-p",
        "pdftouch-core",
        "--example",
        "dump_sayfa_araligi",
    ]
    run = subprocess.run(
        command, cwd=str(RUST), input=input_text, capture_output=True, text=True
    )
    if run.returncode != 0:
        print("Rust dumper failed (exit=%d)." % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1

    expected = dump_python(case_list)
    actual = run.stdout.splitlines()
    known_cases = {
        index
        for index, (_, _, name) in enumerate(case_list)
        if name in BILINEN
    }
    metadata_count = len(metadata())
    known, real = [], []
    line_count = max(len(expected), len(actual))
    for index in range(line_count):
        python_line = expected[index] if index < len(expected) else "<yok>"
        rust_line = actual[index] if index < len(actual) else "<yok>"
        if python_line == rust_line:
            continue
        case_index = index - metadata_count
        target = known if case_index in known_cases else real
        target.append((case_index, index + 1, python_line, rust_line))

    print("%d vaka, %d satir karsilastirildi" % (len(case_list), line_count))
    print(
        "bilinen sapma (13. sapma): %d satir, %d vaka"
        % (len(known), len({item[0] for item in known}))
    )
    for _, line, python_line, rust_line in known[:4]:
        print("  satir %d -> Python: %s | Rust: %s" % (line, python_line, rust_line))
    if real:
        print("GERCEK FARK: %d satir" % len(real))
        for _, line, python_line, rust_line in real[:12]:
            print("--- satir %d\n  Python: %s\n  Rust  : %s" % (
                line,
                python_line,
                rust_line,
            ))
        return 1
    print("GERCEK FARK YOK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
