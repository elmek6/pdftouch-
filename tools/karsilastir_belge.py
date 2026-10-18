"""Dogrulama betigi (B0/3): Python ui/document.py'nin belge katmani ile Rust tarafindaki
pdftouch-doc ayni mi?

Her vaka bir PDF dosyasi ile bir islem listesidir (`NNNNN.pdf` + `NNNNN.txt`). Iki taraf
ayni dosyayi ayni islem listesiyle isler ve her islemden sonra belgenin butun durumunu
basar: sayfa sayisi, her sayfanin icerik akisi (hex), kendi sayfa kutulari, /Rotate,
sayfa surumu, belge bilgisi alanlari, kirlilik, surum, epoch ve geri al/ileri al
durumu. Vaka dosyalari bu betikte pikepdf ile kodla uretilir; disaridan hicbir PDF
okunmaz.

Karsilastirilan islemler: sayfa duzenleme (EDIT), geri al/ileri al, bos sayfa ekleme,
silme, cogaltma, tasima, dondurme, sayfa kurulumu (capa ve sigdirma), sayfa duzeni,
belge bilgisi.

Bilinen sapma: birbirinin bayt birebir kopyasi olan iki sayfanin yerini degistirmek
Python'da bir geri alma adimi kaydetmez, Rust'ta kaydeder (asagidaki BILINEN kumesi,
DURUM.md'deki 12. sapma).

Dort sozlesme (karsilastirilamayan, bilincli):
  * **PDFium yok.** Render, nesne sinirlari ve kaplamalar B0/4 isi; Python tarafinda
    Document bunlari kurar (zararsiz), karsilastirmaya girmez.
  * Basarisiz islemde yalnizca **basarisizlik** karsilastirilir, gerekcesi degil.
  * Nesne numaralari ve dosya baytlari karsilastirilmaz (pikepdf ile lopdf'in yazici
    kararlari farkli, DURUM.md'deki 8. sapma); icerik akislari **bayt birebir**
    karsilastirilir.
  * Sayfa kutulari dort ondalige yuvarlanmis olarak basilir (Python da yazarken
    yuvarliyor, Rust'ta lopdf gercel sayiyi f32 tutuyor — 9. sapma).
"""
import io
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.ui.document import Anchor, Document, InfoField  # noqa: E402

# docs/DURUM.md'deki 12. sapma: "hicbir sey degismedi" sinavi iki tarafta da kaydedilen
# dosya baytlarinin karsilastirilmasidir, ama yazicilar farkli. qpdf nesneleri sayfa
# sirasina gore yeniden numaralandirdigi icin birbirinin tam kopyasi olan iki sayfanin
# yerini degistirmek Python'da ayni baytlari uretir (adim kaydedilmez), lopdf'te
# uretmez (adim kaydedilir). Yalnizca birbirinin bayt birebir kopyasi olan sayfalarda
# gorulur; kuralin kendisi iki tarafta ayni.
BILINEN = {'ayni-sayfa-tasima'}

ALANLAR = [InfoField.TITLE, InfoField.AUTHOR, InfoField.SUBJECT,
           InfoField.KEYWORDS, InfoField.PRODUCER, InfoField.CREATOR]
CAPALAR = {'topleft': Anchor.TOP_LEFT, 'center': Anchor.CENTER, 'bottomleft': Anchor.BOTTOM_LEFT}


def hx(data):
    return data.hex() if isinstance(data, bytes) else data.encode('utf-8').hex()


def cizim(n):
    return '0 0 1 RG %d %d m %d %d l S' % (n, n, n + 10, n + 10)


# ------------------------------------------------------------------ vaka dosyalari
def belge(sayfa_sayisi, miras=False, kutu=(0, 0, 200, 100)):
    """Sayfa basina bir cizgi cizen bir PDF; miras=True ise kutular /Pages dugumunde."""
    pdf = pikepdf.new()
    for i in range(sayfa_sayisi):
        d = pikepdf.Dictionary(Type=pikepdf.Name.Page,
                               Contents=pdf.make_stream(cizim(i * 100).encode('ascii')))
        if not miras:
            d.MediaBox = pikepdf.Array([float(v) for v in kutu])
            d.Resources = pikepdf.Dictionary()
        pdf.pages.append(pikepdf.Page(d))
    if miras:
        pdf.Root.Pages.MediaBox = pikepdf.Array([float(v) for v in kutu])
        pdf.Root.Pages.Resources = pdf.make_indirect(pikepdf.Dictionary(ProcSet=pikepdf.Name.PDF))
    buf = io.BytesIO()
    pdf.save(buf)
    return buf.getvalue()


def vakalar():
    """Her vaka: ad, PDF baytlari ve islem listesi."""
    uc = belge(3)
    dort = belge(4)
    out = [
        ('duzenle-geri-ileri', uc, ['EDIT 1 4', 'UNDO', 'REDO', 'EDIT 1 2', 'UNDO', 'UNDO']),
        ('bos-sayfa', uc, ['BLANK 1 100 50 2', 'UNDO', 'BLANK 0 100 50 1', 'BLANK 9 50 50 1']),
        ('sil', dort, ['DELETE 1,2', 'UNDO', 'DELETE 0', 'DELETE 0,1,2']),
        ('cogalt', uc, ['DUP 0', 'EDIT 1 7', 'UNDO', 'UNDO', 'DUP 2']),
        ('tasi', dort, ['MOVE 0 2', 'UNDO', 'MOVE 3 0', 'MOVE 1 1']),
        ('dondur', uc, ['ROTATE 0,1 90', 'ROTATE 0 300', 'ROTATE 1 -180', 'UNDO', 'ROTATE 2 360']),
        ('kurulum-capa', uc, ['SETUP 0 100 50 topleft nofit', 'SETUP 1 100 50 center nofit',
                              'SETUP 2 100 50 bottomleft nofit', 'UNDO']),
        ('kurulum-sigdir', uc, ['SETUP 0 100 100 topleft fit', 'EDIT 0 3',
                                'SETUP 1 400 50 center fit', 'UNDO']),
        ('kurulum-donmus', uc, ['ROTATE 0 90', 'SETUP 0 100 300 bottomleft nofit',
                                'SETUPROT 1 180', 'SETUP 1 100 300 topleft nofit']),
        ('duzen', uc, ['LAYOUT 0 0,0,300,400 10,10,290,390 450',
                       'LAYOUT 0 0,0,300,400 - 0', 'UNDO', 'LAYOUT 1,2 1.5,2.25,300,400 - 90']),
        ('bilgi', uc, ['INFO Title=Kutu;Author=Sahap', 'INFO Title=Kutu',
                       'INFO Title=', 'UNDO', 'INFO Subject=Bir_iki']),
        ('miras', belge(3, miras=True), ['DELETE 0', 'EDIT 0 4', 'BLANK 1 100 50 1', 'UNDO']),
        ('miras-kurulum', belge(2, miras=True), ['SETUP 0 100 50 center nofit', 'ROTATE 1 90']),
        ('tek-sayfa', belge(1), ['DELETE 0', 'DUP 0', 'EDIT 1 4', 'UNDO', 'UNDO']),
        # bilinen sapma, asagidaki BILINEN kumesine bak
        ('ayni-sayfa-tasima', belge(1), ['DUP 0', 'MOVE 1 0', 'UNDO', 'UNDO']),
        ('karisik', dort, ['EDIT 0 4', 'DUP 0', 'DELETE 2', 'MOVE 0 2', 'ROTATE 1 90',
                           'INFO Title=Son', 'UNDO', 'UNDO', 'UNDO', 'UNDO', 'UNDO', 'UNDO']),
        ('buyuk-kutu', belge(2, kutu=(10.5, 20.25, 400.75, 500.125)),
         ['SETUP 0 100 50 topleft nofit', 'SETUP 1 100 50 center nofit']),
    ]
    return out


# ------------------------------------------------------------------ dokumcu
def kutu_metni(obj, key):
    if key not in obj:
        return '-'
    return ','.join('%.4f' % float(v) for v in obj[key])


def durum(doc):
    out = ['COUNT %d' % doc.page_count]
    for i in range(doc.page_count):
        obj = doc.pdf.pages[i].obj
        try:
            icerik = doc.editor(i).data.hex()
        except Exception:
            icerik = 'err'
        rot = int(obj.get('/Rotate', 0)) if '/Rotate' in obj else 0
        out.append('PAGE %d %s %s %d %d %s' % (
            i, kutu_metni(obj, '/MediaBox'), kutu_metni(obj, '/CropBox'), rot,
            doc.page_version(i)[1], icerik))
    bilgi = doc.info()
    out.append('INFO %s' % ' '.join(
        '%s=%s' % (f.label, hx(bilgi.get(f, ''))) for f in ALANLAR))
    out.append('DOC %d %d %d %d%d' % (int(doc.dirty), doc.version, doc.epoch,
                                      int(doc.can_undo), int(doc.can_redo)))
    return out


def islem(doc, line):
    """Bir islem satirini Python tarafinda uygula."""
    w = line.split()
    ad = w[0]
    if ad == 'EDIT':
        doc.edit(int(w[1]), lambda ed: ed.set_path_style(0, line_width=float(w[2])))
    elif ad == 'UNDO':
        doc.undo()
    elif ad == 'REDO':
        doc.redo()
    elif ad == 'BLANK':
        doc.insert_blank(int(w[1]), (float(w[2]), float(w[3])), int(w[4]))
    elif ad == 'DELETE':
        doc.delete_pages([int(v) for v in w[1].split(',')])
    elif ad == 'DUP':
        doc.duplicate_page(int(w[1]))
    elif ad == 'MOVE':
        doc.move_page(int(w[1]), int(w[2]))
    elif ad == 'ROTATE':
        doc.rotate_pages([int(v) for v in w[1].split(',')], int(w[2]))
    elif ad == 'SETUP':
        doc.set_page_setup([int(v) for v in w[1].split(',')], size=(float(w[2]), float(w[3])),
                           anchor=CAPALAR[w[4]], fit=(w[5] == 'fit'))
    elif ad == 'SETUPROT':
        doc.set_page_setup([int(v) for v in w[1].split(',')], rotation=int(w[2]))
    elif ad == 'LAYOUT':
        crop = None if w[3] == '-' else [float(v) for v in w[3].split(',')]
        doc.set_layout([int(v) for v in w[1].split(',')],
                       [float(v) for v in w[2].split(',')], crop, int(w[4]))
    elif ad == 'INFO':
        alanlar = {}
        for part in w[1].split(';'):
            if not part:
                continue
            name, value = part.split('=', 1)
            field = next(f for f in ALANLAR if f.label == name)
            alanlar[field] = value.replace('_', ' ')
        doc.set_info(alanlar)
    else:
        raise AssertionError('bilinmeyen islem: %s' % line)


def dump_python(pdf_path, script_path):
    data = pdf_path.read_bytes()
    try:
        doc = Document(None, data=data)
    except Exception:
        return ['OPEN ERR']
    out = durum(doc)
    for line in script_path.read_text(encoding='ascii').splitlines():
        line = line.strip()
        if not line:
            continue
        out.append('> %s' % line)
        try:
            islem(doc, line)
        except Exception:          # iki taraf gerekceyi farkli adlandiriyor
            out.append('ERR')
        else:
            out += durum(doc)
    doc.close()
    return out


def main():
    cases = vakalar()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_belge'
    work.mkdir(parents=True, exist_ok=True)
    for old in list(work.glob('*.pdf')) + list(work.glob('*.txt')):
        old.unlink()

    sahip = {}
    for i, (ad, data, script) in enumerate(cases):
        base = '%05d' % i
        sahip[base] = ad
        (work / (base + '.pdf')).write_bytes(data)
        (work / (base + '.txt')).write_text(chr(10).join(script) + chr(10), encoding='ascii')

    beklenen = {}
    for base in sorted(sahip):
        try:
            beklenen[base] = dump_python(work / (base + '.pdf'), work / (base + '.txt'))
        except Exception as exc:          # harness hatasi: goster, gizleme
            beklenen[base] = ['HARNESS %s: %s' % (type(exc).__name__, exc)]

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-doc',
         '--example', 'dump_belge', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-4000:])
        return 1

    alinan, base = {}, None
    out = run.stdout.decode('utf-8').replace(chr(13), '').strip(chr(10))
    for line in out.split(chr(10)):
        if line.startswith('# '):
            base = line[2:]
            alinan[base] = []
        elif base is not None:
            alinan[base].append(line)

    satir, bilinen, gercek = 0, [], []
    for base, exp in sorted(beklenen.items()):
        act = alinan.get(base, ['<vaka yok>'])
        satir += max(len(exp), len(act))
        hedef = bilinen if sahip.get(base) in BILINEN else gercek
        for i in range(max(len(exp), len(act))):
            e = exp[i] if i < len(exp) else '<yok>'
            a = act[i] if i < len(act) else '<yok>'
            if e != a:
                hedef.append((base, i, e, a))

    print('%d vaka, %d satir karsilastirildi' % (len(cases), satir))
    print('bilinen sapma (docs/DURUM.md): %d satir, %d vaka'
          % (len(bilinen), len({d[0] for d in bilinen})))
    for base, i, e, a in bilinen[:2]:
        print('  %s satir %d -> python: %s | rust: %s'
              % (sahip.get(base, base), i + 1, e[:60], a[:60]))
    if not gercek:
        print('GERCEK FARK YOK')
        return 0
    print('GERCEK FARK: %d satir, %d vaka' % (len(gercek), len({d[0] for d in gercek})))
    for base, i, e, a in gercek[:12]:
        print('--- %s (%s) satir %d' % (base, sahip.get(base, base), i + 1))
        print('  python: %s' % e[:300])
        print('  rust  : %s' % a[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
