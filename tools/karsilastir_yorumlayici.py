"""Gecici dogrulama betigi (A3): Python yorumlayicisi ile Rust yorumlayicisi ayni mi?

En kritik nokta 1. degismez: gorunur nesneler PDFium ile ayni sirada ve ayni indekste
cikmali. Float'lar ham bit olarak, bayt dizileri hex olarak basilir (tam esitlik, ve
hicbir belge icerigi okunabilir degil).
"""
import random
import struct
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.core.fonts import FontInfo  # noqa: E402
from pdfedit.core.interpreter import Interpreter  # noqa: E402
from pdfedit.core.lexer import serialize, tokenize  # noqa: E402


def f(v):
    """Float -> ham bit (Rust tarafi f64::to_bits ile ayni)."""
    return '%016x' % struct.unpack('>Q', struct.pack('>d', float(v)))[0]


def mat(m):
    return ' '.join(f(v) for v in m.values())


def maybe(v):
    return '-' if v is None else f(v)


# ---------------------------------------------------------------- kaynaklar
def make_font(name, *, is_type0, code_bytes, widths, default_width, has_widths,
              vertical, to_unicode, simple_map):
    """Interpreter'in bir fonttan istedigi her seyi tasiyan gercek bir FontInfo.

    __init__ pikepdf sozlugu istedigi icin atlanir; isinstance denetimi gecerli kalir.
    """
    font = FontInfo.__new__(FontInfo)
    font.resource_name = name
    font.is_type0 = is_type0
    font.code_bytes = code_bytes
    font.widths = widths
    font.default_width = default_width
    font.has_widths = has_widths
    font.vertical = vertical
    font.to_unicode = to_unicode
    font.simple_map = simple_map
    return font


def fonts():
    f1 = make_font('F1', is_type0=False, code_bytes=1,
                   widths={32: 278.0, 65: 667.0, 66: 667.0, 97: 556.0}, default_width=500.0,
                   has_widths=True, vertical=False, to_unicode={},
                   simple_map={32: ' ', 65: 'A', 66: 'B', 97: 'a'})
    f2 = make_font('F2', is_type0=True, code_bytes=2, widths={3: 500.0, 4: 600.0},
                   default_width=1000.0, has_widths=True, vertical=False,
                   to_unicode={3: 'X', 4: 'Y'}, simple_map={})
    fv = make_font('FV', is_type0=True, code_bytes=2, widths={3: 500.0, 4: 600.0},
                   default_width=1000.0, has_widths=True, vertical=True,
                   to_unicode={3: 'X', 4: 'Y'}, simple_map={})
    fn = make_font('FN', is_type0=False, code_bytes=1,
                   widths={32: 278.0, 65: 667.0, 66: 667.0, 97: 556.0}, default_width=500.0,
                   has_widths=False, vertical=False, to_unicode={},
                   simple_map={32: ' ', 65: 'A', 66: 'B', 97: 'a'})
    return {'F1': f1, 'F2': f2, 'FV': fv, 'FN': fn}


class Resources:
    """Im0 ve Im1 goruntu, geri kalan her sey form (eksik ad KeyError -> FORM)."""
    XObject = {'/Im0': {'/Subtype': '/Image'}, '/Im1': {'/Subtype': '/Image'},
               '/Fx': {'/Subtype': '/Form'}}


# ---------------------------------------------------------------- dokum
def state(gs):
    ops = ','.join('%s:%s' % (op, raw.hex()) for op, raw in gs.state_ops)
    clips = ','.join('%s:%s:%s' % (rule.decode('latin-1'), mat(ctm), path.hex())
                     for ctm, path, rule in gs.clips)
    return ' '.join([
        gs.font if gs.font is not None else '-',
        f(gs.font_size), f(gs.char_space), f(gs.word_space), f(gs.hscale),
        f(gs.leading), f(gs.rise), str(gs.render_mode), f(gs.line_width),
        gs.fill_cs.hex(), gs.fill_col.hex(), gs.stroke_cs.hex(), gs.stroke_col.hex(),
        gs.fill_restore().hex(), gs.stroke_restore().hex(), ops, clips,
    ])


def dump_python(data, loaded):
    try:
        instructions = tokenize(data)
    except Exception:
        return ['ERROR']
    interp = Interpreter(data, instructions, Resources(), loaded)
    objects = interp.run()
    out = []
    for o in objects:
        if o.kind.name == 'TEXT':
            payload = '%s | %s | %s %s %d %s' % (
                mat(o.tm), mat(o.tlm), maybe(o.h0), maybe(o.advance),
                int(o.followers), o.text.encode('utf-8').hex())
        elif o.kind.name == 'PATH':
            payload = '%s %d' % (o.paint, int(o.has_clip))
        elif o.inline is not None:
            payload = '%s:%s' % (serialize(o.inline.params).hex(), o.inline.data.hex())
        elif o.xobject is not None:
            payload = '%s %s' % (o.xobject, o.kind.name)
        else:
            payload = '-'
        out.append('OBJ %d %s %d %d | %s | %s | %s | %s' % (
            o.index, o.kind.name, o.first, o.last,
            mat(o.state.ctm), mat(o.page_matrix), state(o.state), payload))
    out.append('END | %s' % state(interp.end_state))
    return out


# ---------------------------------------------------------------- corpus
HAND = [
    b'',
    b'BT /F1 12 Tf (AB) Tj ET',
    b'BT /F1 12 Tf 10 20 Td (AB) Tj (a) Tj ET',
    b'BT /F1 12 Tf [(A) -100 (B)] TJ ET',
    b'BT /F1 12 Tf [(A) true (B)] TJ ET',
    b'BT /F1 12 Tf [] TJ (A) Tj ET',
    b'BT /F1 12 Tf 14 TL (A) \' 2 3 (B) " ET',
    b'BT /F1 12 Tf 1 0 0 1 5 5 Tm (A) Tj 2 0 0 2 0 0 Tm (B) Tj ET',
    b'BT /F1 12 Tf 10 TL (A) Tj T* (B) Tj ET',
    b'BT /F1 12 Tf 5 Tw (A B) Tj ET',
    b'BT /F1 12 Tf 50 Tz 2 Tc (AB) Tj ET',
    b'BT /F1 12 Tf 3 Ts 1 Tr (AB) Tj ET',
    b'BT /F1 12 Tf 1.9 Tr (A) Tj ET',
    b'BT /F2 12 Tf <00030004> Tj ET',
    b'BT /FV 12 Tf <0003> Tj ET',
    b'BT /FN 12 Tf (A) Tj ET',
    b'BT /F9 12 Tf (A) Tj ET',
    b'BT 12 Tf (A) Tj ET',
    b'BT /F1 12 Tf () Tj (A) Tj ET',
    b'BT /F1 12 Tf (A) Tj 5 0 Td (B) Tj ET',
    b'BT /F1 12 Tf (A) Tj 5 0 TD (B) Tj ET',
    b'BT /F1 12 Tf (A) Tj ET 5 0 Td (B) Tj',
    b'BT /F1 12 Tf (A) Tj BT (B) Tj ET',
    b'BT (x) 1 Td ET',
    b'BT /F1 12 Tf (A) (B) Tj ET',
    b'BT /F1 12 Tf [(A) (B)] TJ ET',
    b'BT /F1 12 Tf (A) \' ET',
    b'BT /F1 12 Tf \' ET',
    b'BT /F1 12 Tf 2 (B) " ET',
    b'BT /F1 12 Tf (x) (y) 3 (B) " ET',
    # yollar
    b'10 10 m S 5 5 m h B 0 0 m 10 10 l S 0 0 5 5 re f',
    b'0 0 10 10 re f',
    b'0 0 10 10 re W n 1 0 0 RG 0 0 5 5 re S',
    b'0 0 10 10 re W* n 0 0 5 5 re f',
    b'0 0 10 10 re W f',
    b'W n 0 0 10 10 re f',
    b'W 0 0 10 10 re f',
    b'10 10 m 20 20 l h f',
    b'10 10 m 20 20 20 30 30 30 c S',
    b'10 10 m 20 20 30 30 v S',
    b'10 10 m 20 20 30 30 y S',
    b'0 0 10 10 re n',
    b'0 0 10 10 re b*',
    b'q 0 0 10 10 re W n Q 0 0 5 5 re f',
    # durum
    b'q 2 0 0 2 0 0 cm 0 0 1 1 re f Q 0 0 1 1 re f',
    b'q q q 0 0 1 1 re f Q Q Q 0 0 1 1 re f',
    b'Q Q q q 0 0 1 1 re f',
    b'0.5 g 1 0 0 rg /Cs1 cs 0.1 0.2 scn 0 0 1 1 re f',
    b'/Cs1 cs 0.1 scn 0.5 g 0 0 1 1 re f',
    b'/Cs1 CS 0.1 SCN 0.5 G 0 0 1 1 re S',
    b'0 0 0 1 k 0 0 0 1 K 0 0 1 1 re B',
    b'/GS1 gs /GS2 gs 0 0 1 1 re f',
    b'/G1 gs /G2 gs /G3 gs /G4 gs /G5 gs /G6 gs /G7 gs /G8 gs /G9 gs 0 0 1 1 re f',
    b'3 w [1 2] 0 d 1 J 2 j 5 M /RelativeColorimetric ri 0.5 i 0 0 1 1 re S',
    b'3 w 4 w 0 0 1 1 re S',
    b'(x) w 0 0 1 1 re S',
    b'1 2 3 cm 0 0 1 1 re f',
    b'1 2 3 4 5 6 7 cm 0 0 1 1 re f',
    b'(x) cm 0 0 1 1 re f',
    b'cm 0 0 1 1 re f',
    b'1 0 0 1 10 20 cm BT /F1 12 Tf (A) Tj ET',
    # nesneler
    b'/Im0 Do /Fx Do /Unknown Do',
    b'Do',
    b'5 Do',
    b'q 2 0 0 2 10 10 cm /Im0 Do Q',
    b'/Sh0 sh',
    b'BI /W 2 /H 2 /IM true ID abcdEI',
    b'q BI /W 2 /H 2 /IM true ID abcdEI Q /Im1 Do',
    b'0 0 1 1 re f BI /W 2 /H 2 /IM true ID abcdEI 0 0 1 1 re f',
]

VOCAB = [
    b'q', b'Q', b'1 0 0 1 10 20 cm', b'2 0 0 2 0 0 cm', b'0.5 g', b'1 0 0 rg',
    b'/Cs1 cs', b'0.1 0.2 scn', b'0.5 G', b'1 0 0 RG', b'/Cs2 CS', b'0.3 SCN',
    b'3 w', b'[1 2] 0 d', b'1 J', b'2 j', b'5 M', b'/Perceptual ri', b'0.5 i',
    b'/GS1 gs', b'/GS2 gs',
    b'BT', b'ET', b'/F1 12 Tf', b'/F2 12 Tf', b'/FV 12 Tf', b'/FN 12 Tf', b'/F9 12 Tf',
    b'2 Tc', b'3 Tw', b'50 Tz', b'14 TL', b'2 Ts', b'1 Tr', b'10 20 Td', b'5 -5 TD',
    b'1 0 0 1 5 5 Tm', b'T*', b'(AB) Tj', b'(a) Tj', b'() Tj', b'<00030004> Tj',
    b'[(A) -100 (B)] TJ', b'[] TJ', b'(A) \'', b'2 3 (B) "',
    b'10 10 m', b'20 20 l', b'20 20 30 30 40 40 c', b'20 20 30 30 v', b'20 20 30 30 y',
    b'h', b'0 0 10 10 re', b'W', b'W*', b'S', b's', b'f', b'F', b'f*', b'B', b'B*',
    b'b', b'b*', b'n', b'/Im0 Do', b'/Fx Do', b'/Sh0 sh',
    b'BI /W 2 /H 2 /IM true ID abcdEI',
    b'(x) cm', b'1 2 3 cm', b'Tf', b'Tj', b'Td', b'%yorum\n',
]


def fuzz(count, seed):
    rng = random.Random(seed)
    cases = []
    for _ in range(count):
        parts = []
        for _ in range(rng.randint(1, 18)):
            parts.append(rng.choice(VOCAB))
            parts.append(b' ')
        cases.append(b''.join(parts))
    return cases


def main():
    cases = HAND + fuzz(4000, 20261015)
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_obj'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.bin'):
        old.unlink()
    for i, data in enumerate(cases):
        (work / ('%05d.bin' % i)).write_bytes(data)

    loaded = fonts()
    expected = []
    for i, data in enumerate(cases):
        expected.append('# %05d.bin' % i)
        expected.extend(dump_python(data, loaded))

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_objects', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-3000:])
        return 1
    actual = run.stdout.decode('utf-8').replace('\r\n', '\n').strip('\n').split('\n')

    case = None
    diffs = []
    for i in range(max(len(expected), len(actual))):
        exp = expected[i] if i < len(expected) else '<yok>'
        act = actual[i] if i < len(actual) else '<yok>'
        if exp.startswith('# '):
            case = exp[2:]
        if exp != act:
            diffs.append((case, i, exp, act))

    print('%d vaka, %d satir karsilastirildi' % (len(cases), len(expected)))
    if not diffs:
        print('FARK YOK')
        return 0
    print('FARK: %d satir, %d vaka' % (len(diffs), len({d[0] for d in diffs})))
    for case, i, exp, act in diffs[:12]:
        data = (work / case).read_bytes()
        print('--- %s: %r' % (case, data[:120]))
        print('  python: %s' % exp)
        print('  rust  : %s' % act)
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
