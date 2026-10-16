"""Dogrulama betigi (A4/4): Python insert.py ile Rust insert.rs ayni baytlari mi uretiyor?

Her vaka bir sayfa (var olan fontlar/XObject'ler + bir icerik akisi) ve bir ekleme
islemi (metin / goruntu / cizgi / dikdortgen). Iki taraf ayni sayfayi kurar, ayni
islemi yapar ve sonucta olusan **butun icerik akisini** hex olarak basar: karsilastirma
bayt birebir. Ayrica yeni nesnenin indeksi, sayfadaki nesne turleri ve islemden sonraki
kaynak adlari karsilastirilir (yeni kaynak dogru adi mi aldi: /Fpe1, /Impe1, ...).

Icerik akislari sentetik ve ASCII; gercek belge okunmaz (7. degismez).

Bir sozlesme: yuklenemeyen eklemede yalnizca hatanin **turu** karsilastirilir
(eksik glif mi, baska bir duzenleme hatasi mi), metni degil.
"""
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.editor import PageEditor  # noqa: E402
from pdfedit.core.fonts import MissingGlyphs  # noqa: E402
from pdfedit.core.insert import add_image, add_line, add_rect, add_text  # noqa: E402

# ---------------------------------------------------------------- kaynaklar
# Sayfada bastan beri duran fontlar; sozdizimi hem Python hem Rust tarafinda ayni.
HELVETICA = ('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica'
             ' /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126'
             ' /Widths [%s] >>' % ' '.join(['500'] * 95))
COURIER = ('<< /Type /Font /Subtype /Type1 /BaseFont /Courier'
           ' /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126'
           ' /Widths [%s] >>' % ' '.join(['600'] * 95))
# Iki baytli (Type0) font: metin hex dizge olarak yazilmali
TYPE0 = ('<< /Type /Font /Subtype /Type0 /BaseFont /Gomulu /Encoding /Identity-H >>')
# Gomulu fontun /ToUnicode'u yok, bu yuzden hicbir karakteri yazilamaz
IMAGE = ('<< /Type /XObject /Subtype /Image /Width 2 /Height 2'
         ' /ColorSpace /DeviceGray /BitsPerComponent 8 >>')
FORM = '<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] >>'


def sayfa(pdf, fonts, xobjects, content):
    """Vakanin anlattigi sayfayi kurar."""
    page = pdf.add_blank_page(page_size=(200, 100))
    res = pikepdf.Dictionary()
    if fonts:
        bucket = pikepdf.Dictionary()
        for name, text in fonts:
            bucket['/' + name] = pdf.make_indirect(
                pikepdf.Object.parse(text.encode('ascii')))
        res['/Font'] = bucket
    if xobjects:
        bucket = pikepdf.Dictionary()
        for name, text in xobjects:
            bucket['/' + name] = pdf.make_indirect(
                pikepdf.Object.parse(text.encode('ascii')))
        res['/XObject'] = bucket
    page.obj.Resources = res
    page.obj.Contents = pdf.make_stream(content.encode('latin-1'))
    return page


def dump_python(case):
    """Vakanin Python tarafindaki ciktisi; Rust tarafi ayni satirlari basmali."""
    pdf = pikepdf.new()
    sayfa(pdf, case['fonts'], case['xobjects'], case['body'])
    ed = PageEditor(pdf, 0)

    yeni_font = pdf.make_indirect(pikepdf.Object.parse(case['newfont'].encode('ascii')))
    yeni_xobj = pdf.make_indirect(pikepdf.Object.parse(case['newxobj'].encode('ascii')))
    islem = case['add']
    try:
        if islem[0] == 'TEXT':
            size, r, g, b, ox, oy, rx, ry, ux, uy, text = islem[1:]
            new = add_text(ed, yeni_font, text, size, (r, g, b), (ox, oy), (rx, ry), (ux, uy))
            index = new[0] if new else None
        elif islem[0] == 'IMAGE':
            ox, oy, rx, ry, ux, uy, w, h = islem[1:]
            index = add_image(ed, yeni_xobj, (ox, oy), w, h, (rx, ry), (ux, uy))
        elif islem[0] == 'LINE':
            x0, y0, x1, y1, r, g, b, width = islem[1:]
            index = add_line(ed, (x0, y0), (x1, y1), (r, g, b), width)
        else:
            x0, y0, x1, y1, has_s, sr, sg, sb, has_f, fr, fg, fb, width = islem[1:]
            index = add_rect(ed, (x0, y0), (x1, y1),
                             (sr, sg, sb) if has_s else None,
                             (fr, fg, fb) if has_f else None, width)
    except MissingGlyphs:
        return ['ERR GLYPHS']
    except Exception:
        return ['ERR EDIT']
    if index is None:
        return ['ERR EDIT']

    res = ed.page.Resources
    adlar = lambda key: ','.join(sorted(k[1:] for k in res.get('/' + key, {}).keys()))  # noqa: E731
    return [
        'INDEX %d' % index,
        'DATA %s' % ed.data.hex(),
        'KINDS %s' % ','.join(o.kind.name for o in ed.objects),
        'FONTS %s' % adlar('Font'),
        'XOBJS %s' % adlar('XObject'),
    ]


# ---------------------------------------------------------------- vakalar
# Sayfa kurulumlari: (fontlar, xobjectler) — yeni kaynagin alacagi adi belirler.
PAGES = {
    'bos': ([], []),
    'f1': ([('F1', HELVETICA)], [('Im0', IMAGE)]),
    'f1f2': ([('F1', HELVETICA), ('F2', COURIER)], [('Im0', IMAGE), ('Fx', FORM)]),
    # ad cakismasi: /Fpe1 ve /Impe1 zaten dolu, yenisi /Fpe2 ve /Impe2 olmali
    'dolu': ([('Fpe1', HELVETICA)], [('Impe1', IMAGE)]),
    'dolu2': ([('Fpe1', HELVETICA), ('Fpe2', COURIER)], [('Impe1', IMAGE), ('Impe3', FORM)]),
}

# Icerik akislari: append_isolated'in ne eklemesi gerektigini belirler.
BODIES = {
    'bos': '',
    'duz': '0 0 10 10 re f',
    'ctm': 'q 2 0 0 2 10 20 cm 0 0 5 5 re f Q 3 0 0 3 0 0 cm',
    'ctm-tekil': '0 0 0 0 0 0 cm 0 0 10 10 re f',
    'metin': 'BT /F1 12 Tf (AB) Tj ET',
    'bitmemis-q': 'q 1 0 0 1 5 5 cm 0 0 2 2 re f',
}

# Yeni eklenecek font: tek baytli ya da iki baytli
NEW_FONTS = {'tekbayt': HELVETICA, 'ikibayt': TYPE0}

ADDS = [
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'AB'),
    ('TEXT', 12.0, 1.0, 0.5, 0.25, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'AB'),
    ('TEXT', 7.5, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 'tek satir'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'bir\niki\nuc'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'bir\r\niki\ruc'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'bir\n\nuc'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, '\nbir'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, ''),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, '\n\n'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'Sarı ğüş'),
    ('TEXT', 0.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'AB'),
    ('TEXT', -3.0, 0.0, 0.0, 0.0, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'AB'),
    ('TEXT', 12.0, 2.0, -1.0, 0.5, 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 'AB'),
    # dondurulmus sayfa: right/up dik olmayan yonler
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 0.0, 1.0, -1.0, 0.0, 'AB'),
    ('TEXT', 12.0, 0.0, 0.0, 0.0, 10.0, 20.0, 0.6, 0.8, -0.8, 0.6, 'AB'),

    ('IMAGE', 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 100.0, 50.0),
    ('IMAGE', 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0),
    ('IMAGE', 10.0, 20.0, 0.0, 1.0, -1.0, 0.0, 100.0, 50.0),
    ('IMAGE', 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 0.0, 50.0),
    ('IMAGE', 10.0, 20.0, 1.0, 0.0, 0.0, 1.0, 100.0, -5.0),
    ('IMAGE', 1.5, -2.25, 1.0, 0.0, 0.0, 1.0, 33.3, 44.4),

    ('LINE', 0.0, 0.0, 100.0, 50.0, 0.0, 0.0, 0.0, 1.0),
    ('LINE', 0.0, 0.0, 100.0, 50.0, 1.0, 0.0, 0.0, 3.5),
    ('LINE', 10.0, 10.0, 10.0, 10.0, 0.0, 0.0, 0.0, 1.0),
    ('LINE', 0.0, 0.0, 100.0, 50.0, 0.0, 0.0, 0.0, 0.0),
    ('LINE', 0.0, 0.0, 100.0, 50.0, 0.0, 0.0, 0.0, -2.0),
    ('LINE', 0.0, 0.0, 100.0, 50.0, 2.0, -1.0, 0.5, 1.0),
    ('LINE', -5.5, 3.25, 7.125, -9.0, 0.2, 0.4, 0.6, 0.25),

    ('RECT', 0.0, 0.0, 100.0, 50.0, 1, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 1.0),
    ('RECT', 0.0, 0.0, 100.0, 50.0, 0, 0.0, 0.0, 0.0, 1, 1.0, 0.0, 0.0, 1.0),
    ('RECT', 0.0, 0.0, 100.0, 50.0, 1, 0.0, 0.0, 1.0, 1, 1.0, 1.0, 0.0, 2.0),
    ('RECT', 0.0, 0.0, 100.0, 50.0, 0, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 1.0),
    ('RECT', 100.0, 50.0, 0.0, 0.0, 1, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 1.0),
    ('RECT', 10.0, 10.0, 10.0, 10.0, 1, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 1.0),
    ('RECT', 10.0, 10.0, 60.0, 10.0, 1, 0.0, 0.0, 0.0, 0, 0.0, 0.0, 0.0, 1.0),
    ('RECT', 10.0, 10.0, 10.0, 60.0, 0, 0.0, 0.0, 0.0, 1, 0.0, 1.0, 0.0, 1.0),
    ('RECT', -1.5, -2.5, 3.75, 4.125, 1, 0.1, 0.2, 0.3, 1, 0.4, 0.5, 0.6, 0.75),
]


def cases():
    """Sayfa x icerik x ekleme; metin eklemeleri ayrica iki font turuyle denenir."""
    out = []
    for page_name, (fonts, xobjects) in PAGES.items():
        for body_name, body in BODIES.items():
            for add in ADDS:
                font_names = NEW_FONTS.items() if add[0] == 'TEXT' else [('tekbayt', HELVETICA)]
                for font_name, newfont in font_names:
                    out.append({
                        'ad': '%s|%s|%s%s|%s' % (page_name, body_name, add[0],
                                                 '-' + font_name if add[0] == 'TEXT' else '',
                                                 add[-1] if add[0] == 'TEXT' else add[1:]),
                        'fonts': fonts, 'xobjects': xobjects, 'body': body,
                        'newfont': newfont, 'newxobj': IMAGE, 'add': add,
                    })
    return out


def case_file(case):
    lines = ['FONT %s %s' % (n, t.encode('ascii').hex()) for n, t in case['fonts']]
    lines += ['XOBJ %s %s' % (n, t.encode('ascii').hex()) for n, t in case['xobjects']]
    lines.append('NEWFONT %s' % case['newfont'].encode('ascii').hex())
    lines.append('NEWXOBJ %s' % case['newxobj'].encode('ascii').hex())
    lines.append('BODY %s' % case['body'].encode('latin-1').hex())
    islem = case['add']
    parcalar = [islem[0]]
    for value in islem[1:]:
        if isinstance(value, str):
            # metin isaretli gider: hex'i sayiya benzeyebilir ("AB" -> 4142)
            parcalar.append('T:' + value.encode('utf-8').hex())
        else:
            parcalar.append(repr(float(value)))
    lines.append('ADD %s' % ' '.join(parcalar))
    return '\n'.join(lines)


def main():
    vakalar = cases()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_insert'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.txt'):
        old.unlink()

    sahip = {}
    for i, case in enumerate(vakalar):
        ad = '%05d.txt' % i
        sahip[ad] = case
        (work / ad).write_text(case_file(case), encoding='ascii')

    beklenen = {}
    for i, case in enumerate(vakalar):
        ad = '%05d.txt' % i
        try:
            beklenen[ad] = dump_python(case)
        except Exception as exc:            # harness hatasi: goster, gizleme
            beklenen[ad] = ['HARNESS %s: %s' % (type(exc).__name__, exc)]

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_inserts', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-4000:])
        return 1

    alinan, dosya = {}, None
    out = run.stdout.decode('utf-8').replace(chr(13), '').strip(chr(10))
    for line in out.split(chr(10)):
        if line.startswith('# '):
            dosya = line[2:]
            alinan[dosya] = []
        elif dosya is not None:
            alinan[dosya].append(line)

    satir, farklar = 0, []
    for ad, exp in sorted(beklenen.items()):
        act = alinan.get(ad, ['<vaka yok>'])
        satir += max(len(exp), len(act))
        for i in range(max(len(exp), len(act))):
            e = exp[i] if i < len(exp) else '<yok>'
            a = act[i] if i < len(act) else '<yok>'
            if e != a:
                farklar.append((ad, e, a))

    print('%d vaka, %d satir karsilastirildi' % (len(vakalar), satir))
    if not farklar:
        print('FARK YOK')
        return 0
    print('FARK: %d satir, %d vaka' % (len(farklar), len({d[0] for d in farklar})))
    for dosya, exp_line, act_line in farklar[:12]:
        print('--- %s (%s)' % (dosya, sahip[dosya]['ad'][:70]))
        print('  python: %s' % exp_line[:300])
        print('  rust  : %s' % act_line[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
