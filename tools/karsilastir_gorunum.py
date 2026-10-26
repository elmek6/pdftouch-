"""Python/Rust page-view arithmetic parity check (AV-16).

Python: `PageView` (`pdfedit/ui/page_view.py`): `object_rect`, `hits`, `band_hits`,
`handle_at`, `_drag_offset`, `_resize_scale`, `_resized_rect`, `resize_matrix`.
Rust: `crates/pdftouch-app/src/view.rs`, through
`cargo run --release -p pdftouch-app --example dump_gorunum`.

How Python is called without a window (the way AV-16 asked for):
  * `PageView` is a QWidget, but these methods only read a few attributes. They are called
    unbound (`PageView.hits(fake, pos)`) on a `SimpleNamespace` that carries `_dev`, `doc`
    (whose `layout(page)` gives `kinds` and `bounds`), `zoom`, `editable`, `hidden_kinds`,
    `selected`, `_handle`, `_press`, `_drag_to` and a no-op `ensure_loaded`. Only QtCore value
    types (QPointF, QRectF, Qt flags) are made; no QApplication, no widget.

Contracts:
  * Python's `_dev` carries the widget margin (`Matrix(z, 0, 0, z, MARGIN, MARGIN)`); Rust's
    view is measured from the page's corner (`view_matrix` = device then zoom). The fake
    `_dev` is built with margin 0, so both sides do the same arithmetic on the same numbers.
  * Boxes are compared as `x y w h`. QRectF keeps width and height and works out right/bottom
    as `x + w`; Rust keeps the four edges. Where that alone makes the last bits differ
    (|diff| <= 1e-9 relative), the line is a known deviation, not a real one; indices,
    handles and hit lists must match exactly.
  * Known deviation (docs/DURUM.md, 18th): a rubber band in Python never selects an object
    whose box has no width or height (a straight horizontal/vertical line): QRectF.contains()
    treats such a box as null. Rust's `Rect::contains` does select it, on purpose.
  * A singular matrix: Python raises, Rust says None; both are printed SINGULAR.
  * Cases: device matrices of an upright, rotated (90/180/270) and cropped page x zoom
    {0.5, 1, 2.5} x a grid of clicks x hidden kind sets, rubber bands, handle grabs around
    boxes from flat to large, drags with and without Shift, resizes from every handle.
"""

import random
import struct
import subprocess
import sys
import types
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from PySide6.QtCore import QPointF, QRectF, Qt  # noqa: E402

from pdfedit.core.kinds import Kind  # noqa: E402
from pdfedit.core.matrix import Matrix  # noqa: E402
from pdfedit.ui.page_view import PageView  # noqa: E402

ZOOMS = (0.5, 1.0, 2.5)
DEVICES = {
    # PDFium's device map for a 300 x 200 page: upright, the three rotations, and a crop
    'duz': (1.0, 0.0, 0.0, -1.0, 0.0, 200.0),
    'r90': (0.0, 1.0, 1.0, 0.0, 0.0, 0.0),
    'r180': (-1.0, 0.0, 0.0, 1.0, 300.0, 0.0),
    'r270': (0.0, -1.0, -1.0, 0.0, 200.0, 300.0),
    'kirpik': (1.0, 0.0, 0.0, -1.0, -10.5, 179.875),
}
SINGULAR = (0.0, 0.0, 0.0, 0.0, 5.0, 5.0)
OBJECTS = [
    ('PATH', (0.0, 0.0, 300.0, 200.0)),      # background
    ('TEXT', (20.0, 150.0, 120.0, 170.0)),
    ('IMAGE', (50.0, 50.0, 150.0, 120.0)),
    ('PATH', (60.0, 60.0, 80.0, 80.0)),
    ('PATH', (60.0, 60.0, 80.0, 80.0)),      # equal box: the later one wins
    ('PATH', (100.0, 100.0, 200.0, 100.0)),  # flat line
    ('SHADING', (10.25, 10.5, 10.25, 30.75)),  # zero width
    ('FORM', (200.0, 20.0, 280.0, 90.0)),
    ('TEXT', (250.5, 150.25, 251.0, 150.75)),  # tiny
]
HIDDEN_SETS = [(), ('PATH',), ('TEXT', 'IMAGE'), ('SHADING', 'FORM', 'OTHER')]


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def unbits(text):
    return struct.unpack('<d', bytes.fromhex(text)[::-1])[0]


def mat_text(m):
    return ' '.join(bits(v) for v in m)


def objects_text(objects):
    return '%d %s' % (len(objects), ' '.join(
        '%s %s' % (kind, ' '.join(bits(v) for v in box)) for kind, box in objects))


def hidden_text(hidden):
    return ','.join(hidden) if hidden else '-'


def rect_text(r):
    return '%s %s %s %s' % (bits(r.x()), bits(r.y()), bits(r.width()), bits(r.height()))


def fake(device, zoom, objects=(), hidden=()):
    layout = types.SimpleNamespace(kinds=[Kind[k] for k, _ in objects],
                                   bounds=[box for _, box in objects])
    self = types.SimpleNamespace(
        _dev=Matrix(*device) @ Matrix(zoom, 0, 0, zoom, 0, 0),
        doc=types.SimpleNamespace(layout=lambda page: layout), page=0, zoom=zoom,
        editable=True, hidden_kinds={Kind[k] for k in hidden}, selected=0,
        _handle=None, _press=None, _drag_to=None, ensure_loaded=lambda: None)
    self.to_page = types.MethodType(PageView.to_page, self)
    self.object_rect = types.MethodType(PageView.object_rect, self)
    self._selection_rect = types.MethodType(PageView._selection_rect, self)
    self._handle_points = PageView._handle_points
    return self


def shift_mods(on):
    return Qt.KeyboardModifier.ShiftModifier if on else Qt.KeyboardModifier.NoModifier


# ------------------------------------------------------------------ cases: (input line, python output)
def obj_cases():
    out = []
    for device in DEVICES.values():
        for zoom in ZOOMS:
            for _, box in OBJECTS:
                self = fake(device, zoom, [('PATH', box)])
                out.append(('OBJ %s %s %s' % (mat_text(device), bits(zoom), ' '.join(bits(v) for v in box)),
                            'OBJ ' + rect_text(PageView.object_rect(self, 0))))
    return out


def hits_cases():
    out = []
    for device in DEVICES.values():
        for zoom in ZOOMS:
            for hidden in HIDDEN_SETS:
                self = fake(device, zoom, OBJECTS, hidden)
                for gx in range(-1, 21):
                    for gy in range(-1, 21):
                        x, y = gx * 16.0 * zoom + 0.5, gy * 16.0 * zoom - 0.25
                        found = PageView.hits(self, QPointF(x, y))
                        line = 'HITS %s %s %s %s %s %s' % (
                            mat_text(device), bits(zoom), bits(x), bits(y), hidden_text(hidden),
                            objects_text(OBJECTS))
                        out.append((line, 'HITS ' + (','.join(map(str, found)) or '-')))
    return out


def band_cases(rng):
    out = []
    for device in DEVICES.values():
        for zoom in ZOOMS:
            for hidden in HIDDEN_SETS:
                self = fake(device, zoom, OBJECTS, hidden)
                bands = [(0, 0, 300 * zoom, 200 * zoom), (-1, -1, 302 * zoom, 202 * zoom)]
                bands += [(rng.uniform(-20, 320) * zoom, rng.uniform(-20, 220) * zoom,
                           rng.uniform(0, 200) * zoom, rng.uniform(0, 150) * zoom)
                          for _ in range(40)]
                bands += [PageView.object_rect(self, i).getRect() for i in range(len(OBJECTS))]
                for band in bands:
                    found = PageView.band_hits(self, QRectF(*band))
                    line = 'BAND %s %s %s %s %s' % (
                        mat_text(device), bits(zoom), ' '.join(bits(v) for v in band),
                        hidden_text(hidden), objects_text(OBJECTS))
                    out.append((line, 'BAND ' + (','.join(map(str, found)) or '-')))
    return out


def handle_cases():
    out = []
    boxes = [(10, 10, 100, 60), (10, 10, 30, 4), (10, 10, 4, 30), (10, 10, 3, 3),
             (10, 10, 16, 16), (10, 10, 15.5, 40), (0.25, 0.75, 200.5, 0)]
    for box in boxes:
        x, y, w, h = box
        for px in range(int(x) - 12, int(x + w) + 13):
            for py in range(int(y) - 12, int(y + h) + 13, 2 if h > 40 else 1):
                for fx in (0.0, 0.5):
                    pos = QPointF(px + fx, py + fx / 2)
                    self = fake(DEVICES['duz'], 1.0)
                    self.object_rect = lambda i, box=box: QRectF(*box)
                    found = PageView.handle_at(self, pos)
                    line = 'HANDLE %s %s %s' % (' '.join(bits(v) for v in box),
                                                bits(pos.x()), bits(pos.y()))
                    out.append((line, 'HANDLE ' + ('NONE' if found is None else '%d %d' % found)))
    return out


def drag_cases(rng):
    out = []
    values = [0.0, -0.0, 3.0, -3.0, 7.5, -7.5, 1e-9]
    pairs = [(a, b) for a in values for b in values] + [
        (rng.uniform(-50, 50), rng.uniform(-50, 50)) for _ in range(100)]
    for dx, dy in pairs:
        for shift in (0, 1):
            self = fake(DEVICES['duz'], 1.0)
            self._press, self._drag_to = QPointF(0, 0), QPointF(dx, dy)
            d = PageView._drag_offset(self, shift_mods(shift))
            out.append(('DRAG %s %s %d' % (bits(dx), bits(dy), shift),
                        'DRAG %s %s' % (bits(d.x()), bits(d.y()))))
    return out


def resize_cases(rng):
    out = []
    boxes = [(10, 20, 100, 50), (10, 20, 0.5, 50), (10, 20, 100, 0.5), (0, 0, 1, 1),
             (12.25, 30.5, 64.75, 33.125)]
    drags = [(0, 0), (10, 5), (-200, -300), (-99, 0), (0, -49), (3.5, -7.25)]
    drags += [(rng.uniform(-80, 80), rng.uniform(-80, 80)) for _ in range(6)]
    devices = list(DEVICES.values()) + [SINGULAR]
    for hx in (-1, 0, 1):
        for hy in (-1, 0, 1):
            if (hx, hy) == (0, 0):
                continue
            for box in boxes:
                for dx, dy in drags:
                    for shift in (0, 1):
                        for device in devices:
                            for zoom in (1.0, 2.5):
                                self = fake(device, zoom)
                                self.object_rect = lambda i, box=box: QRectF(*box)
                                self._handle = (hx, hy)
                                self._press, self._drag_to = QPointF(0, 0), QPointF(dx, dy)
                                scale = PageView._resize_scale(self, shift_mods(shift))
                                sx, sy, anchor = scale
                                rect = PageView._resized_rect(self, QRectF(*box), scale)
                                try:
                                    m = PageView.resize_matrix(self, scale)
                                    matrix = mat_text(m.values())
                                except ZeroDivisionError:
                                    matrix = 'SINGULAR'
                                line = 'RESIZE %d %d %s %s %s %d %s %s' % (
                                    hx, hy, ' '.join(bits(v) for v in box), bits(dx), bits(dy),
                                    shift, mat_text(device), bits(zoom))
                                out.append((line, 'RESIZE %s %s %s %s %s %s' % (
                                    bits(sx), bits(sy), bits(anchor.x()), bits(anchor.y()),
                                    rect_text(rect), matrix)))
    return out


def close_floats(python_line, rust_line):
    p, r = python_line.split(' '), rust_line.split(' ')
    if len(p) != len(r) or p[0] != r[0]:
        return False
    for a, b in zip(p[1:], r[1:]):
        if a == b:
            continue
        if len(a) != 16 or len(b) != 16:
            return False
        try:
            x, y = unbits(a), unbits(b)
        except ValueError:
            return False
        if abs(x - y) > 1e-9 * max(1.0, abs(x), abs(y)):
            return False
    return True


FLAT = {i for i, (_, (l, b, r, t)) in enumerate(OBJECTS) if l == r or b == t}


def null_rect_band(python_line, rust_line):
    """Qt's QRectF.contains() never holds a box without width or height; Rust's does."""
    if not python_line.startswith('BAND '):
        return False
    def found(line):
        text = line.split(' ')[1]
        return set() if text == '-' else {int(i) for i in text.split(',')}
    p, r = found(python_line), found(rust_line)
    return p <= r and (r - p) <= FLAT


def main():
    rng = random.Random(20261026)
    cases = (obj_cases() + hits_cases() + band_cases(rng) + handle_cases() + drag_cases(rng)
             + resize_cases(rng))
    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-app', '--example',
         'dump_gorunum'], cwd=str(RUST), input=''.join(line + '\n' for line, _ in cases),
        capture_output=True, text=True)
    if run.returncode != 0:
        print('Rust dumper failed (exit=%d).' % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1
    actual = run.stdout.splitlines()
    known, real = {}, []
    for i in range(max(len(cases), len(actual))):
        line, python_line = cases[i] if i < len(cases) else ('<yok>', '<yok>')
        rust_line = actual[i] if i < len(actual) else '<yok>'
        if python_line == rust_line:
            continue
        if close_floats(python_line, rust_line) or null_rect_band(python_line, rust_line):
            kind = python_line.split(' ')[0]
            known[kind] = known.get(kind, 0) + 1
        else:
            real.append((i + 1, line, python_line, rust_line))
    counts = {}
    for line, _ in cases:
        counts[line.split(' ')[0]] = counts.get(line.split(' ')[0], 0) + 1
    print('%d vaka: %s' % (len(cases), ', '.join('%s %d' % kv for kv in counts.items())))
    if known:
        print('bilinen sapma (docs/DURUM.md 18.: QRectF son bitler / bos kutu bantta): %s'
              % ', '.join('%s %d satir' % kv for kv in known.items()))
    if real:
        print('GERCEK FARK: %d satir' % len(real))
        for n, line, p, r in real[:12]:
            print('--- satir %d: %s\n  Python: %s\n  Rust  : %s' % (n, line[:200], p, r))
        return 1
    print('GERCEK FARK YOK' if known else 'FARK YOK')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
