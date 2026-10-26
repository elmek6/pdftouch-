"""Python/Rust continuous-scrolling strip parity check (AV-17).

Python: `PageStrip` (`pdfedit/ui/page_view.py`: `visible_pages`, `most_visible`,
`release_far`, `position`, `scroll_to`, `KEEP`) and `thumbnails.py > _fit`.
Rust: `crates/pdftouch-app/src/strip.rs` and `thumbs::fit`, through
`cargo run --release -p pdftouch-app --example dump_serit`.

How Python is called without a window (AV-16's way): the methods are called unbound on a
`SimpleNamespace` whose `views` are stand-ins with `page`, `y()`, `height()`, `isVisible()`,
`has_image` and `drop_image()`, and whose `scroll` gives `verticalScrollBar()` (`value()`,
`setValue()` clamped to `0 .. total - view`, as QScrollBar does) and `viewport().height()`.
`_fit` is called unbound with a stand-in `doc.page_size`. No QApplication, no widget.

Contracts:
  * A Python view sits at `y` = the sum of the heights (and gaps) above it, which is what
    Rust's `Strip::new(heights, gap)` computes. The comparison is of the arithmetic on that
    geometry, in continuous mode (the only mode Rust's strip serves).
  * Qt geometry and scroll positions are whole pixels. Heights and gaps are therefore whole
    numbers here, plus a set of fractional heights >= 1 for the queries that do not round.
    `scroll_to` sets an integer (`top + int(offset * height)`), so Rust's `scroll_for` is
    compared after truncation toward zero.
  * `most_visible` with nothing in view: Python falls back to the current page, Rust says
    None; both are printed NONE (the caller keeps the current page).
  * `release_far` is compared as the set of pages that keep their bitmap.
  * Known deviation (docs/DURUM.md, 17th): a view scrolled to or past the strip's end
    (never reached by a scroll bar). Python's `position` says (last page, 0), Rust's `place`
    (last page, 1), on purpose (tests/strip.rs). Counted apart.
  * Thumbnail sizes: only finite, positive page sizes (a page without size never reaches
    `_fit`: PDFium's layout falls back to 612 x 792).
"""

import math
import random
import struct
import subprocess
import sys
import types
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.ui import thumbnails  # noqa: E402
from pdfedit.ui.page_view import PageStrip  # noqa: E402


def bits(value):
    return '%016x' % struct.unpack('<Q', struct.pack('<d', float(value)))[0]


def unbits(text):
    return struct.unpack('<d', bytes.fromhex(text)[::-1])[0]


class Bar:
    def __init__(self, value, maximum):
        self._value, self.maximum = value, maximum

    def value(self):
        return self._value

    def setValue(self, v):
        self._value = min(max(int(v), 0), self.maximum)


def fake_strip(heights, gap, scroll, view):
    views, y = [], 0
    for page, h in enumerate(heights):
        views.append(types.SimpleNamespace(
            page=page, y=(lambda y=y: y), height=(lambda h=h: h), isVisible=lambda: True,
            has_image=True, dropped=False))
        views[-1].drop_image = (lambda v=views[-1]: setattr(v, 'dropped', True))
        y += h + gap
    total = (y - gap) if heights else 0
    bar = Bar(scroll, max(0, int(total - view)))
    port = types.SimpleNamespace(height=lambda: view)
    self = types.SimpleNamespace(
        views=views, continuous=True, current=0, KEEP=PageStrip.KEEP,
        scroll=types.SimpleNamespace(verticalScrollBar=lambda: bar, viewport=lambda: port),
        layout=lambda: types.SimpleNamespace(activate=lambda: None))
    self.view_top = types.MethodType(PageStrip.view_top, self)
    self.visible_pages = types.MethodType(PageStrip.visible_pages, self)
    return self, bar


def strip_text(heights, gap):
    return '%s %s' % (bits(gap), ','.join(bits(h) for h in heights) if heights else '-')


STRIPS_INT = [
    ([], 0), ([800], 0), ([800], 10), ([800, 800, 800], 10), ([800, 600, 1200, 400, 800], 12),
    ([100] * 30, 8), ([0, 500, 0, 500], 10), ([1, 1, 1], 0), ([1123, 794, 1123], 20),
]
STRIPS_FRAC = [([841.89 * 1.25, 595.28 * 1.25, 841.89 * 1.25], 10.0),
               ([1.5, 250.75, 3000.125], 0.0)]


def queries(rng):
    out = []
    for heights, gap in STRIPS_INT + STRIPS_FRAC:
        integer = (heights, gap) in STRIPS_INT
        total = sum(heights) + gap * max(0, len(heights) - 1)
        scrolls = sorted({0, 1, 5, 400, 799, 800, 801, 810, int(total // 2),
                          int(max(0, total - 600)), int(total), int(total + 50)}
                         | {rng.randrange(0, int(total) + 2) for _ in range(20)})
        if not integer:
            scrolls = [s + 0.5 for s in scrolls] + scrolls
        for view in (600, 300, 1):
            for scroll in scrolls:
                for kind in ('VIS', 'MOST', 'KEEP'):
                    out.append((kind, heights, gap, scroll, view))
        for scroll in scrolls:
            out.append(('PLACE', heights, gap, scroll, 600))
        if integer:
            for page in range(len(heights)):
                for fraction in (0.0, 0.25, 0.5, 0.999, 1.0, 1 / 3):
                    for view in (600, 300):
                        out.append(('SCROLL', heights, gap, (page, fraction), view))
    return out


def python_answer(kind, heights, gap, arg, view):
    scroll = 0 if kind == 'SCROLL' else arg
    self, bar = fake_strip(heights, gap, scroll, view)
    s = strip_text(heights, gap)
    if kind == 'VIS':
        seen = PageStrip.visible_pages(self)
        return ('VIS %s %s %s' % (s, bits(arg), bits(view)),
                'VIS ' + (','.join('%d:%s' % (p, bits(h)) for p, h in seen) or '-'))
    if kind == 'MOST':
        seen = PageStrip.visible_pages(self)
        answer = PageStrip.most_visible(self) if seen else 'NONE'
        return 'MOST %s %s %s' % (s, bits(arg), bits(view)), 'MOST %s' % answer
    if kind == 'KEEP':
        PageStrip.release_far(self)
        kept = [v.page for v in self.views if not v.dropped]
        return ('KEEP %s %s %s' % (s, bits(arg), bits(view)),
                'KEEP ' + (','.join(map(str, kept)) or '-'))
    if kind == 'PLACE':
        if not heights:
            return 'PLACE %s %s' % (s, bits(arg)), 'PLACE NONE'
        page, fraction = PageStrip.position(self)
        return 'PLACE %s %s' % (s, bits(arg)), 'PLACE %d %s' % (page, bits(fraction))
    page, fraction = arg
    PageStrip.scroll_to(self, page, fraction)
    return ('SCROLL %s %d %s %s' % (s, page, bits(fraction), bits(view)),
            'SCROLL %d' % bar.value())


def fit_cases(rng):
    sizes = [(595.0, 842.0), (842.0, 595.0), (612.0, 792.0), (100.0, 100.0), (1.0, 192.0),
             (3.0, 192.0), (5.0, 192.0), (192.0, 5.0), (0.5, 0.25), (14400.0, 1.0),
             (595.276, 841.89), (96.0, 48.0), (192.0, 7.0), (192.0, 9.0)]
    sizes += [(rng.uniform(1, 2000), rng.uniform(1, 2000)) for _ in range(300)]
    sizes += [(float(w), 192.0) for w in range(1, 192, 2)]
    out = []
    for w, h in sizes:
        self = types.SimpleNamespace(doc=types.SimpleNamespace(page_size=lambda page, w=w, h=h: (w, h)))
        tw, th, s = thumbnails.ThumbnailList._fit(self, 0) if hasattr(thumbnails, 'ThumbnailList') \
            else fit_function()(self, 0)
        out.append(('FIT %s %s' % (bits(w), bits(h)), 'FIT %d %d %s' % (tw, th, bits(s))))
    return out


def fit_function():
    for value in vars(thumbnails).values():
        if isinstance(value, type) and '_fit' in vars(value):
            return vars(value)['_fit']
    raise SystemExit('thumbnails._fit bulunamadi')


def main():
    rng = random.Random(20261026)
    cases = [python_answer(*q) for q in queries(rng)] + fit_cases(rng)
    run = subprocess.run(
        ['cargo', 'run', '--quiet', '--release', '-p', 'pdftouch-app', '--example',
         'dump_serit'], cwd=str(RUST), input=''.join(line + '\n' for line, _ in cases),
        capture_output=True, text=True)
    if run.returncode != 0:
        print('Rust dumper failed (exit=%d).' % run.returncode)
        print(run.stderr[-4000:])
        return run.returncode or 1
    actual = run.stdout.splitlines()
    real, known = [], 0
    for i in range(max(len(cases), len(actual))):
        line, python_line = cases[i] if i < len(cases) else ('<yok>', '<yok>')
        rust_line = actual[i] if i < len(actual) else '<yok>'
        if rust_line.startswith('SCROLL '):
            rust_line = 'SCROLL %d' % math.trunc(unbits(rust_line.split(' ')[1]))
        if python_line == rust_line:
            continue
        if past_end(line, python_line, rust_line):
            known += 1
            continue
        real.append((i + 1, line, python_line, rust_line))
    counts = {}
    for line, _ in cases:
        counts[line.split(' ')[0]] = counts.get(line.split(' ')[0], 0) + 1
    print('%d vaka: %s' % (len(cases), ', '.join('%s %d' % kv for kv in counts.items())))
    if known:
        print('bilinen sapma (docs/DURUM.md, 17. sapma: seridin sonundan asagisi): %d satir' % known)
    kinds = {}
    for _, line, _, _ in real:
        kinds[line.split(' ')[0]] = kinds.get(line.split(' ')[0], 0) + 1
    if real:
        print('fark turleri: %s' % kinds)
        print('GERCEK FARK: %d satir' % len(real))
        for n, line, p, r in real[:12]:
            print('--- satir %d: %s\n  Python: %s\n  Rust  : %s' % (n, line[:160], p, r))
        return 1
    print('GERCEK FARK YOK' if known else 'FARK YOK')
    return 0


def past_end(line, python_line, rust_line):
    """PLACE at or below the strip's end: Python says the last page's top, Rust its bottom."""
    if not line.startswith('PLACE '):
        return False
    _, gap, heights, scroll = line.split(' ')
    hs = [unbits(h) for h in heights.split(',')] if heights != '-' else []
    total = sum(hs) + unbits(gap) * max(0, len(hs) - 1)
    last = len(hs) - 1
    return (unbits(scroll) >= total and python_line == 'PLACE %d %s' % (last, bits(0.0))
            and rust_line.startswith('PLACE %d ' % last))


if __name__ == '__main__':
    raise SystemExit(main())
