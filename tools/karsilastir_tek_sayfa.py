"""Python/Rust one-page copy parity check (AV-14).

Python: `Document._single_page` (`pdfedit/ui/document.py`). Rust: `PdfFile::single_page`
(`pdftouch-pdf`), through `cargo run -p pdftouch-pdf --example dump_tek_sayfa`.

Contracts:
  * Case PDFs are built here with pikepdf; no file is read from anywhere else.
  * Python's `_single_page` is called unbound on a stand-in that only carries `.pdf`, and
    the module's `pdfium` name is swapped for one whose `PdfDocument` hands back the bytes.
    So the real Python code makes the copy, without PDFium and without Qt.
  * Python's caller turns any exception into "reload everything" (`except Exception:
    overlay = None`), so an exception counts as NONE, the same as Rust's `Ok(None)`.
  * Copies are compared as structure, read back with pikepdf: the page dictionary without
    `/Parent`, the catalog's `/OCProperties`, and the page count. Streams decoded; `/Length`,
    `/Filter`, `/DecodeParms` left out; object numbers and file bytes not compared (8th
    deviation). A real that differs only by `f32` rounding is the 9th deviation (lopdf keeps
    reals as f32) and is counted apart.
"""

import io
import shutil
import struct
import subprocess
import sys
import types
import zlib
from decimal import Decimal
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402
from pikepdf import Array, Dictionary, Name, String  # noqa: E402

import pdfedit.ui.document as document  # noqa: E402

MAX_DEPTH = 32
SKIPPED = ('/Length', '/Filter', '/DecodeParms')
PASSWORD = 'abc'


def hx(data):
    return data.hex() if isinstance(data, bytes) else data.encode('utf-8').hex()


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def f32(value):
    return struct.unpack('<f', struct.pack('<f', value))[0]


# ------------------------------------------------------------------ structure dump
def tree(obj):
    out = []
    _value(obj, '', 0, out)
    return out


def _value(obj, path, depth, out):
    if depth > MAX_DEPTH:
        out.append('DEEP %s' % path)
        return
    if isinstance(obj, pikepdf.Stream):
        out.append('STREAM %s %s' % (path, obj.read_bytes().hex()))
        _entries(obj, path, depth, out)
    elif isinstance(obj, pikepdf.Dictionary):
        _entries(obj, path, depth, out)
    elif isinstance(obj, pikepdf.Array):
        out.append('ARRAY %s %d' % (path, len(obj)))
        for i, item in enumerate(obj):
            _value(item, '%s[%d]' % (path, i), depth + 1, out)
    elif isinstance(obj, pikepdf.Name):
        out.append('NAME %s %s' % (path, hx(str(obj)[1:])))
    elif isinstance(obj, pikepdf.String):
        out.append('STR %s %s' % (path, hx(bytes(obj))))
    elif isinstance(obj, bool):
        out.append('BOOL %s %d' % (path, int(obj)))
    elif isinstance(obj, int):
        out.append('NUM %s %s' % (path, bits(obj)))
    elif isinstance(obj, (float, Decimal)):
        out.append('NUM %s %s' % (path, bits(obj)))
    elif obj is None:
        out.append('NULL %s' % path)
    else:
        out.append('ESYA %s %r' % (path, obj))


def _entries(obj, path, depth, out):
    for key in sorted(k for k in obj.keys() if k not in SKIPPED):
        _value(obj[key], '%s%s' % (path, key), depth + 1, out)


def dump_copy(path):
    with pikepdf.open(path) as pdf:
        out = ['PAGES %d' % len(pdf.pages)]
        page = pdf.pages[0].obj
        for key in sorted(k for k in page.keys() if k != '/Parent'):
            _value(page[key], key, 0, out)
        if '/OCProperties' in pdf.Root:
            _value(pdf.Root.OCProperties, 'OC', 0, out)
        return out


def f32_only(python_line, rust_line):
    p, r = python_line.split(' '), rust_line.split(' ')
    if len(p) != 3 or len(r) != 3 or p[0] != 'NUM' or r[0] != 'NUM' or p[1] != r[1]:
        return False

    def value(text):
        return struct.unpack('<d', bytes.fromhex(text)[::-1])[0]
    return f32(value(p[2])) == value(r[2])


# ------------------------------------------------------------------ cases
def save(pdf, **kw):
    buf = io.BytesIO()
    pdf.save(buf, **kw)
    return buf.getvalue()


def content(pdf, data=b'0 0 m 10 10 l S\n'):
    return pdf.make_stream(data)


def new_page(pdf, **keys):
    page = Dictionary(Type=Name.Page, **keys)
    if '/Contents' not in page:
        page.Contents = content(pdf)
    pdf.pages.append(pikepdf.Page(page))
    return pdf.pages[-1].obj


def annot(pdf, page, subtype, **keys):
    a = pdf.make_indirect(Dictionary(Type=Name.Annot, Subtype=Name('/' + subtype),
                                     Rect=Array([10, 10, 100, 50]), **keys))
    if '/Annots' not in page:
        page.Annots = Array()
    page.Annots.append(a)
    return a


def font_resources(pdf):
    font = pdf.make_indirect(Dictionary(Type=Name.Font, Subtype=Name.Type1, BaseFont=Name.Helvetica))
    return Dictionary(Font=Dictionary(F1=font), ProcSet=Array([Name.PDF, Name.Text]))


def cases():
    out = []

    pdf = pikepdf.new()                                   # inherited boxes, resources, rotation
    for _ in range(3):
        new_page(pdf)
    pdf.Root.Pages.MediaBox = Array([0, 0, 612, 792])
    pdf.Root.Pages.CropBox = Array([10.5, 20.25, 600, 780.125])
    pdf.Root.Pages.Rotate = 270
    pdf.Root.Pages.Resources = font_resources(pdf)
    pdf.pages[1].obj.Rotate = 90
    pdf.pages[2].obj.MediaBox = Array([0, 0, 300.3, 400.7])
    out.append(('miras', save(pdf), None))

    pdf = pikepdf.new()                                   # own boxes and page keys
    page = new_page(pdf, MediaBox=Array([0, 0, 595.276, 841.89]),
                    CropBox=Array([5, 5, 590, 836]), Rotate=180, UserUnit=2,
                    Resources=font_resources(pdf),
                    Group=Dictionary(S=Name.Transparency, CS=Name.DeviceRGB, I=True),
                    Contents=content(pdf, b'BT /F1 12 Tf 72 720 Td (Hi) Tj ET\n'))
    page.Thumb = content(pdf, b'x')                       # not copied by either side
    out.append(('kendi', save(pdf), None))

    pdf = pikepdf.new()                                   # two annotations with links
    target = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
    page = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
    first = annot(pdf, page, 'Text', Contents=String('note'), P=page,
                  Dest=Array([target, Name.Fit]), StructParent=3,
                  C=Array([1, 0.5, 0]))
    popup = annot(pdf, page, 'Popup', Parent=first, Open=False)
    first.Popup = popup
    annot(pdf, page, 'Square', A=Dictionary(S=Name.GoTo, D=Array([target, Name.Fit])),
          AA=Dictionary(), IRT=first, PA=first, BS=Dictionary(W=2),
          AP=Dictionary(N=pdf.make_stream(b'0 0 1 rg 0 0 10 10 re f\n',
                                          BBox=Array([0, 0, 10, 10]), Subtype=Name.Form,
                                          Type=Name.XObject)))
    out.append(('aciklama', save(pdf), None))

    pdf = pikepdf.new()                                   # form field: both give NONE
    page = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
    field = annot(pdf, page, 'Widget', FT=Name.Tx, T=String('f'))
    pdf.Root.AcroForm = Dictionary(Fields=Array([field]))
    out.append(('form', save(pdf), None))

    pdf = pikepdf.new()                                   # widget without AcroForm: copied
    page = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
    annot(pdf, page, 'Widget', FT=Name.Btn, P=page)
    out.append(('alansiz-widget', save(pdf), None))

    pdf = pikepdf.new()                                   # AcroForm but no widget on page
    page = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
    annot(pdf, page, 'Text', Contents=String('n'))
    pdf.Root.AcroForm = Dictionary(Fields=Array())
    out.append(('widgetsiz-form', save(pdf), None))

    for name, value in (('annots-sayi', 5), ('annots-sozluk', Dictionary(X=1)),
                        ('annots-null', Array([None])), ('annots-sayi-ogesi', Array([7])),
                        ('annots-bos', Array())):
        pdf = pikepdf.new()                               # malformed /Annots
        page = new_page(pdf, MediaBox=Array([0, 0, 200, 200]))
        page.Annots = value
        out.append((name, save(pdf), None))

    pdf = pikepdf.new()                                   # several content streams
    zipped = pdf.make_stream(zlib.compress(b'1 0 0 RG 0 0 m 50 50 l S\n'))
    zipped.Filter = Name.FlateDecode
    new_page(pdf, MediaBox=Array([0, 0, 200, 200]),
             Contents=Array([content(pdf, b'q\n'), zipped, content(pdf, b'Q\n')]))
    out.append(('cok-akis', save(pdf), None))

    pdf = pikepdf.new()                                   # optional content
    ocg = pdf.make_indirect(Dictionary(Type=Name.OCG, Name=String('Layer 1')))
    pdf.Root.OCProperties = Dictionary(OCGs=Array([ocg]),
                                       D=Dictionary(ON=Array([ocg]), Order=Array([ocg])))
    new_page(pdf, MediaBox=Array([0, 0, 200, 200]),
             Resources=Dictionary(Properties=Dictionary(OC1=ocg)),
             Contents=content(pdf, b'/OC /OC1 BDC 0 0 m 9 9 l S EMC\n'))
    out.append(('katman', save(pdf), None))

    pdf = pikepdf.new()                                   # encrypted file
    new_page(pdf, MediaBox=Array([0, 0, 200, 200]), Resources=font_resources(pdf),
             Contents=content(pdf, b'BT /F1 9 Tf (secret) Tj ET\n'))
    annot(pdf, pdf.pages[0].obj, 'Text', Contents=String('gizli not'))
    out.append(('sifreli', save(pdf, encryption=pikepdf.Encryption(
        user=PASSWORD, owner='owner', R=4)), PASSWORD))

    pdf = pikepdf.new()                                   # inherited from two levels up
    new_page(pdf)
    root = pdf.Root.Pages
    root.MediaBox = Array([0, 0, 400, 500])
    root.Rotate = 90
    mid = pdf.make_indirect(Dictionary(Type=Name.Pages, Kids=Array(), Count=0, Parent=root))
    page = pdf.make_indirect(Dictionary(Type=Name.Page, Parent=mid, Contents=content(pdf)))
    mid.Kids.append(page)
    mid.Count = 1
    root.Kids.append(mid)
    root.Count = 2
    out.append(('iki-kat', save(pdf), None))
    return out


# ------------------------------------------------------------------ Python side
def python_copy(pdf, page):
    fake = types.SimpleNamespace(PdfDocument=lambda data, password=None: data)
    real = document.pdfium
    document.pdfium = fake
    try:
        return document.Document._single_page(types.SimpleNamespace(pdf=pdf), page)
    except Exception:
        return None
    finally:
        document.pdfium = real


def main():
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'tek_sayfa'
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    case_list = cases()
    expected_status = {}
    for name, data, password in case_list:
        (work / ('case-%s.pdf' % name)).write_bytes(data)
        if password:
            (work / ('case-%s.pw' % name)).write_text(password)
        with pikepdf.open(io.BytesIO(data), password=password or '') as pdf:
            for page in range(len(pdf.pages)):
                copy = python_copy(pdf, page)
                if copy is None:
                    expected_status[(name, page)] = 'NONE'
                else:
                    (work / ('py-%s-%d.pdf' % (name, page))).write_bytes(copy)
                    expected_status[(name, page)] = 'OK'

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-pdf', '--example',
         'dump_tek_sayfa', '--', str(work)],
        cwd=str(RUST), capture_output=True, text=True)
    if run.returncode != 0:
        print('Rust dumper failed (exit=%d).' % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1
    actual_status = {}
    real, known = [], []
    for line in run.stdout.splitlines():
        parts = line.split()
        if parts[0] == 'OPEN':
            real.append('Rust acamadi: %s' % parts[1])
        elif parts[0] == 'PAGE':
            actual_status[(parts[1], int(parts[2]))] = parts[3]

    lines = 0
    for key in sorted(set(expected_status) | set(actual_status)):
        e, a = expected_status.get(key, '<yok>'), actual_status.get(key, '<yok>')
        if e != a:
            real.append('%s sayfa %d: Python %s | Rust %s' % (key[0], key[1], e, a))
            continue
        if e != 'OK':
            continue
        p = dump_copy(work / ('py-%s-%d.pdf' % key))
        r = dump_copy(work / ('rust-%s-%d.pdf' % key))
        for i in range(max(len(p), len(r))):
            lines += 1
            pl = p[i] if i < len(p) else '<yok>'
            rl = r[i] if i < len(r) else '<yok>'
            if pl == rl:
                continue
            item = '%s sayfa %d satir %d\n  Python: %s\n  Rust  : %s' % (key[0], key[1], i + 1, pl, rl)
            (known if f32_only(pl, rl) else real).append(item)

    statuses = sorted(expected_status.items())
    print('%d vaka, %d sayfa (%d kopya, %d NONE), %d satir karsilastirildi' % (
        len(case_list), len(statuses), sum(1 for _, s in statuses if s == 'OK'),
        sum(1 for _, s in statuses if s == 'NONE'), lines))
    if known:
        print('bilinen sapma (docs/DURUM.md, 9. sapma, f32): %d satir' % len(known))
    if real:
        print('GERCEK FARK: %d' % len(real))
        for item in real[:12]:
            print(item)
        return 1
    print('GERCEK FARK YOK' if known else 'FARK YOK')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
