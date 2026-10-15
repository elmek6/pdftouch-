"""Dogrulama betigi (A4/1): Python FontInfo ile Rust FontInfo ayni fontu mu kuruyor?

Her vaka bir font sozlugu (PDF sozdizimi), istege bagli bir alt font sozlugu ve istege
bagli bir /ToUnicode CMap. Iki taraf ayni ucluyu okur; genislikler, kod->karakter
tablolari, yazilabilir karakterler ve decode/encode sonuclari satir satir karsilastirilir.
Float'lar ham bit, metinler UTF-8'in hex'i olarak basilir: karsilastirma tam, ve hicbir
belge icerigi okunabilir degil (7. degismez). Fontlar sentetiktir, disaridan font
okunmaz.

Python tarafinda 0..2^32-1 disindaki kodlar basilmaz: bu kodlar hicbir gosterme
isleminden gelemez (Rust tarafi onlari hic saklamiyor, bkz. fonts.rs `put_width`).
"""
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.fonts import FontInfo, MissingGlyphs  # noqa: E402

# docs/DURUM.md'deki bilincli sapmalar; bu vakalardaki farklar ayri sayilir.
BILINEN_SAPMALAR = {
    'kod-32-bitten-genis',   # 32 bitten genis karakter kodu: Python saklar, Rust hata verir
}

# Rust tarafindaki dump_fonts.rs ile ayni listeler olmali.
DECODE = ['', '41', '414220', '0041', '80819fa0ff', '00030004', '000300', 'fffe', '202122']
ENCODE = ['', 'A', 'AB', '\u015e', 'AB\u00c7', '\u20ac', 'fi', '\U0001f600', '\u00ff', ' ']

KOD_SINIRI = 1 << 32


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def hx(data):
    return data.hex() if isinstance(data, bytes) else data.encode('utf-8').hex()


def harita(sozluk, bicim):
    return ','.join('%d:%s' % (k, bicim(v))
                    for k, v in sorted(sozluk.items()) if 0 <= k < KOD_SINIRI)


def dump_python(case):
    """Vakanin Python tarafindaki ciktisi; Rust tarafi ayni satirlari basmali."""
    pdf = pikepdf.new()
    font = pdf.make_indirect(pikepdf.Object.parse(bytes.fromhex(case['font'])))
    if case.get('desc') is not None:
        font['/DescendantFonts'] = pikepdf.Array(
            [pikepdf.Object.parse(bytes.fromhex(case['desc']))])
    if case.get('cmap') is not None:
        font['/ToUnicode'] = pdf.make_stream(bytes.fromhex(case['cmap']))

    try:
        fi = FontInfo('F1', font)
    except Exception:          # load_fonts da boyle yakalar: font yuklenemedi
        return ['LOAD ERR']

    label = '%s (%s%s)' % (fi.base_font, 'embedded' if fi.embedded else 'not embedded',
                           ', subset' if fi.subset else '')
    out = [
        'LOAD %s %d %d %d %d %d %d %d %s' % (
            hx(fi.base_font), fi.is_type0, fi.vertical, fi.embedded, fi.subset,
            fi.cmap_supported, fi.has_widths, fi.code_bytes, bits(fi.default_width)),
        'WIDTHS %s' % harita(fi.widths, bits),
        'TOUNI %s' % harita(fi.to_unicode, hx),
        'SIMPLE %s' % harita(fi.simple_map, hx),
        'AVAIL %s' % hx(fi.available_chars()),
        'LABEL %s' % hx(label),
    ]
    for probe in DECODE:
        out.append('DEC %s %s' % (probe, hx(fi.decode(bytes.fromhex(probe)))))
    for text in ENCODE:
        try:
            out.append('ENC %s OK %s' % (hx(text), fi.encode(text).hex()))
        except MissingGlyphs as exc:
            out.append('ENC %s ERR %s' % (hx(text), hx(exc.chars)))
        except Exception as exc:   # beklenmeyen: gizleme, farka donussun
            out.append('ENC %s EXC %s' % (hx(text), type(exc).__name__))
    return out


# ------------------------------------------------------------------ vakalar
# Basit (tek baytli) font sozlukleri.
SIMPLE_FONTS = {
    'bos': '<< >>',
    'standart14': '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    'winansi': ('<< /Type /Font /Subtype /TrueType /BaseFont /Arial'
                ' /Encoding /WinAnsiEncoding /FirstChar 32 /Widths'
                ' [278 0 355 556 556 889 667 191 333 333 389 584 278 333 278 278] >>'),
    'macroman': ('<< /Subtype /TrueType /BaseFont /Times /Encoding /MacRomanEncoding'
                 ' /FirstChar 65 /Widths [667 667 722] >>'),
    'standardenc': '<< /Subtype /Type1 /BaseFont /Symbol /Encoding /StandardEncoding >>',
    'bilinmeyenenc': '<< /Subtype /Type1 /BaseFont /Expert /Encoding /MacExpertEncoding >>',
    'encsozluk-bos': '<< /Subtype /TrueType /BaseFont /Arial /Encoding << /Type /Encoding >> >>',
    'encsozluk-mac': ('<< /Subtype /TrueType /BaseFont /Arial'
                      ' /Encoding << /BaseEncoding /MacRomanEncoding >> >>'),
    'encsozluk-sayibase': ('<< /Subtype /TrueType /BaseFont /Arial'
                           ' /Encoding << /BaseEncoding 3 >> >>'),
    'differences': ('<< /Subtype /TrueType /BaseFont /Arial /Encoding'
                    ' << /BaseEncoding /WinAnsiEncoding'
                    ' /Differences [65 /Scedilla /gbreve 200 /Idotaccent /Alpha] >> >>'),
    'differences-bilinmeyen': ('<< /Subtype /TrueType /BaseFont /Arial /Encoding'
                               ' << /Differences [32 /Alpha /Beta /A] >> >>'),
    'differences-ondalik': ('<< /Subtype /TrueType /BaseFont /Arial /Encoding'
                            ' << /Differences [65.9 /B /C] >> >>'),
    'differences-negatif': ('<< /Subtype /TrueType /BaseFont /Arial /FirstChar 65'
                            ' /Widths [500 500] /Encoding'
                            ' << /Differences [-3 /A /B 65 /space] >> >>'),
    'differences-buyukkod': ('<< /Subtype /TrueType /BaseFont /Arial /FirstChar 65'
                             ' /Widths [500] /Encoding'
                             ' << /Differences [70000 /A] >> >>'),
    'sifirgenislik': ('<< /Subtype /TrueType /BaseFont /Arial /Encoding /WinAnsiEncoding'
                      ' /FirstChar 32 /Widths [278 0 0 556] >>'),
    'ondalikgenislik': ('<< /Subtype /TrueType /BaseFont /Arial /FirstChar 65'
                        ' /Widths [666.5 -3.25 0.0] >>'),
    'eksikgenislik': ('<< /Subtype /TrueType /BaseFont /Arial /FirstChar 65 /Widths [500]'
                      ' /FontDescriptor << /MissingWidth 777 >> >>'),
    'negatifilkkod': ('<< /Subtype /TrueType /BaseFont /Arial /FirstChar -2'
                      ' /Widths [500 501 502 503] >>'),
    'bosgenislikdizisi': '<< /Subtype /TrueType /BaseFont /Arial /Widths [] >>',
    'gomulu1': '<< /Subtype /Type1 /BaseFont /Arial /FontDescriptor << /FontFile 1 >> >>',
    'gomulu2': ('<< /Subtype /TrueType /BaseFont /ABCDEF+Arial /FirstChar 65 /Widths [500]'
                ' /FontDescriptor << /FontFile2 1 /MissingWidth 10 >> >>'),
    'gomulu3': '<< /Subtype /Type1 /BaseFont /Arial /FontDescriptor << /FontFile3 1 >> >>',
    'tanimlayici-bos': '<< /Subtype /Type1 /BaseFont /Arial /FontDescriptor << >> >>',
    'onek-5harf': '<< /Subtype /Type1 /BaseFont /ABCDE+Arial >>',
    'onek-kucuk': '<< /Subtype /Type1 /BaseFont /abcdef+Arial >>',
    'onek-7harf': '<< /Subtype /Type1 /BaseFont /ABCDEFG+Arial >>',
    'onek-arti': '<< /Subtype /Type1 /BaseFont /ABCDEF+ >>',
    'adsiz': '<< /Subtype /Type1 /FirstChar 65 /Widths [500] >>',
    'yatay-ad': '<< /Subtype /Type1 /BaseFont /Arial /Encoding /Identity-H >>',
}

# Type0 fontlar: (font sozlugu, alt font sozlugu)
COMPOSITE_FONTS = {
    'type0-kimlikh': ('<< /Subtype /Type0 /BaseFont /ABCDEF+Arial /Encoding /Identity-H >>',
                      '<< /DW 1000 /W [3 [500 600] 10 12 700] >>'),
    'type0-kimlikv': ('<< /Subtype /Type0 /BaseFont /Gothic /Encoding /Identity-V >>',
                      '<< /DW 1000 /W [1 [250]] >>'),
    'type0-baskacmap': ('<< /Subtype /Type0 /BaseFont /Gothic /Encoding /UniJIS-UCS2-H >>',
                        '<< /W [1 [250]] >>'),
    'type0-dwyok': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                    '<< /W [5 7 300] >>'),
    'type0-wyok': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                   '<< /DW 250 >>'),
    'type0-bosw': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                   '<< /W [] >>'),
    'type0-ondalik': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                      '<< /DW 1000.5 /W [3 [500.25 -600] 20 20 0] >>'),
    'type0-tersaralik': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                         '<< /W [10 5 300] >>'),
    'type0-negatifaralik': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                            '<< /W [-2 2 300] >>'),
    'type0-karisik': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                      '<< /W [1 [100 200] 5 6 300 9 [400]] >>'),
    'type0-gomulu': ('<< /Subtype /Type0 /BaseFont /ABCDEF+Arial /Encoding /Identity-H >>',
                     '<< /FontDescriptor << /FontFile2 1 >> /W [3 [500]] >>'),
    'type0-encyok': ('<< /Subtype /Type0 /BaseFont /Arial >>', '<< /DW 1000 >>'),
    'type0-encsozluk': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding << /Type /Encoding'
                        ' /Differences [65 /A] >> >>', '<< /DW 1000 >>'),
    # yuklenemeyenler
    'type0-altfontyok': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>', None),
    'type0-wkesik1': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                      '<< /W [3] >>'),
    'type0-wkesik2': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                      '<< /W [3 10] >>'),
    'type0-wsayideil': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                        '<< /W [/A [500]] >>'),
    'type0-wdizideil': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                        '<< /W /Hepsi >>'),
    'type0-dwsayideil': ('<< /Subtype /Type0 /BaseFont /Arial /Encoding /Identity-H >>',
                         '<< /DW /Genis >>'),
}

# Yuklenemeyen basit fontlar.
BROKEN_SIMPLE = {
    'genislikdizideil': '<< /Subtype /Type1 /BaseFont /Arial /Widths /Hepsi >>',
    'genisliksayideil': '<< /Subtype /Type1 /BaseFont /Arial /Widths [(x)] >>',
    'ilkkodsayideil': '<< /Subtype /Type1 /BaseFont /Arial /FirstChar /A /Widths [500] >>',
    'eksikgenissayideil': ('<< /Subtype /Type1 /BaseFont /Arial /Widths [500]'
                           ' /FontDescriptor << /MissingWidth /Genis >> >>'),
    'differences-dizideil': ('<< /Subtype /Type1 /BaseFont /Arial'
                             ' /Encoding << /Differences /A >> >>'),
    'differences-sayideil': ('<< /Subtype /Type1 /BaseFont /Arial'
                             ' /Encoding << /Differences [(A) /B] >> >>'),
}

CMAP_BASI = ('/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n'
             '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n'
             '/CMapName /Adobe-Identity-UCS def /CMapType 2 def\n'
             '1 begincodespacerange <0000> <ffff> endcodespacerange\n')
CMAP_SONU = '\nendcmap CMapName currentdict /CMap defineresource pop end end'

# /ToUnicode CMap govdeleri; None = ToUnicode yok.
CMAPS = {
    'yok': None,
    'bfchar': '2 beginbfchar <0003> <0041> <0004> <0042> endbfchar',
    'bfchar-tekbayt': '3 beginbfchar <41> <0042> <42> <0043> <20> <0020> endbfchar',
    'bfchar-ligatur': '1 beginbfchar <0003> <00660069> endbfchar',
    'bfchar-bos': '2 beginbfchar <0003> <> <0004> <0041> endbfchar',
    'bfchar-vekil': '2 beginbfchar <0003> <d83dde00> <0004> <d800> endbfchar',
    'bfchar-uzunkod': '1 beginbfchar <00000003> <0041> endbfchar',
    'bfchar-satirsonu': '1 beginbfchar\n<0003>\n<0041>\nendbfchar',
    'bfchar-copluk': ('2 beginbfchar <0003> <0041> /Ad 12 (metin) [ ] <0003'
                      ' <0004> <0042> endbfchar'),
    'bfchar-sayilmayan': '99 beginbfchar <0003> <0041> endbfchar',
    'bfchar-bitmemis': '1 beginbfchar <0003> <0041>',
    'bfchar-ikiblok': ('1 beginbfchar <0003> <0041> endbfchar'
                       ' 1 beginbfchar <0004> <0042> endbfchar'),
    'bfrange': '1 beginbfrange <0003> <0006> <0041> endbfrange',
    'bfrange-tasma': '1 beginbfrange <0000> <0100> <00ff> endbfrange',
    'bfrange-dizi': '1 beginbfrange <0003> <0005> [<0041> <> <00660069>] endbfrange',
    'bfrange-uzundizi': '1 beginbfrange <0003> <0003> [<0041> <0042> <0043>] endbfrange',
    'bfrange-ters': '1 beginbfrange <0006> <0003> <0041> endbfrange',
    'bfrange-bosbase-ters': '1 beginbfrange <0006> <0003> <> endbfrange',
    'bfrange-tekbayt': '1 beginbfrange <41> <43> <0041> endbfrange',
    'ikisi-birlikte': ('1 beginbfchar <0003> <0041> endbfchar'
                       ' 1 beginbfrange <0003> <0004> <0058> endbfrange'),
    'bos-cmap': 'begincmap endcmap',
    'blok-yok': '/Nothing here def',
    # yuklenemeyenler
    'tekhane': '1 beginbfchar <0003> <041> endbfchar',
    'tekhane-aralik': '1 beginbfrange <0003> <0004> <041> endbfrange',
    'bosbase': '1 beginbfrange <0003> <0004> <> endbfrange',
    # bilinen sapma
    'kod-32-bitten-genis': '1 beginbfchar <1000000000> <0041> endbfchar',
}


def cases():
    """Her vaka: ad + font/desc/cmap hex'leri. Fontlar x CMap'ler capraz carpimi."""
    out = []
    for font_name, font_text in list(SIMPLE_FONTS.items()) + list(BROKEN_SIMPLE.items()):
        for cmap_name, body in CMAPS.items():
            out.append({
                'ad': '%s|%s' % (font_name, cmap_name),
                'sapma': cmap_name,
                'font': font_text.encode('ascii').hex(),
                'cmap': None if body is None else (CMAP_BASI + body + CMAP_SONU)
                .encode('ascii').hex(),
            })
    for font_name, (font_text, desc_text) in COMPOSITE_FONTS.items():
        for cmap_name, body in CMAPS.items():
            out.append({
                'ad': '%s|%s' % (font_name, cmap_name),
                'sapma': cmap_name,
                'font': font_text.encode('ascii').hex(),
                'desc': None if desc_text is None else desc_text.encode('ascii').hex(),
                'cmap': None if body is None else (CMAP_BASI + body + CMAP_SONU)
                .encode('ascii').hex(),
            })
    return out


def main():
    vakalar = cases()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_font'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.txt'):
        old.unlink()

    for i, case in enumerate(vakalar):
        lines = ['FONT %s' % case['font']]
        if case.get('desc') is not None:
            lines.append('DESC %s' % case['desc'])
        if case.get('cmap') is not None:
            lines.append('CMAP %s' % case['cmap'])
        (work / ('%05d.txt' % i)).write_text('\n'.join(lines), encoding='ascii')

    beklenen, sahip = {}, {}
    for i, case in enumerate(vakalar):
        ad = '%05d.txt' % i
        sahip[ad] = case
        try:
            beklenen[ad] = dump_python(case)
        except Exception as exc:            # harness hatasi: goster, gizleme
            beklenen[ad] = ['HARNESS %s: %s' % (type(exc).__name__, exc)]

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_fonts', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-4000:])
        return 1

    # Vaka bloklari hizali karsilastirilir: bir vakanin satir sayisi degisse bile
    # digerleri kaymaz (bilinen sapmada Rust tek satir basiyor).
    alinan, dosya = {}, None
    out = run.stdout.decode('utf-8').replace(chr(13), '').strip(chr(10))
    for line in out.split(chr(10)):
        if line.startswith('# '):
            dosya = line[2:]
            alinan[dosya] = []
        elif dosya is not None:
            alinan[dosya].append(line)

    satir, farklar, sapmalar = 0, [], []
    for ad, exp in sorted(beklenen.items()):
        act = alinan.get(ad, ['<vaka yok>'])
        satir += max(len(exp), len(act))
        hedef = sapmalar if sahip[ad].get('sapma') in BILINEN_SAPMALAR else farklar
        for i in range(max(len(exp), len(act))):
            e = exp[i] if i < len(exp) else '<yok>'
            a = act[i] if i < len(act) else '<yok>'
            if e != a:
                hedef.append((ad, e, a))

    print('%d vaka, %d satir karsilastirildi' % (len(vakalar), satir))
    if sapmalar:
        print('bilinen sapma (docs/DURUM.md): %d satir, %d vaka'
              % (len(sapmalar), len({s[0] for s in sapmalar})))
    if not farklar:
        print('GERCEK FARK YOK' if sapmalar else 'FARK YOK')
        return 0
    print('FARK: %d satir, %d vaka' % (len(farklar), len({d[0] for d in farklar})))
    for dosya, exp_line, act_line in farklar[:12]:
        print('--- %s (%s)' % (dosya, sahip[dosya]['ad']))
        print('  python: %s' % exp_line[:300])
        print('  rust  : %s' % act_line[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
