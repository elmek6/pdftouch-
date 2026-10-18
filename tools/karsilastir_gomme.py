"""Dogrulama betigi (B0/2): Python truetype.embed/find_embedded ile Rust tarafindaki
pdftouch-pdf embed/find_embedded ayni mi?

Karsilastirilan iki sey var:

  * **Yazilan sozluk agaci.** Her font bos bir PDF'e gomulur ve ortaya cikan Type0 font
    nesnesi, soyundan gelen CIDFont, font tanimlayicisi, /FontFile2 ve /ToUnicode
    akislariyla birlikte normalize edilmis bir agac olarak basilir. Anahtarlar siralanir,
    akislar **cozulmus** olarak, gercel sayilar ham bit, metinler hex olarak basilir.
  * **Eski gomuyu bulma.** Icinde zaten bir gomu olan dosyalarda find_embedded'in ayni
    cevabi verip vermedigi (bulundu/bulunmadi, hangi /BaseFont, hangi /Length1).

Fontlar Python tarafindaki tests/ttf_util.py ile **kodla** uretilir, vaka PDF'leri de bu
betikte pikepdf ile kurulur; sistemden ya da disaridan hicbir font ve hicbir PDF okunmaz.

Uc sozlesme (karsilastirilamayan, bilincli):
  * /Length, /Filter ve /DecodeParms karsilastirilmaz: Rust font programini kendisi
    sikistiriyor, pikepdf bunu kaydetmeye birakiyor. Onemli olan akisin **baytlari**,
    nasil saklandigi degil.
  * Nesne numaralari karsilastirilmaz (iki yazicinin numaralandirmasi farkli); bulunan
    gomu /BaseFont ve /Length1 ile adlandirilir.
  * Gomulemeyen fontta yalnizca **basarisizlik** karsilastirilir, gerekcesi degil.

Bilinen sapma 1 (DURUM.md'deki 9. sapma): tam sayi olan bir gercel deger Rust tarafinda
tam sayi olarak yazilir — /ItalicAngle 0 ile 0.0. Ayni sayi, PDF'te ikisi de gecerli;
betik bu satirlari ayri sayar.

Bilinen sapma 2 (korunan, DURUM.md'de de yazili): sayfanin /Font kovasinda **dogrudan**
(indirekt olmayan) bir font sozlugu duruyorsa Python onu da tanir ve yeniden kullanir,
Rust atlar ve yeni bir gomu yazar. Rust kaynagi tutamacla veriyor, tutamac da nesne
numarasi; dogrudan bir sozlugun numarasi yoktur. Zarari gomunun bir kez daha yazilmasi.
Vaka derlemine konmadi, Rust tarafinda birim testi var.
"""
import subprocess
import sys
from decimal import Decimal
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))
sys.path.insert(0, str(PY_SRC / 'tests'))

import pikepdf  # noqa: E402

from pdfedit.core.truetype import TrueTypeFont, embed, find_embedded  # noqa: E402
from ttf_util import build_ttf  # noqa: E402

# Rust tarafindaki dump_gomme.rs ile ayni olmali.
MAX_DEPTH = 32
SKIPPED = ('/Length', '/Filter', '/DecodeParms')
MARKER = '/PDFTouchEmbedded'

# docs/DURUM.md'deki 9. sapma: ayni sayinin tam sayi ya da gercel yazilmasi.
def ayni_sayi(e, a):
    tur = {'INT', 'REAL'}
    ep, ap = e.split(' ', 2), a.split(' ', 2)
    if len(ep) != 3 or len(ap) != 3 or ep[0] not in tur or ap[0] not in tur:
        return False
    if ep[1] != ap[1]:
        return False
    def sayi(parca):
        if parca[0] == 'INT':
            return float(parca[2])
        import struct
        return struct.unpack('<d', bytes.fromhex(parca[2])[::-1])[0]
    return sayi(ep) == sayi(ap)


def hx(data):
    return data.hex() if isinstance(data, bytes) else data.encode('utf-8').hex()


def bits(value):
    import struct
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


# ------------------------------------------------------------------ sozluk agaci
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
        for i, item in enumerate(obj):
            _value(item, '%s[%d]' % (path, i), depth + 1, out)
    elif isinstance(obj, pikepdf.Name):
        out.append('NAME %s %s' % (path, hx(str(obj)[1:])))
    elif isinstance(obj, pikepdf.String):
        out.append('STR %s %s' % (path, hx(bytes(obj))))
    elif isinstance(obj, bool):
        out.append('BOOL %s %d' % (path, int(obj)))
    elif isinstance(obj, int):
        out.append('INT %s %d' % (path, obj))
    elif isinstance(obj, (float, Decimal)):
        out.append('REAL %s %s' % (path, bits(obj)))
    elif isinstance(obj, (str, bytes)):
        out.append('STR %s %s' % (path, hx(obj)))
    elif obj is None:
        out.append('NULL %s' % path)
    else:
        out.append('ESYA %s %r' % (path, obj))     # harness hatasi: goster, gizleme


def _entries(obj, path, depth, out):
    for key in sorted(k for k in obj.keys() if k not in SKIPPED):
        _value(obj[key], '%s%s' % (path, key), depth + 1, out)


# ------------------------------------------------------------------ vakalar
def fonts():
    """Her font: ad ve baytlari. Ad '-' icerirse Rust tarafi da ayni adi uretir."""
    return [
        ('duz', build_ttf()),
        ('genis', build_ttf(chars='ABCDE')),           # ayni ps adi, baska uzunluk
        ('tekharf', build_ttf(chars='A')),
        ('turkce', build_ttf(chars='şğıİÖÇ')),
        ('baska', build_ttf(family='Baska', style='Bold')),
        ('agir', build_ttf(family='Kalin', style='Black')),
        ('gomulemez', build_ttf(fs_type=0x0002)),
    ]


def blank():
    pdf = pikepdf.new()
    pdf.add_blank_page(page_size=(200, 100))
    return pdf


def save(pdf):
    import io
    buf = io.BytesIO()
    pdf.save(buf)
    return buf.getvalue()


def _place(pdf, obj, page=0, name='F1'):
    pdf.pages[page].obj.Resources = pikepdf.Dictionary(Font=pikepdf.Dictionary(**{name: obj}))


def _descriptor(obj):
    return obj.DescendantFonts[0].FontDescriptor


def cases(font_bytes):
    """Her vaka: ad ve PDF baytlari. 'duz' fontu gomulu olanlar onun uzerine kurulur."""
    duz = TrueTypeFont(font_bytes['duz'])
    baska = TrueTypeFont(font_bytes['baska'])
    out = []

    pdf = blank()
    out.append(('yok', save(pdf)))                     # hic font yok

    pdf = blank()
    _place(pdf, embed(pdf, duz))
    out.append(('bizim', save(pdf)))

    pdf = blank()
    obj = embed(pdf, duz)
    del _descriptor(obj)[MARKER]
    _place(pdf, obj)
    out.append(('isaretsiz', save(pdf)))

    pdf = blank()
    obj = embed(pdf, duz)
    fd = _descriptor(obj)
    del fd[MARKER]
    fd['/EditPDFEmbedded'] = True                      # eski surumun adi
    _place(pdf, obj)
    out.append(('eski-ad', save(pdf)))

    pdf = blank()
    obj = embed(pdf, duz)
    _descriptor(obj).FontFile2.Length1 = 7
    _place(pdf, obj)
    out.append(('uzunluk', save(pdf)))

    pdf = blank()
    obj = embed(pdf, duz)
    del obj['/DescendantFonts']
    _place(pdf, obj)
    out.append(('soysuz', save(pdf)))

    pdf = blank()
    obj = embed(pdf, duz)
    obj.Subtype = pikepdf.Name.Type1                   # Type0 degil
    _place(pdf, obj)
    out.append(('type1', save(pdf)))

    pdf = blank()
    _place(pdf, embed(pdf, baska))
    out.append(('baska-font', save(pdf)))

    pdf = blank()
    one, other = embed(pdf, baska), embed(pdf, duz)
    pdf.pages[0].obj.Resources = pikepdf.Dictionary(
        Font=pikepdf.Dictionary(F1=one, F2=other))
    out.append(('iki-font', save(pdf)))

    pdf = blank()                                      # yalnizca ikinci sayfada
    pdf.add_blank_page(page_size=(200, 100))
    _place(pdf, embed(pdf, duz), page=1)
    out.append(('ikinci-sayfa', save(pdf)))

    pdf = blank()                                      # /Pages dugumunden miras
    pdf.add_blank_page(page_size=(200, 100))
    obj = embed(pdf, duz)
    pdf.Root.Pages.Resources = pikepdf.Dictionary(Font=pikepdf.Dictionary(F1=obj))
    out.append(('miras', save(pdf)))
    return out


# ------------------------------------------------------------------ dokumcu
def dump_python(work, font_names, case_names):
    out = []
    for ad in font_names:
        out.append('FONT %s' % ad)
        try:
            font = TrueTypeFont((work / ('font-%s.ttf' % ad)).read_bytes())
        except Exception:
            out.append('LOAD ERR')
            continue
        pdf = pikepdf.open(work / 'blank.pdf')
        try:
            obj = embed(pdf, font)
        except Exception:
            out.append('EMBED ERR')
            continue
        out += tree(obj)
    for vaka in case_names:
        for ad in font_names:
            basla = 'FIND %s %s ' % (vaka, ad)
            try:
                font = TrueTypeFont((work / ('font-%s.ttf' % ad)).read_bytes())
            except Exception:
                out.append(basla + 'LOAD ERR')
                continue
            if not font.embeddable:            # Rust tarafi da sayilari hesaplayamaz
                out.append(basla + 'EMBED ERR')
                continue
            pdf = pikepdf.open(pikepdf.io.BytesIO(data) if hasattr(pikepdf, 'io') else None) \
                if False else pikepdf.open(work / ('case-%s.pdf' % vaka))
            found = find_embedded(pdf, font)
            if found is None:
                out.append(basla + 'no')
            else:
                out.append(basla + 'yes %s %d' % (hx(str(found.BaseFont)[1:]), len(font.program())))
    return out


def main():
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_gomme'
    work.mkdir(parents=True, exist_ok=True)
    for old in list(work.glob('*.ttf')) + list(work.glob('*.pdf')):
        old.unlink()

    (work / 'blank.pdf').write_bytes(save(blank()))
    font_bytes = dict(fonts())
    for ad, data in font_bytes.items():
        (work / ('font-%s.ttf' % ad)).write_bytes(data)
    vakalar = cases(font_bytes)
    for ad, data in vakalar:
        (work / ('case-%s.pdf' % ad)).write_bytes(data)

    # Rust tarafi dosya adina gore siraliyor; Python da ayni sirayi kullanmali
    font_names = sorted(font_bytes)
    case_names = sorted(ad for ad, _ in vakalar)

    try:
        beklenen = dump_python(work, font_names, case_names)
    except Exception as exc:                   # harness hatasi: goster, gizleme
        print('HARNESS %s: %s' % (type(exc).__name__, exc))
        return 1

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-pdf',
         '--example', 'dump_gomme', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-4000:])
        return 1
    alinan = run.stdout.decode('utf-8').replace(chr(13), '').strip(chr(10)).split(chr(10))

    bilinen, gercek = [], []
    for i in range(max(len(beklenen), len(alinan))):
        e = beklenen[i] if i < len(beklenen) else '<yok>'
        a = alinan[i] if i < len(alinan) else '<yok>'
        if e == a:
            continue
        (bilinen if ayni_sayi(e, a) else gercek).append((i, e, a))

    print('%d font, %d vaka, %d satir karsilastirildi'
          % (len(font_names), len(case_names), max(len(beklenen), len(alinan))))
    print('bilinen sapma (docs/DURUM.md): %d satir' % len(bilinen))
    for i, e, a in bilinen[:3]:
        print('  python: %s | rust: %s' % (e[:120], a[:120]))
    if not gercek:
        print('GERCEK FARK YOK')
        return 0
    print('GERCEK FARK: %d satir' % len(gercek))
    for i, e, a in gercek[:12]:
        print('--- %d. satir' % (i + 1))
        print('  python: %s' % e[:300])
        print('  rust  : %s' % a[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
