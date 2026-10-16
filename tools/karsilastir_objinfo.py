"""Dogrulama betigi (A4/2): Python objinfo.py ile Rust objinfo.rs ayni mi?

Her vaka bir sayfa kaynagi (/XObject ve /ExtGState sozlukleri) + bir icerik akisi.
Iki taraf ayni ikiliyi okur; her gorunur nesne icin goruntu bilgisi (piksel, renk
uzayi, bit, sikistirma, maske), taban boyutu ve opaklik satir satir karsilastirilir.
Float'lar ham bit, metinler UTF-8'in hex'i olarak basilir: karsilastirma tam, ve hicbir
belge icerigi okunabilir degil (7. degismez). Kaynaklar sentetiktir, disaridan dosya
okunmaz.

Derlemde bilerek olmayan iki sey var; ikisi de Python'u cokertir, yani yalnizca bozuk
bir dosyada gorulebilir ve "ayni sonuc" diye karsilastirilamaz (bkz. docs/DURUM.md):
  * sayi olmayan /Width, /Height, /BitsPerComponent  -> Python int() ile TypeError atar
  * sayi olmayan /ca, /CA                            -> Python float() ile TypeError atar
Rust ikisini de bir goruntulecinin yaptigi gibi atlar (0 / onceki deger).
"""
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.interpreter import Interpreter  # noqa: E402
from pdfedit.core.lexer import tokenize  # noqa: E402
from pdfedit.core.objinfo import base_size, image_info, opacity  # noqa: E402


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def hx(text):
    return text.encode('utf-8').hex()


def dump_python(case):
    """Vakanin Python tarafindaki ciktisi; Rust tarafi ayni satirlari basmali."""
    def sozluk(entries):
        d = pikepdf.Dictionary()
        for key, text in entries.items():
            d[key] = pikepdf.Object.parse(text.encode('ascii'))
        return d

    res = pikepdf.Dictionary()
    res['/XObject'] = sozluk(case['xobj'])
    res['/ExtGState'] = sozluk(case['egs'])
    body = bytes.fromhex(case['body'])
    try:
        instructions = tokenize(body)
    except Exception:
        return ['ERROR']
    objects = Interpreter(body, instructions, res, {}).run()

    out = []
    for o in objects:
        info = image_info(res, o)
        img = '-' if info is None else '%d %d %s %d %s %d' % (
            info.width, info.height, hx(info.colorspace), info.bpc, hx(info.filter),
            int(info.mask))
        size = base_size(res, o)
        base = '-' if size is None else '%s %s' % (bits(size[0]), bits(size[1]))
        fill, stroke = opacity(res, o)
        out.append('OBJ %d %s | IMG %s | BASE %s | OPAC %s %s' % (
            o.index, o.kind.name, img, base, bits(fill), bits(stroke)))
    return out


# ---------------------------------------------------------------- kaynaklar
# Her vakada ayni sayfa kaynagi kullanilir; icerik akisi hangisini cizdigini secer.
XOBJECTS = {
    # goruntuler
    '/Im0': '<< /Subtype /Image /Width 640 /Height 480 /ColorSpace /DeviceRGB'
            ' /BitsPerComponent 8 /Filter /DCTDecode >>',
    '/ImGray': '<< /Subtype /Image /Width 2 /Height 3 /ColorSpace /DeviceGray'
               ' /BitsPerComponent 1 /Filter /FlateDecode >>',
    '/ImMask': '<< /Subtype /Image /Width 8 /Height 8 /ImageMask true >>',
    '/ImMaskBpc': '<< /Subtype /Image /Width 8 /Height 8 /ImageMask true'
                  ' /BitsPerComponent 8 /ColorSpace /DeviceGray >>',
    '/ImMaskFalse': '<< /Subtype /Image /Width 1 /Height 1 /ImageMask false >>',
    '/ImBos': '<< /Subtype /Image >>',
    '/ImDizi': '<< /Subtype /Image /Width 4 /Height 4 /ColorSpace [/Indexed /DeviceRGB 255 <00>]'
               ' /BitsPerComponent 8 /Filter [/ASCII85Decode /FlateDecode] >>',
    '/ImIcc': '<< /Subtype /Image /Width 4 /Height 4 /ColorSpace [/ICCBased 5] >>',
    '/ImBosDizi': '<< /Subtype /Image /Width 4 /Height 4 /ColorSpace [] /Filter [] >>',
    '/ImOndalik': '<< /Subtype /Image /Width 6.9 /Height -6.9 /BitsPerComponent 2.5 >>',
    '/ImSayiCs': '<< /Subtype /Image /Width 4 /Height 4 /ColorSpace 7 /Filter 9 >>',
    '/ImKisaltma': '<< /Subtype /Image /Width 4 /Height 4 /ColorSpace /G /Filter /CCF >>',
    # XObject sozlugunde kisa anahtar: goruntu degil, cunku kisaltma yalnizca satir ici
    '/ImKisaAnahtar': '<< /Subtype /Image /W 4 /H 4 /CS /RGB >>',
    # formlar
    '/Fx': '<< /Subtype /Form /BBox [0 0 200 100] >>',
    '/FxTers': '<< /Subtype /Form /BBox [200 100 0 0] >>',
    '/FxOndalik': '<< /Subtype /Form /BBox [10.5 -4 20.25 4] >>',
    '/FxDuz': '<< /Subtype /Form /BBox [0 0 200 0] >>',
    '/FxSifir': '<< /Subtype /Form /BBox [5 5 5 5] >>',
    '/FxKisa': '<< /Subtype /Form /BBox [0 0 200] >>',
    '/FxUzun': '<< /Subtype /Form /BBox [0 0 200 100 7] >>',
    '/FxBBoxYok': '<< /Subtype /Form >>',
    '/FxBBoxSayi': '<< /Subtype /Form /BBox 7 >>',
    '/FxBBoxAd': '<< /Subtype /Form /BBox [0 0 /X 10] >>',
    # alt turu olmayan: form sayilir
    '/Belirsiz': '<< /Width 10 /Height 10 >>',
}

EXT_GSTATES = {
    '/GS0': '<< /Type /ExtGState /ca 0.4 >>',
    '/GS1': '<< /Type /ExtGState /ca 0.25 /CA 0.5 >>',
    '/GS2': '<< /Type /ExtGState /CA 0.75 >>',
    '/GSTam': '<< /Type /ExtGState /ca 1 /CA 1 >>',
    '/GSSifir': '<< /Type /ExtGState /ca 0 /CA 0 >>',
    '/GSTamsayi': '<< /Type /ExtGState /ca 1 /CA 0 >>',
    '/GSBos': '<< /Type /ExtGState >>',
    '/GSBaska': '<< /Type /ExtGState /BM /Multiply /LW 3 >>',
}

# ---------------------------------------------------------------- vakalar
# Her vaka bir "onek" (grafik durumu) + bir "cizim" (nesneyi ciziyor). Ikisinin
# capraz carpimi alinir, cunku opaklik cizilen nesnenin turunden bagimsiz olmali.
PREFIXES = [
    '',
    '/GS0 gs ',
    '/GS1 gs ',
    '/GS2 gs ',
    '/GSTam gs ',
    '/GSSifir gs ',
    '/GSTamsayi gs ',
    '/GSBos gs ',
    '/GSBaska gs ',
    '/GSYok gs ',
    '/GS1 gs /GS0 gs ',
    '/GS0 gs /GS2 gs ',
    'gs ',
    '5 gs ',
    '(x) gs ',
    'q /GS1 gs Q ',
    '/GS0 gs q /GS1 gs Q ',
]

DRAWINGS = [
    # her XObject tek tek
    *['/%s Do' % name[1:] for name in XOBJECTS],
    '/Yok Do',
    # satir ici goruntuler: kisa anahtarlar, uzun anahtarlar, karisik
    'BI /W 4 /H 2 /CS /RGB /BPC 8 /F /AHx ID 0000 EI',
    'BI /Width 4 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 ID 00 EI',
    'BI /W 4 /Width 9 /H 2 /Height 9 ID 00 EI',
    'BI /Width 9 /Height 9 /ColorSpace /CMYK ID 00 EI',
    'BI ID  EI',
    'BI /IM true ID 00 EI',
    'BI /IM true /BPC 8 /CS /G ID 00 EI',
    'BI /IM false ID 00 EI',
    'BI /ImageMask true /Filter /AHx ID 00 EI',
    'BI /CS [/I /RGB 3 <00>] /F [/AHx /Fl] ID 00 EI',
    'BI /CS [] /F [] ID 00 EI',
    'BI /CS [[/RGB] /I] ID 00 EI',
    'BI /W 6.9 /H -6.9 /BPC 2.5 ID 00 EI',
    'BI /CS 7 /F 9 ID 00 EI',
    'BI /F /LZW ID 00 EI',
    'BI /F /RL ID 00 EI',
    'BI /F /DCT ID 00 EI',
    'BI /F /CCF /CS /CMYK ID 00 EI',
    'BI /CS /Bilinmeyen /F /Bilinmeyen ID 00 EI',
    # goruntu olmayan nesneler
    '0 0 10 10 re f',
    '10 10 m 20 20 l S',
    '0 0 10 10 re W n 0 0 5 5 re f',
    'BT /F1 12 Tf (A) Tj ET',
    'BT /F1 12 Tf (A) Tj (B) Tj ET',
    '/Sh0 sh',
]

# Capraz carpima girmeyen, elle yazilmis vakalar.
HAND = [
    '',
    'q Q',
    '/Im0 Do /Fx Do 0 0 10 10 re f BI /W 1 /H 1 ID 00 EI',
    'q 100 0 0 50 0 0 cm /GS0 gs /Im0 Do Q q /GS1 gs /FxOndalik Do Q',
    '/GS0 gs 0 0 1 1 re f Q 0 0 1 1 re f',
    'q /GS0 gs 0 0 1 1 re f Q 0 0 1 1 re f',
    '/GS1 gs BT /F1 12 Tf (A) Tj /GS0 gs (B) Tj ET',
    'BT /F1 12 Tf (A',
]

BODIES = [onek + cizim for onek in PREFIXES for cizim in DRAWINGS] + HAND

def cases():
    """Her vaka ayni kaynaklari ve bir icerik akisini tasir."""
    return [{'ad': body.decode('ascii') if isinstance(body, bytes) else body,
             'xobj': XOBJECTS, 'egs': EXT_GSTATES,
             'body': body.encode('latin-1').hex()}
            for body in BODIES]


def main():
    vakalar = cases()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_objinfo'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.txt'):
        old.unlink()

    for i, case in enumerate(vakalar):
        lines = ['XOBJ %s %s' % (k[1:], v.encode('ascii').hex())
                 for k, v in case['xobj'].items()]
        lines += ['EGS %s %s' % (k[1:], v.encode('ascii').hex())
                  for k, v in case['egs'].items()]
        lines.append('BODY %s' % case['body'])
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
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_objinfo', '--', str(work)],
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
        print('--- %s (%s)' % (dosya, sahip[dosya]['ad'][:60]))
        print('  python: %s' % exp_line[:300])
        print('  rust  : %s' % act_line[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
