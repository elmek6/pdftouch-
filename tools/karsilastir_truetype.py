"""Dogrulama betigi (A4/3): Python truetype.py ile Rust truetype.rs ayni mi?

Her vaka bir font dosyasi. Fontlar Python tarafindaki tests/ttf_util.py ile **kodla
uretilir** (build_ttf / build_ttc); sistemden ya da disaridan hicbir font okunmaz.
Bozuk vakalar bu fontlarin kirpilmasi ya da tek tek baytlarinin degistirilmesiyle
kurulur.

Karsilastirilan: scan_file'in verdigi yuzler, her yuz indeksi icin TrueTypeFont'un
okudugu her alan, cmap, program() baytlari, embed()'in urettigi butun sayilar ve
/ToUnicode CMap, bir de scan_folder'in sirasi. Float'lar ham bit, metinler UTF-8'in
hex'i olarak basilir: karsilastirma tam, ve hicbir belge icerigi okunabilir degil
(7. degismez).

Iki sozlesme (karsilastirilamayan, bilincli):
  * yuklenemeyen fontta yalnizca **basarisizlik** karsilastirilir, gerekcesi degil:
    Python hangi istisnayi firlatirsa onu, Rust TrueTypeError ile adlandiriyor.
  * find_embedded (sayfa gezerek eski gomuyu bulma) PDF nesne modeli ister, B0'da
    gelecek; kurali Rust tarafinda Type0Embedding::matches olarak duruyor ve birim
    testleriyle korunuyor.
"""
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))
sys.path.insert(0, str(PY_SRC / 'tests'))

import pikepdf  # noqa: E402

from pdfedit.core.truetype import TrueTypeFont, embed, scan_file, scan_folder  # noqa: E402
from ttf_util import build_ttc, build_ttf  # noqa: E402

# Rust tarafindaki dump_truetype.rs ile ayni liste olmali.
INDICES = [0, 1, 2, 3]


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def hx(data):
    return data.hex() if isinstance(data, bytes) else data.encode('utf-8').hex()


def sayilar(values):
    return ','.join(str(int(v)) for v in values)


def dump_face(font):
    """Bir yuzun Python tarafindaki ciktisi; Rust tarafi ayni satirlari basmali."""
    out = [
        'LOAD %d %s %d %d %d %d %s %s %s %d %d %d %s %d %d' % (
            font.units_per_em, sayilar(font.bbox), font.mac_style, font.ascent,
            font.descent, font.num_glyphs, hx(font.family), hx(font.full_name),
            hx(font.ps_name), font.fs_type, font.cap_height, font.weight,
            bits(font.italic_angle), int(font.fixed_pitch), int(font.is_collection)),
        'ADV %s' % sayilar(font.advances),
        'CMAP %s' % ','.join('%d:%d' % (c, g) for c, g in sorted(font.cmap.items())),
        'PROG %s' % font.program().hex(),
    ]
    pdf = pikepdf.new()
    try:
        obj = embed(pdf, font)
    except Exception:
        return out + ['EMBED ERR']
    cid = obj.DescendantFonts[0]
    fd = cid.FontDescriptor
    program = fd.FontFile2.read_bytes()
    out.append('EMBED %s %d %s %s %d %d %d %d %d %d' % (
        hx(str(obj.BaseFont)[1:]), int(fd.Flags), sayilar(fd.FontBBox),
        bits(fd.ItalicAngle), int(fd.Ascent), int(fd.Descent), int(fd.CapHeight),
        int(fd.StemV), int(cid.DW), len(program)))
    out.append('W %s' % sayilar(cid.W[1]))
    out.append('TOUNI %s' % obj.ToUnicode.read_bytes().hex())
    return out


def dump_python(path):
    out = []
    try:
        faces = scan_file(str(path))
    except Exception:
        out.append('SCAN ERR')
    else:
        for face in faces:
            out.append('SCAN %d %s %s %s %d %d %s' % (
                face.index, hx(face.family), hx(face.style), hx(face.full_name),
                int(face.embeddable), int(face.truetype), hx(face.label)))
        out.append('SCAN END %d' % len(faces))
    for index in INDICES:
        try:
            font = TrueTypeFont.from_file(str(path), index)
        except Exception:      # iki taraf gerekceyi farkli adlandiriyor
            out.append('FACE %d ERR' % index)
            continue
        out.append('FACE %d' % index)
        out += dump_face(font)
    return out


# ---------------------------------------------------------------- vakalar
def tablo_offset(data, tag):
    """Bir .ttf'in tablo dizininde `tag`'in (offset, length) ikilisi."""
    n = struct.unpack_from('>H', data, 4)[0]
    for i in range(n):
        o = 12 + 16 * i
        if data[o:o + 4] == tag:
            return struct.unpack_from('>II', data, o + 8)
    raise KeyError(tag)


def yama(data, tag, icinde, bicim, *values):
    """Bir tablonun icindeki alani degistir."""
    off = tablo_offset(data, tag)[0]
    out = bytearray(data)
    struct.pack_into(bicim, out, off + icinde, *values)
    return bytes(out)


def cases():
    """Her vaka: ad, uzanti ve font baytlari."""
    duz = build_ttf()
    out = [
        # saglam fontlar
        ('duz', 'ttf', duz),
        ('tekharf', 'ttf', build_ttf(chars='A')),
        ('turkce', 'ttf', build_ttf(chars='şğıİÖÇ')),
        ('genis', 'ttf', build_ttf(chars=''.join(chr(c) for c in range(0x20, 0x7f)))),
        ('yuksek-bmp', 'ttf', build_ttf(chars='A\ufb01\uffee')),
        ('uzunad', 'ttf', build_ttf(family='Cok Uzun Aile Adi', style='Bold Italic')),
        ('adda-yasak-karakter', 'ttf', build_ttf(family='Ku(tu)/A#B', style='R')),
        ('gomulemez-2', 'ttf', build_ttf(fs_type=0x0002)),
        ('gomulemez-200', 'ttf', build_ttf(fs_type=0x0200)),
        ('gomulebilir-8', 'ttf', build_ttf(fs_type=0x0008)),
        ('gomulebilir-4', 'ttf', build_ttf(fs_type=0x0004)),
        # koleksiyonlar: program() yeniden kuruluyor
        ('ttc-iki', 'ttc', build_ttc([{'family': 'Bir'}, {'family': 'Iki', 'style': 'Bold'}])),
        ('ttc-uc', 'ttc', build_ttc([{'family': 'A'}, {'family': 'B'}, {'family': 'C'}])),
        ('ttc-tek', 'ttc', build_ttc([{'family': 'Yalniz'}])),
        ('ttc-gomulemez', 'ttc', build_ttc([{'family': 'X', 'fs_type': 2}, {'family': 'Y'}])),
        # bozuk dosyalar
        ('bos', 'ttf', b''),
        ('kisa', 'ttf', duz[:8]),
        ('yarim-dizin', 'ttf', duz[:20]),
        ('yarim-govde', 'ttf', duz[:len(duz) // 2]),
        ('son-bayt-eksik', 'ttf', duz[:-1]),
        ('cop', 'ttf', b'merhaba dunya' * 10),
        ('ttcf-ama-kisa', 'ttc', b'ttcf' + b'\0' * 8),
        ('ttcf-cok-yuz', 'ttc', b'ttcf\0\1\0\0' + struct.pack('>I', 9999) + b'\0' * 40),
    ]
    # tek tek alan yamalari
    out += [
        ('upem-sifir', 'ttf', yama(duz, b'head', 18, '>H', 0)),
        ('upem-2048', 'ttf', yama(duz, b'head', 18, '>H', 2048)),
        ('macstyle-italik', 'ttf', yama(duz, b'head', 44, '>H', 2)),
        ('bbox-negatif', 'ttf', yama(duz, b'head', 36, '>4h', -100, -300, 1100, 900)),
        ('hhea-az-metrik', 'ttf', yama(duz, b'hhea', 34, '>H', 2)),
        ('hhea-sifir-metrik', 'ttf', yama(duz, b'hhea', 34, '>H', 0)),
        ('hhea-cok-metrik', 'ttf', yama(duz, b'hhea', 34, '>H', 9999)),
        ('maxp-cok-glif', 'ttf', yama(duz, b'maxp', 4, '>H', 50)),
        ('os2-agir', 'ttf', yama(duz, b'OS/2', 4, '>H', 700)),
        ('os2-surum-1', 'ttf', yama(duz, b'OS/2', 0, '>H', 1)),
        ('os2-surum-5', 'ttf', yama(duz, b'OS/2', 0, '>H', 5)),
        ('post-italik-aci', 'ttf', yama(duz, b'post', 4, '>i', -12 * 65536)),
        ('post-sabit-aralik', 'ttf', yama(duz, b'post', 12, '>I', 1)),
        ('cmap-bilinmeyen-bicim', 'ttf', yama(duz, b'cmap', 12, '>H', 6)),
        ('cmap-sifir-alt-tablo', 'ttf', yama(duz, b'cmap', 2, '>H', 0)),
        ('cmap-mac-platform', 'ttf', yama(duz, b'cmap', 4, '>HH', 1, 0)),
        ('cmap-3-10', 'ttf', yama(duz, b'cmap', 4, '>HH', 3, 10)),
        ('name-mac-roman', 'ttf', yama(duz, b'name', 6, '>HHH', 1, 0, 0)),
        ('name-ingilizce-degil', 'ttf', yama(duz, b'name', 10, '>H', 0x40c)),
        ('name-bilinmeyen-platform', 'ttf', yama(duz, b'name', 6, '>HH', 7, 3)),
        ('name-sifir-kayit', 'ttf', yama(duz, b'name', 2, '>H', 0)),
        ('name-tasan-dizge', 'ttf', yama(duz, b'name', 16, '>H', 60000)),
    ]
    # ps adi bos kalacak sekilde: yalnizca yasakli karakterlerden olusan aile adi
    out.append(('ps-adi-bos', 'ttf', build_ttf(family='()', style='<>')))
    return out


def main():
    vakalar = cases()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_ttf'
    work.mkdir(parents=True, exist_ok=True)
    for old in list(work.glob('*.ttf')) + list(work.glob('*.ttc')):
        old.unlink()

    sahip = {}
    for i, (ad, uzanti, data) in enumerate(vakalar):
        dosya = '%05d.%s' % (i, uzanti)
        sahip[dosya] = ad
        (work / dosya).write_bytes(data)

    beklenen = {}
    for dosya in sorted(sahip):
        try:
            beklenen[dosya] = dump_python(work / dosya)
        except Exception as exc:            # harness hatasi: goster, gizleme
            beklenen[dosya] = ['HARNESS %s: %s' % (type(exc).__name__, exc)]
    beklenen['@folder'] = ['FOLDER %s %d %s' % (hx(Path(f.path).name), f.index, hx(f.label))
                           for f in scan_folder(str(work))]

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_truetype', '--', str(work)],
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
        print('--- %s (%s)' % (dosya, sahip.get(dosya, dosya)))
        print('  python: %s' % exp_line[:300])
        print('  rust  : %s' % act_line[:300])
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
