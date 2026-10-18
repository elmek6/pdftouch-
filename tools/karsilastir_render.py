"""Dogrulama betigi (B0/4): Python ui/document.py'nin PDFium yarisi ile Rust tarafindaki
pdftouch-pdfium ayni mi?

Her vaka kodla uretilen bir PDF dosyasidir (`case-<ad>.pdf`). Iki taraf ayni dosyayi acar
ve her sayfa icin PDFium'un gosterdigi her seyi basar: goruntulenen boyut, aygit matrisi,
gorunur nesnelerin turleri ve sinirlari, bir de sayfanin duzenlenebilir olup olmadigi
(1. degismez: yorumlayicinin turleri ile PDFium'un turleri ayni sirada ayni liste).
Sonra 0. sayfa duzenlenir ve ayni sayfa yeniden basilir — bu kaplama (overlay) yoludur,
yani sayfa kendi tek sayfalik belgesinden gosterilir.

Vaka dosyalari burada pikepdf ile kodla uretilir; disaridan hicbir PDF okunmaz. Gercel
sayilar **ham bit** olarak basilir, yani karsilastirma tamdir.

Uc sozlesme (karsilastirilamayan, bilincli):
  * **Bitmap karsilastirilmaz.** Iki taraf ayni PDFium'u cagiriyor ama olcek, bicim ve
    arabellek adimi arayuzun karari; karsilastirilan sey geometri ve nesne listesi.
  * Nesne numaralari ve dosya baytlari karsilastirilmaz (DURUM.md'deki 8. sapma).
  * Python tarafinda `Document` Qt'siz kurulur (`Document(None, data=...)`), yani
    arayuzun onbellekleri yok; karsilastirilan sey `layout()`in verdigi.

Calistirma:
    python tools\\karsilastir_render.py %TEMP%\\pdftouch-dogrulama
Beklenen cikti: "FARK YOK" ve exit=0.
"""
import io
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.kinds import Kind  # noqa: E402
from pdfedit.ui.document import Document  # noqa: E402

# Rust tarafindaki dumper ile ayni duzenleme
EDIT_WIDTH = 4.0


def bits(value):
    """Bir gercel sayinin ham bitleri (16 hex hane)."""
    return struct.pack('>d', float(value)).hex()


# ------------------------------------------------------------------ vaka dosyalari
def pdf_of(pages, extra=None, inherited=False, crop=None, rotate=None):
    """Sayfa basina bir cizgi/metin/goruntu cizen bir PDF."""
    pdf = pikepdf.new()
    font = pdf.make_indirect(pikepdf.Dictionary(
        Type=pikepdf.Name.Font, Subtype=pikepdf.Name.Type1, BaseFont=pikepdf.Name.Helvetica))
    for i in range(pages):
        content = extra if extra is not None else (
            '0 0 1 RG %d %d m %d %d l S\n'
            'BT /F1 12 Tf 20 70 Td (hello) Tj ET\n'
            'q 20 0 0 20 100 20 cm BI /W 2 /H 2 /CS /G /BPC 8 ID \x01\x02\x03\x04 EI Q\n'
            % (10 + i, 10 + i, 60 + i, 60 + i))
        d = pikepdf.Dictionary(Type=pikepdf.Name.Page,
                               Contents=pdf.make_stream(content.encode('latin-1')))
        d.Resources = pikepdf.Dictionary(Font=pikepdf.Dictionary(F1=font))
        if not inherited:
            d.MediaBox = pikepdf.Array([0.0, 0.0, 200.0, 100.0])
        if crop is not None:
            d.MediaBox = pikepdf.Array([0.0, 0.0, 300.0, 200.0])
            d.CropBox = pikepdf.Array([float(v) for v in crop])
        if rotate is not None:
            d.Rotate = rotate
        pdf.pages.append(pikepdf.Page(d))
    if inherited:
        pdf.Root.Pages.MediaBox = pikepdf.Array([0.0, 0.0, 200.0, 100.0])
    buf = io.BytesIO()
    pdf.save(buf)
    return buf.getvalue()


def form_pdf():
    """Bir form XObject cizen sayfa (PDFium bunu tek nesne sayar)."""
    pdf = pikepdf.new()
    form = pdf.make_stream(b'0 0 1 rg 0 0 20 20 re f')
    form.Type = pikepdf.Name.XObject
    form.Subtype = pikepdf.Name.Form
    form.BBox = pikepdf.Array([0.0, 0.0, 20.0, 20.0])
    d = pikepdf.Dictionary(
        Type=pikepdf.Name.Page,
        MediaBox=pikepdf.Array([0.0, 0.0, 200.0, 100.0]),
        Contents=pdf.make_stream(b'q 1 0 0 1 30 30 cm /Fm1 Do Q\n0 0 0 RG 5 5 m 50 50 l S'))
    d.Resources = pikepdf.Dictionary(XObject=pikepdf.Dictionary(Fm1=form))
    pdf.pages.append(pikepdf.Page(d))
    buf = io.BytesIO()
    pdf.save(buf)
    return buf.getvalue()


def shading_pdf():
    """Bir gecis (shading) ve bir dolu dikdortgen."""
    pdf = pikepdf.new()
    shading = pdf.make_indirect(pikepdf.Dictionary(
        ShadingType=2, ColorSpace=pikepdf.Name.DeviceRGB,
        Coords=pikepdf.Array([0.0, 0.0, 100.0, 0.0]),
        Function=pdf.make_indirect(pikepdf.Dictionary(
            FunctionType=2, Domain=pikepdf.Array([0.0, 1.0]),
            C0=pikepdf.Array([1.0, 0.0, 0.0]), C1=pikepdf.Array([0.0, 0.0, 1.0]), N=1))))
    d = pikepdf.Dictionary(
        Type=pikepdf.Name.Page,
        MediaBox=pikepdf.Array([0.0, 0.0, 200.0, 100.0]),
        Contents=pdf.make_stream(b'q 0 0 100 100 re W n /Sh1 sh Q\n1 0 0 rg 120 10 40 40 re f'))
    d.Resources = pikepdf.Dictionary(Shading=pikepdf.Dictionary(Sh1=shading))
    pdf.pages.append(pikepdf.Page(d))
    buf = io.BytesIO()
    pdf.save(buf)
    return buf.getvalue()


def vakalar():
    """Her vaka: ad ve PDF baytlari."""
    return [
        ('mixed', pdf_of(1)),
        ('mixed-3', pdf_of(3)),
        ('inherited', pdf_of(2, inherited=True)),
        ('crop', pdf_of(1, crop=(10.5, 20.25, 260.75, 180.125))),
        ('rotate-90', pdf_of(1, rotate=90)),
        ('rotate-180', pdf_of(1, rotate=180)),
        ('rotate-270', pdf_of(1, rotate=270)),
        ('rotate-crop', pdf_of(1, crop=(10.0, 20.0, 260.0, 180.0), rotate=90)),
        ('empty', pdf_of(1, extra='')),
        ('single-point-path', pdf_of(1, extra='0 0 1 RG 10 10 m S\n20 20 m 60 60 l S')),
        ('many-paths', pdf_of(1, extra=''.join(
            '%d %d m %d %d l S\n' % (i, i, i + 5, i + 5) for i in range(1, 30)))),
        ('text-only', pdf_of(1, extra='BT /F1 24 Tf 10 40 Td (ABC) Tj 0 -20 Td (def) Tj ET')),
        ('form', form_pdf()),
        ('shading', shading_pdf()),
    ]


# ------------------------------------------------------------------ Python dokumcu
def dump_layout(doc, page, label, out):
    try:
        kinds = [o.kind for o in doc.editor(page).objects]
    except Exception:
        kinds = []
    lay = doc.layout(page)
    try:
        editable = doc.editable(page)
    except Exception:
        editable = False
    out.append('%s %d SIZE %s %s ERR %d' % (
        label, page, bits(lay.size[0]), bits(lay.size[1]), int(bool(lay.error))))
    m = lay.to_device
    out.append('%s %d MATRIX %s %s %s %s %s %s' % (
        label, page, bits(m.a), bits(m.b), bits(m.c), bits(m.d), bits(m.e), bits(m.f)))
    out.append('%s %d KINDS %s' % (label, page, ','.join(k.name for k in lay.kinds)))
    for index, b in enumerate(lay.bounds):
        out.append('%s %d BOUNDS %d %s %s %s %s' % (
            label, page, index, bits(b[0]), bits(b[1]), bits(b[2]), bits(b[3])))
    out.append('%s %d EDITABLE %d' % (label, page, int(bool(editable))))
    assert isinstance(kinds, list) and all(isinstance(k, Kind) for k in kinds)


def dump_python(path):
    out = ['CASE %s' % path.stem]
    try:
        doc = Document(None, data=path.read_bytes())
    except Exception:
        out.append('OPEN ERR')
        return out
    out.append('PAGES %d' % doc.page_count)
    for page in range(doc.page_count):
        dump_layout(doc, page, 'PAGE', out)
    try:
        doc.edit(0, lambda ed: ed.set_path_style(0, line_width=EDIT_WIDTH))
        edited = True
    except Exception:
        edited = False
    out.append('EDIT %d' % int(edited))
    if edited:
        dump_layout(doc, 0, 'AFTER', out)
    return out


# ------------------------------------------------------------------ Rust dokumcu
def dump_rust(folder):
    cmd = ['cargo', 'run', '--quiet', '-p', 'pdftouch-pdfium',
           '--example', 'dump_render', '--', str(folder)]
    run = subprocess.run(cmd, cwd=str(RUST), capture_output=True, text=True)
    if run.returncode != 0:
        print(run.stdout[-4000:])
        print(run.stderr[-4000:], file=sys.stderr)
        raise SystemExit('dump_render calismadi (exit=%d)' % run.returncode)
    return run.stdout.splitlines()


# ------------------------------------------------------------------ karsilastirma
def main():
    if len(sys.argv) < 2:
        raise SystemExit('kullanim: karsilastir_render.py <klasor>')
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    for old in folder.glob('case-*.pdf'):
        old.unlink()

    cases = vakalar()
    for name, data in cases:
        (folder / ('case-%s.pdf' % name)).write_bytes(data)

    python_lines = []
    # Rust tarafi dosya adina gore siralar; ayni siralamayi kullan
    for name in sorted((n for n, _ in cases), key=lambda n: 'case-%s.pdf' % n):
        python_lines.extend(dump_python(folder / ('case-%s.pdf' % name)))
    rust_lines = dump_rust(folder)

    (folder / 'render-python.txt').write_text('\n'.join(python_lines), encoding='ascii')
    (folder / 'render-rust.txt').write_text('\n'.join(rust_lines), encoding='ascii')

    print('%d vaka, %d satir' % (len(cases), len(python_lines)))
    farklar = 0
    for i in range(max(len(python_lines), len(rust_lines))):
        p = python_lines[i] if i < len(python_lines) else '<yok>'
        r = rust_lines[i] if i < len(rust_lines) else '<yok>'
        if p != r:
            farklar += 1
            if farklar <= 20:
                print('FARK satir %d:\n  python: %s\n  rust  : %s' % (i + 1, p, r))
    if farklar:
        print('FARK VAR: %d satir' % farklar)
        raise SystemExit(1)
    print('FARK YOK')


if __name__ == '__main__':
    main()
