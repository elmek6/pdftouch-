"""Python/Rust PDFium pixel parity check (AV-15).

Python: `Document.render(page, scale, annotations)` (`pdfedit/ui/document.py`, pypdfium2).
Rust: `PdfiumViewer::render` (`pdftouch-pdfium`), through
`cargo run -p pdftouch-pdfium --example dump_bitmap`.

Contracts:
  * Cases are `karsilastir_render.py`'s generator plus one file with annotations drawn from
    appearance streams; nothing is read from elsewhere.
  * Per page x scale {0.5, 1, 2} x annotations on/off: width, height and an FNV-1a hash of
    the `width * 3` picture bytes of every row, in BGR order. Python's buffer is BGR (Qt draws
    it as Format_BGR888); Rust's `Bitmap` is RGB (pdfium-render reverses the bytes, and the
    app reads it as RGB everywhere: screen, PNG export, the printer's DIB), so the Rust
    dumper hashes each pixel's bytes reversed. The row stride is printed but not
    compared: padding is the buffer's business, not the picture's.
  * Then page 0 is edited (line width 4, as in `karsilastir_render.py`) and dumped again:
    the overlay path, a one-page copy drawn by itself.
  * Python's `Document` is built without Qt (`Document(None, data=...)`).
  * Known deviation (docs/DURUM.md, 16th): a page whose side x scale is not a whole number.
    pypdfium2 makes the bitmap `ceil(side * scale)` and stretches the page to it; pdfium-render
    rounds the size, and with annotations off draws through FPDF_RenderPageBitmapWithMatrix
    at the exact scale. Such lines are counted apart; on whole-number sizes all must match.
  * The two sides do not load the same PDFium: Python uses the build bundled with pypdfium2,
    Rust `vendor/pdfium.dll`. The versions are printed. A difference in pixels is a finding
    to write down in docs/DURUM.md, not something this script fixes.
"""

import io
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import pikepdf  # noqa: E402
import pypdfium2  # noqa: E402

from karsilastir_render import EDIT_WIDTH, vakalar  # noqa: E402
from pdfedit.ui.document import Document  # noqa: E402

SCALES = (0.5, 1.0, 2.0)


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def fnv1a(buffer, width, height, stride):
    h = 0xcbf29ce484222325
    row = width * 3
    data = bytes(buffer)
    for line in range(height):
        for byte in data[line * stride:line * stride + row]:
            h ^= byte
            h = (h * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return h


def annotated_pdf():
    pdf = pikepdf.new()
    page = pdf.add_blank_page(page_size=(200, 200))
    page.Contents = pdf.make_stream(b'0 0 1 RG 10 10 m 190 190 l S\n')
    appearance = pdf.make_stream(b'1 0 0 rg 0 0 40 30 re f\n', Type=pikepdf.Name.XObject,
                                 Subtype=pikepdf.Name.Form, BBox=[0, 0, 40, 30])
    page.obj.Annots = pdf.make_indirect(pikepdf.Array([pdf.make_indirect(pikepdf.Dictionary(
        Type=pikepdf.Name.Annot, Subtype=pikepdf.Name.Square, Rect=[50, 50, 90, 80],
        AP=pikepdf.Dictionary(N=appearance)))]))
    out = io.BytesIO()
    pdf.save(out)
    return out.getvalue()


def dump_page(doc, page, label, out, fractional):
    for scale in SCALES:
        size = doc.layout(page).size
        for annotations in (True, False):
            if any((side * scale) % 1 for side in size):
                fractional.add(len(out))
            buffer, width, height, stride = doc.render(page, scale, annotations)
            out.append('%s %d %s %d %d %d %d %016x' % (
                label, page, bits(scale), int(annotations), width, height, stride,
                fnv1a(buffer, width, height, stride)))


def dump_python(path, fractional):
    out = ['CASE %s' % path.stem]
    try:
        doc = Document(None, data=path.read_bytes())
    except Exception:
        return out + ['OPEN ERR']
    for page in range(doc.page_count):
        dump_page(doc, page, 'PAGE', out, fractional)
    try:
        doc.edit(0, lambda ed: ed.set_path_style(0, line_width=EDIT_WIDTH))
        edited = True
    except Exception:
        edited = False
    out.append('EDIT %d' % int(edited))
    if edited:
        dump_page(doc, 0, 'AFTER', out, fractional)
    return out


def without_stride(line):
    parts = line.split(' ')
    if len(parts) == 8 and parts[0] in ('PAGE', 'AFTER'):
        del parts[6]
    return ' '.join(parts)


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'bitmap'
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob('case-*.pdf'):
        old.unlink()
    cases = vakalar() + [('annotated', annotated_pdf())]
    for name, data in cases:
        (folder / ('case-%s.pdf' % name)).write_bytes(data)

    python_lines, fractional = [], set()
    # the Rust side sorts file names ('case-mixed-3.pdf' < 'case-mixed.pdf'); so do the same
    for name in sorted((n for n, _ in cases), key=lambda n: 'case-%s.pdf' % n):
        offset = len(python_lines)
        local = set()
        python_lines.extend(dump_python(folder / ('case-%s.pdf' % name), local))
        fractional |= {offset + i for i in local}
    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-pdfium', '--example',
         'dump_bitmap', '--', str(folder)], cwd=str(RUST), capture_output=True, text=True)
    if run.returncode != 0:
        print('Rust dumper failed (exit=%d).' % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1
    rust_lines = run.stdout.splitlines()

    print('PDFium: Python %s (pypdfium2 %s) | Rust vendor/pdfium.dll'
          % (getattr(pypdfium2, 'PDFIUM_INFO', '?'), getattr(pypdfium2, 'PYPDFIUM_INFO', '?')))
    stride_lines, known, real = 0, 0, []
    for i in range(max(len(python_lines), len(rust_lines))):
        p = python_lines[i] if i < len(python_lines) else '<yok>'
        r = rust_lines[i] if i < len(rust_lines) else '<yok>'
        if p == r:
            continue
        if without_stride(p) == without_stride(r):
            stride_lines += 1
            continue
        if i in fractional:
            known += 1
            continue
        real.append((i + 1, p, r))
    print('%d vaka, %d satir karsilastirildi' % (len(cases), len(python_lines)))
    if stride_lines:
        print('yalnizca satir adimi (stride) farkli: %d satir (sozlesme geregi fark sayilmaz)'
              % stride_lines)
    if known:
        print('bilinen sapma (docs/DURUM.md, 16. sapma: kesirli boyut x olcek): %d satir' % known)
    if real:
        print('GERCEK FARK: %d satir' % len(real))
        for line, p, r in real[:12]:
            print('--- satir %d\n  Python: %s\n  Rust  : %s' % (line, p, r))
        return 1
    print('GERCEK FARK YOK' if known else 'FARK YOK')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
