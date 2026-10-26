"""Python/Rust stored setting names parity check (AV-10).

Contracts:
  * Python names are read from the Python source itself: `pdfedit.ui.settings` is imported
    (PySide6.QtCore only, no QApplication) and every `Setting` / `PrintSetting` value is
    taken from its enum. No name is copied into this script by hand.
  * Rust names come from `cargo run -p pdftouch-settings --example dump_ayarlar`.
  * Lookup: Python keeps settings in QSettings, which on Windows is the registry, and the
    registry ignores letter case. So the Python side of `from_stored_name` is "the key whose
    name is equal ignoring case". Candidates are every common name as is, upper, lower and
    with swapped case, plus names that must not resolve (old `print/scaling`, blanks).
  * Defaults: only yes/no defaults of the main window are compared, read from both sources
    (`st.get_flag(..., Setting.X, default)` / `store.flag(Setting::X, default)`). Print-dialog
    defaults live in widgets (Python) and in `PrintForm::default` (Rust); they are compared
    by `karsilastir_yazdirma.py`'s layout, not here.
  * Known differences: names only one side has. Python has `tabPlacement` and `findOptions`
    (added 2026-10-21); Rust has `theme`, `window` (its own size record; Python keeps Qt's
    binary `geometry`) and `tabs`. A Python `tabPlacement` value is therefore not carried over
    by the Rust registry import.
"""

import re
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.ui.settings import PrintSetting, Setting  # noqa: E402

BILINEN_PYTHON = {"tabPlacement", "findOptions"}
BILINEN_RUST = {"theme", "window", "tabs"}


def hx(value):
    return value.encode("utf-8").hex()


def python_names():
    return [key.value for key in Setting] + [key.value for key in PrintSetting]


def python_lookup(name, names):
    for stored in names:
        if stored.lower() == name.lower() and stored.isascii() and name.isascii():
            return stored
    return "NONE"


def candidates(common):
    result = []
    for name in sorted(common):
        for variant in (name, name.upper(), name.lower(), name.swapcase()):
            if variant not in result:
                result.append(variant)
    result += ["print/scaling", "PRINT/SCALING", "", " ", "unknown", "print/", "geometry ",
               " geometry", "print\\printer", "print/printer/x"]
    return result


def python_flag_defaults():
    text = (PY_SRC / "pdfedit" / "ui" / "main_window.py").read_text(encoding="utf-8")
    found = {}
    for member, default in re.findall(
            r"get_flag\(self\.settings, Setting\.(\w+), (True|False)\)", text):
        found[Setting[member].value] = default == "True"
    return found


def rust_flag_defaults(variant_to_name):
    found = {}
    for path in (RUST / "crates" / "pdftouch-app" / "src").rglob("*.rs"):
        text = path.read_text(encoding="utf-8")
        for variant, default in re.findall(r"\.flag\(Setting::(\w+), (true|false)\)", text):
            found[variant_to_name[variant]] = default == "true"
    return found


def main():
    rust_keys_run = subprocess.run(
        ["cargo", "run", "--quiet", "-p", "pdftouch-settings", "--example", "dump_ayarlar"],
        cwd=str(RUST), input="", capture_output=True, text=True)
    if rust_keys_run.returncode != 0:
        print("Rust dumper failed (exit=%d)." % rust_keys_run.returncode)
        print(rust_keys_run.stderr[-4000:])
        return 1
    variant_to_name = {}
    for line in rust_keys_run.stdout.splitlines():
        _, variant, name = line.split(" ", 2)
        variant_to_name[variant] = name
    rust_names = set(variant_to_name.values())
    py_names = python_names()

    known, real = [], []
    for name in sorted(set(py_names) - rust_names):
        (known if name in BILINEN_PYTHON else real).append("yalnizca Python: %s" % name)
    for name in sorted(rust_names - set(py_names)):
        (known if name in BILINEN_RUST else real).append("yalnizca Rust: %s" % name)
    for name in BILINEN_PYTHON - (set(py_names) - rust_names):
        real.append("bilinen Python-yalniz ad artik yok/ortak: %s" % name)
    for name in BILINEN_RUST - (rust_names - set(py_names)):
        real.append("bilinen Rust-yalniz ad artik yok/ortak: %s" % name)

    common = set(py_names) & rust_names
    names = candidates(common)
    run = subprocess.run(
        ["cargo", "run", "--quiet", "-p", "pdftouch-settings", "--example", "dump_ayarlar"],
        cwd=str(RUST), input="".join(hx(n) + "\n" for n in names),
        capture_output=True, text=True)
    if run.returncode != 0:
        print("Rust dumper failed (exit=%d)." % run.returncode)
        print(run.stderr[-4000:])
        return 1
    lookups = [line for line in run.stdout.splitlines() if line.startswith("LOOKUP ")]
    common_sorted = [n for n in py_names if n in common]
    compared = 0
    for name, line in zip(names, lookups):
        compared += 1
        rust_found = line.split(" ")[-1]
        python_found = python_lookup(name, common_sorted)
        if rust_found != python_found:
            real.append("arama %r -> Python: %s | Rust: %s" % (name, python_found, rust_found))
    if len(lookups) != len(names):
        real.append("arama satir sayisi: Python %d | Rust %d" % (len(names), len(lookups)))

    py_defaults = python_flag_defaults()
    rust_defaults = rust_flag_defaults(variant_to_name)
    for name in sorted(set(py_defaults) | set(rust_defaults)):
        if py_defaults.get(name) != rust_defaults.get(name):
            real.append("varsayilan %s -> Python: %s | Rust: %s"
                        % (name, py_defaults.get(name), rust_defaults.get(name)))

    print("%d ortak ad, %d arama, %d varsayilan karsilastirildi"
          % (len(common), compared, len(py_defaults)))
    print("bilinen fark (yalnizca bir tarafta olan adlar): %d" % len(known))
    for item in known:
        print("  " + item)
    if real:
        print("GERCEK FARK: %d" % len(real))
        for item in real[:20]:
            print("  " + item)
        return 1
    print("GERCEK FARK YOK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
