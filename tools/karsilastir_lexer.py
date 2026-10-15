"""Gecici dogrulama betigi (A1): Python lexer ile Rust lexer ayni mi?

Sentetik icerik akislari uretir, ikisini de tokenize eder, satir satir karsilastirir.
Hicbir gercek belge okunmaz; cikti hex kodludur.
"""
import random
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.core.lexer import serialize, tokenize  # noqa: E402


def hexs(b):
    return b.hex()


def dump_python(data):
    """Rust ornegiyle birebir ayni satirlari uret."""
    try:
        instructions = tokenize(data)
    except Exception:
        return ["ERROR"]
    out = []
    for ins in instructions:
        try:
            operands = b' '.join(serialize(o) for o in ins.operands)
            if ins.inline is None:
                inline = '-'
            else:
                inline = '%s:%s' % (hexs(serialize(ins.inline.params)), hexs(ins.inline.data))
        except TypeError:
            # Python serialize, egik cizgisi dusmus anahtar sozcugu (/CS RGB) yazamiyor
            out.append('%d %d %s SERIALIZE-HATASI' % (ins.start, ins.end, ins.op))
            continue
        out.append('%d %d %s %s %s' % (ins.start, ins.end, ins.op, inline, hexs(operands)))
    return out


# ---------------------------------------------------------------- corpus
HAND = [
    b'',
    b'   ',
    b'q Q',
    b'  q  ',
    b'10 20 Td',
    b'q 1 0 0 1 10 20 cm /F1 12 Tf (hi) Tj Q',
    b'1 -2 +3 4.5 -.5 6. 0 S',
    b'true false null S',
    b'/F1 gs',
    b'/A#20B gs',
    b'/A#2 gs',
    b'/F1[1]gs',
    b'/F1%comment\ngs',
    b'1e5 S',
    b'+. S',
    b'5-5 S',
    b'1.2.3 S',
    b'. S',
    b'99999999999999999999999999 S',
    b'-0 -0.0 0.0000001 -0.0000001 S',
    b'(a\\(b\\)c) Tj',
    b'(a(b)c) Tj',
    b'(\\n\\r\\t\\b\\f\\\\) Tj',
    b'(\\101\\7\\400) Tj',
    b'(\\q) Tj',
    b'(a\\\r\nb) Tj',
    b'(a\\\nb) Tj',
    b'(a\nb) Tj',
    b'(abc Tj',
    b'(abc\\',
    b'<48656C6C6F> Tj',
    b'<48 65\n6C> Tj',
    b'<4> Tj',
    b'<> Tj',
    b'<48 Tj',
    b'<< /A [1 (two) /Three] /B << /C null >> >> BDC',
    b'<< /A 1 /B 2 /A 3 >> BDC',
    b'<</A 1>>BDC',
    b'<< /CS RGB >> BDC',
    b'[1 Tj] TJ',
    b'[1 2',
    b'[] TJ',
    b'q ) Q',
    b'q 1 0 0 1 10 20',
    b'q % a comment with ( and / in it\nQ',
    b'%only a comment',
    b'q\x00\x0c\r\n\tQ',
    b'BI /W 10 /H 2 /IM true /Decode [1 0] ID \xfc\x00\x7e\x7eEI Q',
    b'q BI /W 10 /H 2 /IM true /Decode [1 0] ID \xfc\x00\x7e\x7eEI Q',
    b'BI /W 1 /H 2 /BPC 8 /CS /RGB ID  EI \x00\x00\nEI 0 g',
    b'BI /W 4 /H 4 /BPC 8 /CS /G /F /AHx ID 00ff00ff>\nEI Q',
    b'BI /W 4 /H 4 /BPC 8 /CS /G /F /AHx ID 00ff00ff>EI Q',
    b'BI /W 1 /H 1 /BPC 8 /CS /G /F /Fl ID xyz',
    b'BI /W 10 /H 2 /IM true ID \xfc\x00\x7e\x7e EI',
    b'BI /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray ID abcdEI Q',
    b'BI /W 2 /H 2 /BPC 8 /CS /G /F [] ID abcdEI Q',
    b'BI /W 2 /H 2 /BPC 8 /CS /Cs1 ID abcd\nEI Q',
    b'BI /W 0 /H 2 /BPC 8 /CS /G ID ab\nEI Q',
    b'BI /W 2.0 /H 2 /BPC 8 /CS /G ID abcd\nEI Q',
    b'BI /W 2 /H 2 /BPC 8 /CS /CMYK ID ' + b'x' * 16 + b'EI Q',
    b'BI ID abEI',
    b'BI /W 2 /H 2 /IM true /F /AHx ID ff>EI Q',
    b'q 5 5 BI /W 10 /H 2 /IM true ID \xfc\x00\x7e\x7eEI Q',
]

VOCAB = [
    b'q', b'Q', b'cm', b'Tf', b'Tj', b'TJ', b'Td', b'TD', b'BT', b'ET', b're', b'f', b'S',
    b'gs', b'BDC', b'EMC', b'Do', b'm', b'l', b'c', b'h', b'W', b'n', b'sh', b'BI', b'ID', b'EI',
    b'0', b'1', b'-2', b'3.5', b'.5', b'-.25', b'10.', b'+7', b'1e5', b'true', b'false', b'null',
    b'/F1', b'/Im0', b'/A#20B', b'/DeviceRGB', b'/GS1',
    b'(hi)', b'(a\\(b)', b'<4869>', b'<4>', b'[1 2 3]', b'[(a) 1 (b)]', b'[]',
    b'<< /A 1 >>', b'<< /W 2 /H 2 /BPC 8 /CS /G >>',
    b'%comment\n', b'\n', b'\r\n', b'\t', b'\x00', b'\x0c', b'  ',
    b')', b'>>', b']', b'}', b'(unterminated',
]


# docs/DURUM.md'de belgelenmis bilinen sapmalar: fark beklenir, hata degildir.
BILINEN_SAPMALAR = {
    # Python sinirsiz tamsayi tutar, Rust i64'u asinca f64'e duser.
    # PDF'te tamsayilar 32 bit oldugu icin boyle bir akis zaten gecersiz.
    b'99999999999999999999999999 S',
}


def fuzz(count, seed):
    rng = random.Random(seed)
    cases = []
    for _ in range(count):
        n = rng.randint(1, 14)
        parts = []
        for _ in range(n):
            parts.append(rng.choice(VOCAB))
            if rng.random() < 0.8:
                parts.append(b' ')
        cases.append(b''.join(parts))
    return cases


def random_bytes(count, seed):
    rng = random.Random(seed)
    cases = []
    for _ in range(count):
        n = rng.randint(0, 60)
        cases.append(bytes(rng.randrange(256) for _ in range(n)))
    return cases


def main():
    cases = HAND + fuzz(3000, 20261015) + random_bytes(800, 7)
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.bin'):
        old.unlink()
    for i, data in enumerate(cases):
        (work / ('%05d.bin' % i)).write_bytes(data)

    expected = []
    for i, data in enumerate(cases):
        expected.append('# %05d.bin' % i)
        expected.extend(dump_python(data))

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_tokens', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-3000:])
        return 1
    # Rust UTF-8 yazar; operator metni latin-1 cozumlemesidir, UTF-8 ile geri gelir
    text = run.stdout.decode('utf-8').replace('\r\n', '\n')
    actual = text.strip('\n').split('\n')

    case = None
    gercek, bilinen = [], []
    for i in range(max(len(expected), len(actual))):
        exp = expected[i] if i < len(expected) else '<yok>'
        act = actual[i] if i < len(actual) else '<yok>'
        if exp.startswith('# '):
            case = exp[2:]
        if exp == act:
            continue
        data = (work / case).read_bytes() if case else b''
        if 'SERIALIZE-HATASI' in exp or data in BILINEN_SAPMALAR:
            bilinen.append((case, i, exp, act))
        else:
            gercek.append((case, i, exp, act))

    def safe(s):
        return s.encode('unicode_escape').decode('ascii')

    print('%d vaka, %d satir karsilastirildi' % (len(cases), len(expected)))
    print('bilinen sapma (docs/DURUM.md): %d satir' % len(bilinen))
    for case, i, exp, act in bilinen[:5]:
        print('  %s -> python: %s | rust: %s' % (case, safe(exp), safe(act)))
    if not gercek:
        print('GERCEK FARK YOK')
        return 0
    print('GERCEK FARK: %d satir' % len(gercek))
    for case, i, exp, act in gercek[:20]:
        print('%s satir %d' % (case, i))
        print('  python: %s' % safe(exp))
        print('  rust  : %s' % safe(act))
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
