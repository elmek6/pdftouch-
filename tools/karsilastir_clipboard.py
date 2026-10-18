"""Dogrulama betigi (A4/5): Python clipboard.py ile Rust clipboard.rs ayni mi?

Her vaka bir kaynak sayfa (kaynaklar + icerik akisi), bir hedef sayfa ve bir islem
(kopyala-yapistir / one getir / arkaya gonder). Iki taraf ayni iki sayfayi kurar, ayni
islemi yapar ve su satirlari basar:

  SNIP  her nesnenin tek basina kopyasi (q ... Q), bayt birebir
  CLIP  panoya giden govde + kullanilan kaynaklarin (kova, ad) listesi, sirasiyla
  PASTE her yapistirmanin urettigi nesne araligi
  DATA  yapistirmadan sonra hedef sayfanin **butun** icerik akisi
  NAMES islemden sonra hedef sayfadaki kaynak adlari (ad cakismasi: /F1 -> /F1_c1)
  KINDS sayfadaki nesne turleri

Icerik akislari sentetik ve ASCII; gercek belge okunmaz (7. degismez).

Iki sozlesme (karsilastirilamayan, bilincli):
  * basarisiz islemde yalnizca **basarisizlik** karsilastirilir, gerekcesi degil.
  * kaynaklarin PDF nesnesi olarak kopyalanmasi (holder dosyasi, copy_foreign) ve
    panoya yazilip okunmasi (to_bytes / from_bytes) nesne modeli isidir, B0/B7'de
    gelecek; burada **hangi** kaynagin **hangi adi** aldigi karsilastirilir.
"""
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.clipboard import (copy_objects, paste_all, snippet,  # noqa: E402
                                    to_back, to_front)
from pdfedit.core.editor import PageEditor  # noqa: E402

# Kaynak sozlukleri: Python ve Rust ayni PDF sozdizimini okur.
HELVETICA = ('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica'
             ' /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126'
             ' /Widths [%s] >>' % ' '.join(['500'] * 95))
COURIER = ('<< /Type /Font /Subtype /Type1 /BaseFont /Courier'
           ' /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126'
           ' /Widths [%s] >>' % ' '.join(['600'] * 95))
IMAGE = ('<< /Type /XObject /Subtype /Image /Width 2 /Height 2'
         ' /ColorSpace /DeviceGray /BitsPerComponent 8 >>')
FORM = '<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] >>'
EXTGSTATE = '<< /Type /ExtGState /ca 0.5 /CA 0.5 >>'
SHADING = '<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 1 1] >>'
COLORSPACE = '[ /ICCBased 5 ]'
PATTERN = '<< /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 4 4] /XStep 4 /YStep 4 >>'

# Kova adi -> (Python /Resources anahtari, sozdizimi)
KATEGORI = {
    'FONT': 'Font', 'XOBJ': 'XObject', 'EGS': 'ExtGState',
    'SH': 'Shading', 'CS': 'ColorSpace', 'PAT': 'Pattern',
}


def sayfa(pdf, kaynaklar, content, paylasilan=None):
    """Vakanin anlattigi sayfayi kurar; `paylasilan` kaynaklar baska sayfadan gelir."""
    page = pdf.add_blank_page(page_size=(200, 100))
    res = pikepdf.Dictionary()
    for kova, ad, metin in kaynaklar:
        key = '/' + KATEGORI[kova]
        if key not in res:
            res[key] = pikepdf.Dictionary()
        res[key]['/' + ad] = pdf.make_indirect(pikepdf.Object.parse(metin.encode('ascii')))
    for kova, ad, obj in (paylasilan or []):
        key = '/' + KATEGORI[kova]
        if key not in res:
            res[key] = pikepdf.Dictionary()
        res[key]['/' + ad] = obj
    page.obj.Resources = res
    page.obj.Contents = pdf.make_stream(content.encode('latin-1'))
    return page


def adlar(res):
    """Sayfadaki kaynak adlari, Rust tarafiyla ayni bicimde."""
    out = []
    for kova in ('Font', 'XObject', 'ExtGState', 'Shading', 'ColorSpace', 'Pattern'):
        bucket = res.get('/' + kova)
        if bucket is None or not len(bucket):
            continue
        out.append('%s:%s' % (kova, '+'.join(sorted(k[1:] for k in bucket.keys()))))
    return ' '.join(out)


def dump_python(case):
    """Vakanin Python tarafindaki ciktisi; Rust tarafi ayni satirlari basmali."""
    pdf = pikepdf.new()
    src_page = sayfa(pdf, case['src'], case['body'])
    ed = PageEditor(pdf, 0)

    out = []
    for i in range(len(ed.objects)):
        try:
            out.append('SNIP %d %s' % (i, snippet(ed, i).hex()))
        except Exception:
            out.append('SNIP %d ERR' % i)

    islem = case['do']
    if islem[0] in ('FRONT', 'BACK'):
        fn = to_front if islem[0] == 'FRONT' else to_back
        moved = fn(ed, islem[1])
        return out + ['MOVED %d' % moved, 'DATA %s' % ed.data.hex()]

    same_page, times, indices = islem[1], islem[2], list(islem[3:])
    clip = copy_objects(ed, indices, (1.0, 2.0, 3.0, 4.0), 0)
    out.append('CLIP %s %d %s %s' % (
        clip.kind.name, clip.count, clip.body.hex(),
        ','.join('%s/%s' % (cat, name) for cat, name in clip.resources)))

    if same_page:
        hedef, hedef_pdf, hedef_index = ed, pdf, 0
    else:
        hedef_pdf = pikepdf.new()
        paylasilan = []
        for kova, ad in case['shared']:
            paylasilan.append((kova, ad, hedef_pdf.copy_foreign(
                src_page.Resources['/' + KATEGORI[kova]]['/' + ad])))
        sayfa(hedef_pdf, case['tsrc'], case['tbody'], paylasilan)
        hedef, hedef_index = PageEditor(hedef_pdf, 0), 0

    for round_ in range(times):
        new = paste_all(hedef, clip, hedef_index)
        out.append('PASTE %d %d %d' % (round_, new[0], new[-1] + 1))
    out.append('DATA %s' % hedef.data.hex())
    out.append('NAMES %s' % adlar(hedef.page.Resources))
    out.append('KINDS %s' % ','.join(o.kind.name for o in hedef.objects))
    return out


# ---------------------------------------------------------------- vakalar
# Kaynak sayfa kurulumlari: (kaynaklar, icerik akisi, nesne sayisi)
SOURCES = {
    'yol': ([], '1 0 0 RG 2 w 0 0 m 10 10 l S'),
    'yol-dolgu': ([], '0 0 1 rg 0 0 20 20 re f'),
    'metin': ([('FONT', 'F1', HELVETICA)], 'BT /F1 12 Tf (AB) Tj ET'),
    'metin-durumlu': ([('FONT', 'F1', HELVETICA)],
                      'BT /F1 12 Tf 2 Tc 3 Tw 90 Tz 14 TL 1 Ts 2 Tr '
                      '1 0 0 1 5 5 Tm (AB) Tj ET'),
    'metin-tirnak': ([('FONT', 'F1', HELVETICA)], "BT /F1 12 Tf 14 TL (A) ' ET"),
    'metin-cift-tirnak': ([('FONT', 'F1', HELVETICA)], 'BT /F1 12 Tf 14 TL 2 3 (A) " ET'),
    'metin-iki': ([('FONT', 'F1', HELVETICA), ('FONT', 'F2', COURIER)],
                  'BT /F1 12 Tf (A) Tj ET BT /F2 10 Tf (B) Tj ET'),
    'gorsel': ([('XOBJ', 'Im0', IMAGE)], 'q 20 0 0 10 5 5 cm /Im0 Do Q'),
    'form': ([('XOBJ', 'Fx', FORM)], 'q 1 0 0 1 5 5 cm /Fx Do Q'),
    'opaklik': ([('EGS', 'GS0', EXTGSTATE)], '/GS0 gs 0 0 10 10 re f'),
    'golge': ([('SH', 'Sh0', SHADING)], 'q 1 0 0 1 2 2 cm /Sh0 sh Q'),
    'renk-uzayi': ([('CS', 'CS0', COLORSPACE)], '/CS0 cs 0.1 0.2 0.3 sc 0 0 10 10 re f'),
    'desen': ([('CS', 'CS0', COLORSPACE), ('PAT', 'P0', PATTERN)],
              '/Pattern cs /P0 scn 0 0 10 10 re f'),
    'desen-kontur': ([('PAT', 'P0', PATTERN)],
                     '/Pattern CS /P0 SCN 0 0 m 10 10 l S'),
    'aygit-uzayi': ([], '/DeviceRGB cs 1 0 0 sc 0 0 10 10 re f'),
    'kirpma': ([], 'q 0 0 5 5 re W n 0 0 10 10 re f Q'),
    'kirpma-ic-ice': ([], 'q 0 0 20 20 re W n 2 0 0 2 1 1 cm 0 0 5 5 re W n '
                          '0 0 10 10 re f Q'),
    'kirpan-yol': ([], '0 0 5 5 re W n'),
    'ctm': ([], 'q 2 0 0 2 10 20 cm 0 0 5 5 re f Q'),
    'ctm-tekil': ([], 'q 0 0 0 0 0 0 cm 0 0 5 5 re f Q'),
    'cok-nesne': ([('FONT', 'F1', HELVETICA), ('XOBJ', 'Im0', IMAGE)],
                  'BT /F1 12 Tf (A) Tj ET 0 0 10 10 re f q 2 0 0 2 0 0 cm /Im0 Do Q'),
    'durum-yigini': ([('EGS', 'GS0', EXTGSTATE)],
                     '/GS0 gs 3 w [2 1] 0 d 1 J 1 j 0.5 0.5 0.5 RG 0 0 1 rg '
                     '0 0 10 10 re B'),
}

# Hedef sayfa kurulumlari: ad cakismasini denemek icin
TARGETS = {
    'bos': ([], ''),
    'ayni-adlar': ([('FONT', 'F1', COURIER), ('XOBJ', 'Im0', FORM),
                    ('EGS', 'GS0', EXTGSTATE), ('SH', 'Sh0', SHADING),
                    ('CS', 'CS0', COLORSPACE), ('PAT', 'P0', PATTERN)], '0 0 1 1 re f'),
    'cakisma-zinciri': ([('FONT', 'F1', COURIER), ('FONT', 'F1_c1', COURIER),
                         ('FONT', 'F1_c2', COURIER)], ''),
    'dolu': ([('FONT', 'FX', COURIER)], 'q 2 0 0 2 0 0 cm 0 0 3 3 re f Q'),
}


def cases():
    """Her kaynak sayfa x (ayni sayfaya yapistir / hedefe yapistir / one / arkaya)."""
    out = []
    for src_name, (src, body) in SOURCES.items():
        nesne = len([1 for _ in range(4)])  # indeks 0 her zaman var; gerisi denenir
        del nesne
        for do_name, do in (
            ('ayni-sayfa-1', ('PASTE', 1, 1, 0)),
            ('ayni-sayfa-3', ('PASTE', 1, 3, 0)),
            ('one', ('FRONT', 0)),
            ('arkaya', ('BACK', 0)),
        ):
            out.append({'ad': '%s|%s' % (src_name, do_name), 'src': src, 'body': body,
                        'tsrc': [], 'tbody': '', 'shared': [], 'do': do})
        for tgt_name, (tsrc, tbody) in TARGETS.items():
            out.append({'ad': '%s|hedef-%s' % (src_name, tgt_name), 'src': src, 'body': body,
                        'tsrc': tsrc, 'tbody': tbody, 'shared': [],
                        'do': ('PASTE', 0, 1, 0)})
        # ayni nesneyi tasiyan hedef: ad korunmali, kopya cikmamali
        if src:
            out.append({'ad': '%s|paylasilan' % src_name, 'src': src, 'body': body,
                        'tsrc': [], 'tbody': '',
                        'shared': [(kova, ad) for kova, ad, _ in src],
                        'do': ('PASTE', 0, 1, 0)})
    # cok nesneli kopyalar
    for indices in ((0, 1), (1, 2), (0, 1, 2), (2, 0)):
        out.append({'ad': 'cok-nesne|%s' % (indices,), 'src': SOURCES['cok-nesne'][0],
                    'body': SOURCES['cok-nesne'][1], 'tsrc': [], 'tbody': '', 'shared': [],
                    'do': ('PASTE', 0, 1) + indices})
    # ikinci ve ucuncu nesneyi one/arkaya al
    for index in (1, 2):
        for what in ('FRONT', 'BACK'):
            out.append({'ad': 'cok-nesne|%s-%d' % (what, index),
                        'src': SOURCES['cok-nesne'][0], 'body': SOURCES['cok-nesne'][1],
                        'tsrc': [], 'tbody': '', 'shared': [], 'do': (what, index)})
    return out


def case_file(case):
    lines = ['%s %s %s' % (kova, ad, metin.encode('ascii').hex())
             for kova, ad, metin in case['src']]
    lines += ['T%s %s %s' % (kova, ad, metin.encode('ascii').hex())
              for kova, ad, metin in case['tsrc']]
    lines.append('BODY %s' % case['body'].encode('latin-1').hex())
    lines.append('TBODY %s' % case['tbody'].encode('latin-1').hex())
    lines += ['ID %s/%s' % (KATEGORI[kova], ad) for kova, ad in case['shared']]
    islem = case['do']
    if islem[0] in ('FRONT', 'BACK'):
        lines.append('DO %s %d' % (islem[0], islem[1]))
    else:
        lines.append('DO PASTE %s' % ' '.join(str(v) for v in islem[1:]))
    return '\n'.join(lines)


def main():
    vakalar = cases()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_clip'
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
        except Exception:
            # basarisiz islemde yalnizca basarisizlik karsilastirilir
            beklenen[ad] = kismi(case)

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_clips', '--', str(work)],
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


def kismi(case):
    """Islem basarisiz: SNIP satirlari yine de karsilastirilir, sonra ERR."""
    pdf = pikepdf.new()
    sayfa(pdf, case['src'], case['body'])
    ed = PageEditor(pdf, 0)
    out = []
    for i in range(len(ed.objects)):
        try:
            out.append('SNIP %d %s' % (i, snippet(ed, i).hex()))
        except Exception:
            out.append('SNIP %d ERR' % i)
    return out + ['ERR']


if __name__ == '__main__':
    raise SystemExit(main())
