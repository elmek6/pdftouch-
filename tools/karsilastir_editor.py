"""Gecici dogrulama betigi (A3/2): Python editoru ile Rust editoru ayni baytlari mi uretiyor?

Cerrahi duzenlemenin tum iddiasi bu: dokunulmayan her bayt aynen kalir. Her senaryo bir
betik dosyasi (CONTENT + EDIT satirlari), iki taraf da ayni betigi oynatip sonucu hex
olarak basar. Icerik akislari sentetik ve ASCII; gercek belge okunmaz.
"""
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

import pikepdf  # noqa: E402

from pdfedit.core.editor import EditError, PageEditor  # noqa: E402
from pdfedit.core.fonts import MissingGlyphs  # noqa: E402
from pdfedit.core.matrix import Matrix  # noqa: E402


# ---------------------------------------------------------------- sayfa
def make_pdf(content):
    """Rust tarafindaki TestModel ile ayni kaynaklar: F1/F2 fontlari ve bir /GS0."""
    pdf = pikepdf.new()
    page = pdf.add_blank_page(page_size=(200, 100))

    def font(base, width):
        return pdf.make_indirect(pikepdf.Dictionary(
            Type=pikepdf.Name.Font, Subtype=pikepdf.Name.Type1,
            BaseFont=pikepdf.Name('/' + base), Encoding=pikepdf.Name.WinAnsiEncoding,
            FirstChar=32, LastChar=126, Widths=[width] * 95))

    # /GS0: ca var ama fazladan bir anahtar da var, bu yuzden yeniden kullanilamaz
    ext = pikepdf.Dictionary(GS0=pdf.make_indirect(pikepdf.Dictionary(
        Type=pikepdf.Name.ExtGState, ca=0.5, LW=2)))
    page.obj.Resources = pikepdf.Dictionary(
        Font=pikepdf.Dictionary(F1=font('Helvetica', 500), F2=font('Courier', 600)),
        ExtGState=ext,
        XObject=pikepdf.Dictionary(
            Im0=pdf.make_stream(b'\x00', Type=pikepdf.Name.XObject,
                                Subtype=pikepdf.Name.Image, Width=2, Height=2,
                                ColorSpace=pikepdf.Name.DeviceGray, BitsPerComponent=8),
            Fx=pdf.make_stream(b'', Type=pikepdf.Name.XObject,
                               Subtype=pikepdf.Name.Form, BBox=[0, 0, 10, 10])))
    page.obj.Contents = pdf.make_stream(content)
    return pdf


def unhex(text):
    return bytes.fromhex(text)


def floats(text):
    return [float(p) for p in text.split(',')]


def matrix(text):
    return Matrix(*floats(text))


TEXT_KEYS = {
    'text': lambda v: ('text', unhex(v).decode('utf-8')),
    'font': lambda v: ('font', v),
    'size': lambda v: ('font_size', float(v)),
    'tc': lambda v: ('char_space', float(v)),
    'tw': lambda v: ('word_space', float(v)),
    'tz': lambda v: ('hscale', float(v)),
    'tl': lambda v: ('leading', float(v)),
    'ts': lambda v: ('rise', float(v)),
    'tr': lambda v: ('render_mode', int(v)),
    'fill': lambda v: ('fill_rgb', floats(v)),
    'stroke': lambda v: ('stroke_rgb', floats(v)),
    'move': lambda v: ('move', matrix(v)),
}
STYLE_KEYS = {
    'fill': lambda v: ('fill_rgb', floats(v)),
    'stroke': lambda v: ('stroke_rgb', floats(v)),
    'width': lambda v: ('line_width', float(v)),
}


def kwargs(args, table):
    out = {}
    for arg in args:
        key, value = arg.split('=', 1)
        name, parsed = table[key](value)
        out[name] = parsed
    return out


def error_tag(exc):
    if isinstance(exc, MissingGlyphs):
        return 'GLYPHS %s' % exc.chars.encode('utf-8').hex()
    if isinstance(exc, ZeroDivisionError):
        return 'ZERO'
    if isinstance(exc, IndexError):
        return 'NOOBJ'
    return str(exc)


def dump_python(script):
    lines = script.split('\n')
    content = unhex(lines[0].removeprefix('CONTENT '))
    out = []
    pdf = make_pdf(content)
    try:
        ed = PageEditor(pdf, 0)
    except Exception as exc:
        return ['OPEN ERR %s' % error_tag(exc)]
    out.append('OPEN %d %s' % (len(ed.objects), ed.data.hex()))

    for line in lines[1:]:
        if not line.startswith('EDIT '):
            continue
        parts = line[5:].split()
        command, args = parts[0], parts[1:]
        try:
            if command == 'text':
                ed.edit_text(int(args[0]), **kwargs(args[1:], TEXT_KEYS))
            elif command == 'transform':
                ed.transform_object(int(args[0]), matrix(args[1]))
            elif command == 'pathstyle':
                ed.set_path_style(int(args[0]), **kwargs(args[1:], STYLE_KEYS))
            elif command == 'opacity':
                ed.set_opacity(int(args[0]), float(args[1]))
            elif command == 'delete':
                ed.delete_object(int(args[0]))
            elif command == 'append':
                ed.append(unhex(args[0]))
            elif command == 'prepend':
                ed.prepend(unhex(args[0]))
            elif command == 'isolated':
                ed.append_isolated(unhex(args[0]))
            elif command == 'restore':
                ed.restore(unhex(args[0]))
            elif command == 'commit':
                ed.commit()
            else:
                raise AssertionError('bilinmeyen komut %s' % command)
        except (EditError, MissingGlyphs, IndexError, ZeroDivisionError) as exc:
            out.append('%s ERR %s' % (command, error_tag(exc)))
            continue
        out.append('%s OK %d %d %s' % (command, len(ed.objects), int(ed.modified), ed.data.hex()))

    out.append('HISTORY %s' % ','.join(
        '%d:%d:%s' % (start, end, new.hex()) for start, end, new in ed.history))
    res = ed.page.Resources
    out.append('GSTATES %d' % len(res.ExtGState))
    return out


# ---------------------------------------------------------------- senaryolar
CONTENTS = {
    'two': b'BT /F1 40 Tf 10 20 Td (A) Tj 60 0 Td (B) Tj ET',
    'one': b'BT /F1 40 Tf 10 20 Td (Hello) Tj ET',
    'tj': b'BT /F1 40 Tf 10 20 Td [(A) -200 (B)] TJ ET',
    'quote': b'BT /F1 40 Tf 20 TL 10 80 Td (A) \' (B) \' ET',
    'dquote': b'BT /F1 40 Tf 20 TL 10 80 Td 5 2 (A) " ET',
    'glued': b'BT /F1 40 Tf 10 20 TD[(a)]TJ ET',
    'states': b'BT /F1 40 Tf 2 Tc 3 Tw 90 Tz 5 Ts 1 Tr 10 20 Td (A) Tj (B) Tj ET',
    'colored': b'1 0 0 rg 0 1 0 RG BT /F1 40 Tf (A) Tj ET',
    'spaced': b'/Cs1 cs 0.2 0.3 scn BT /F1 40 Tf (A) Tj ET',
    'rot': b'q 0.866 0.5 -0.5 0.866 10 10 cm BT /F1 40 Tf (A) Tj ET Q',
    'gs': b'/GS0 gs BT /F1 40 Tf (A) Tj ET',
    'paths': b'1 0 0 RG 0 0 1 rg 10 10 50 30 re B 20 20 m 40 40 l S',
    'clip': b'0 0 50 50 re W n 10 10 20 20 re f',
    'clippaint': b'0 0 50 50 re W f',
    'img': b'q 50 0 0 50 10 10 cm /Im0 Do Q',
    'form': b'q /Fx Do Q',
    'inline': b'q 50 0 0 50 10 10 cm BI /W 2 /H 2 /IM true ID abcdEI Q',
    'shading': b'/Sh0 sh',
    'empty': b'',
    'nofont': b'BT /F9 40 Tf (A) Tj ET',
    'zero': b'BT /F1 0 Tf 10 20 Td (A) Tj (B) Tj ET',
    'multi': (b'q 2 0 0 2 0 0 cm /GS0 gs BT /F1 40 Tf 10 20 Td (A) Tj 60 0 Td (B) Tj ET '
              b'0 0 10 10 re f Q'),
}

EDITS = [
    'text 0 text=%s' % b'Z'.hex(),
    'text 0 text=%s' % b'Hello world'.hex(),
    'text 0 text=%s' % ''.encode('utf-8').hex(),
    'text 0 text=%s' % 'Ç'.encode('utf-8').hex(),
    'text 0 size=20',
    'text 0 size=40',
    'text 0 font=F2',
    'text 0 font=F1',
    'text 0 font=F2 text=%s' % b'Zz'.hex(),
    'text 0 tc=2',
    'text 0 tc=2 tw=3 tz=90',
    'text 0 tl=30',
    'text 0 ts=5',
    'text 0 tr=1',
    'text 0 tr=0',
    'text 0 fill=1,0,0',
    'text 0 stroke=0,1,0',
    'text 0 fill=2,-1,0.5',
    'text 0 move=1,0,0,1,10,0',
    'text 0 move=2,0,0,2,0,0',
    'text 0 move=0,0,0,0,0,0',
    'text 0 size=12 move=1,0,0,1,5,5 fill=0,0,1 tl=10',
    'text 1 text=%s' % b'Z'.hex(),
    'text 1 move=1,0,0,1,10,0',
    'text 5 text=%s' % b'Z'.hex(),
    'transform 0 1,0,0,1,10,5',
    'transform 0 2,0,0,2,0,0',
    'transform 0 0,0,0,0,0,0',
    'transform 1 1,0,0,1,10,5',
    'pathstyle 0 fill=1,0,0',
    'pathstyle 0 fill=1,0,0 stroke=0,1,0 width=3',
    'pathstyle 1 width=2',
    'opacity 0 0.4',
    'opacity 0 1.5',
    'opacity 0 -1',
    'opacity 1 0.4',
    'delete 0',
    'delete 1',
    'append %s' % b'0 0 1 1 re f'.hex(),
    'prepend %s' % b'0 0 1 1 re f'.hex(),
    'isolated %s' % b'BT /F1 10 Tf (X) Tj ET'.hex(),
    'commit',
]

SEQUENCES = [
    ['text 0 text=%s' % b'Z'.hex(), 'text 1 text=%s' % b'Y'.hex(), 'commit'],
    ['opacity 0 0.4', 'opacity 1 0.4', 'opacity 0 0.4'],
    ['delete 0', 'delete 0'],
    ['append %s' % b'0 0 1 1 re f'.hex(), 'delete 0', 'commit', 'prepend %s' % b'1 g'.hex()],
    ['isolated %s' % b'0 0 1 1 re f'.hex(), 'isolated %s' % b'0 0 2 2 re f'.hex()],
    ['text 0 size=20', 'commit', 'text 0 size=30'],
    ['text 0 move=1,0,0,1,10,0', 'transform 0 1,0,0,1,0,10'],
    ['restore %s' % b'BT /F1 40 Tf (Q) Tj ET'.hex(), 'text 0 text=%s' % b'Z'.hex()],
]


def scripts():
    out = []
    for name, content in CONTENTS.items():
        head = 'CONTENT %s' % content.hex()
        for edit in EDITS:
            out.append((name, head + '\nEDIT ' + edit))
        for i, sequence in enumerate(SEQUENCES):
            out.append((name, head + '\n' + '\n'.join('EDIT ' + e for e in sequence)))
    return out


def main():
    cases = scripts()
    work = Path(sys.argv[1] if len(sys.argv) > 1 else '.') / 'corpus_edit'
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob('*.txt'):
        old.unlink()
    names = []
    for i, (name, script) in enumerate(cases):
        path = work / ('%05d.txt' % i)
        path.write_text(script, encoding='ascii')
        names.append(name)

    expected = []
    for i, (name, script) in enumerate(cases):
        expected.append('# %05d.txt' % i)
        try:
            expected.extend(dump_python(script))
        except Exception as exc:          # harness hatasi: goster, gizleme
            expected.append('HARNESS %s: %s' % (type(exc).__name__, exc))

    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '--example', 'dump_edits', '--', str(work)],
        cwd=str(RUST), capture_output=True,
    )
    if run.returncode != 0:
        print('cargo hata verdi:')
        print(run.stderr.decode('utf-8', 'replace')[-4000:])
        return 1
    actual = run.stdout.decode('utf-8').replace('\r\n', '\n').strip('\n').split('\n')

    case, diffs = None, []
    for i in range(max(len(expected), len(actual))):
        exp = expected[i] if i < len(expected) else '<yok>'
        act = actual[i] if i < len(actual) else '<yok>'
        if exp.startswith('# '):
            case = exp[2:]
        if exp != act:
            diffs.append((case, exp, act))

    print('%d senaryo, %d satir karsilastirildi' % (len(cases), len(expected)))
    if not diffs:
        print('FARK YOK')
        return 0
    print('FARK: %d satir, %d senaryo' % (len(diffs), len({d[0] for d in diffs})))
    for case, exp, act in diffs[:12]:
        script = (work / case).read_text(encoding='ascii').split('\n')
        print('--- %s' % case)
        print('  icerik: %r' % bytes.fromhex(script[0].removeprefix('CONTENT ')))
        for line in script[1:]:
            print('  %s' % line)
        print('  python: %s' % exp)
        print('  rust  : %s' % act)
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
