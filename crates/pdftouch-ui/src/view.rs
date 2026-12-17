//! The page view's arithmetic: where an object is on screen, what a click hits, where the
//! handles are and what a drag does to an object.
//!
//! Nothing here knows the window library. Points are in *view pixels* (y down, the page's top-left
//! corner at the origin, zoom applied); the page space of the file is PDF points with y up.
//! The device matrix is the one PDFium draws with, so boxes line up on rotated and cropped
//! pages too. The rules are the Python original's `PageView`: the smallest object under the
//! pointer wins, the later one on a tie, and a drag moves or scales in device space.

use std::collections::BTreeSet;

use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;

/// What a Fit command asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The page as wide as the window.
    Width,
    /// The whole page inside the window.
    Page,
}

impl Fit {
    /// Both, in the order the zoom list shows them.
    pub const ALL: [Fit; 2] = [Fit::Width, Fit::Page];

    /// What a document gets when first shown: the whole page, as in the Python version.
    pub const OPENING: Fit = Fit::Page;

    /// The name in the zoom list (and what can be typed in the zoom box).
    pub fn label(self) -> &'static str {
        match self {
            Fit::Width => "Fit Width",
            Fit::Page => "Fit Page",
        }
    }
}

/// Half the size of a selection handle, in pixels.
pub const HANDLE: f64 = 3.0;
/// How far from a handle's centre it can still be grabbed, in pixels.
pub const HANDLE_HIT: f64 = 5.0;
/// The smallest box a resize may produce, in pixels.
pub const MIN_SIZE: f64 = 2.0;
/// How far the pointer must travel before a press becomes a drag, in pixels.
pub const DRAG_THRESHOLD: f64 = 4.0;
/// How far outside an object a click still hits it, in pixels.
pub const HIT_SLACK: f64 = 2.0;
/// How far outside an object the selection box is drawn, in pixels.
pub const SELECTION_PAD: f64 = 2.0;

/// The zoom range, as a factor of the page's own size.
pub const ZOOM_MIN: f64 = 0.1;
/// The largest zoom.
pub const ZOOM_MAX: f64 = 4.0;
/// What one zoom step multiplies by.
pub const ZOOM_STEP: f64 = 1.25;

/// A point in view pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Distance from the left edge.
    pub x: f64,
    /// Distance from the top edge.
    pub y: f64,
}

impl Point {
    /// A point.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// A box in view pixels, `left <= right` and `top <= bottom`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// The left edge.
    pub left: f64,
    /// The top edge.
    pub top: f64,
    /// The right edge.
    pub right: f64,
    /// The bottom edge.
    pub bottom: f64,
}

impl Rect {
    /// The box spanned by two corners, in whichever order they come.
    pub fn from_corners(a: Point, b: Point) -> Self {
        Self {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        }
    }

    /// Width.
    pub fn width(&self) -> f64 {
        self.right - self.left
    }

    /// Height.
    pub fn height(&self) -> f64 {
        self.bottom - self.top
    }

    /// The middle.
    pub fn center(&self) -> Point {
        Point::new(
            (self.left + self.right) / 2.0,
            (self.top + self.bottom) / 2.0,
        )
    }

    /// The box grown by `by` on every side (shrunk when negative).
    #[must_use]
    pub fn grown(&self, by: f64) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    /// The box moved by an offset.
    #[must_use]
    pub fn moved(&self, by: Point) -> Self {
        Self {
            left: self.left + by.x,
            top: self.top + by.y,
            right: self.right + by.x,
            bottom: self.bottom + by.y,
        }
    }

    /// Whether `other` lies entirely inside this box.
    pub fn contains(&self, other: &Rect) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && other.right <= self.right
            && other.bottom <= self.bottom
    }

    /// The smallest box holding both.
    #[must_use]
    pub fn united(&self, other: &Rect) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Which keys are held while the pointer works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Shift: one axis only, or the aspect ratio kept.
    pub shift: bool,
    /// Ctrl: add to the selection.
    pub ctrl: bool,
    /// Alt: step through a stack of objects.
    pub alt: bool,
}

impl Modifiers {
    /// Whether a click adds to the selection rather than replacing it.
    pub fn adds(self) -> bool {
        self.ctrl || self.shift
    }
}

// ---------------------------------------------------------------------- the page on screen

/// Page space to view pixels: PDFium's device map, then the zoom.
pub fn view_matrix(to_device: Matrix, zoom: f64) -> Matrix {
    to_device.then(Matrix::scale(zoom, zoom))
}

/// An object's box on screen, from its `[left, bottom, right, top]` in page points.
pub fn object_rect(view: Matrix, bounds: [f64; 4]) -> Rect {
    let [left, bottom, right, top] = bounds;
    let corners = [(left, bottom), (right, bottom), (right, top), (left, top)];
    let points = corners.map(|(x, y)| view.apply(x, y));
    let xs = points.map(|point| point.0);
    let ys = points.map(|point| point.1);
    Rect {
        left: xs.into_iter().fold(f64::INFINITY, f64::min),
        top: ys.into_iter().fold(f64::INFINITY, f64::min),
        right: xs.into_iter().fold(f64::NEG_INFINITY, f64::max),
        bottom: ys.into_iter().fold(f64::NEG_INFINITY, f64::max),
    }
}

/// A point of the view in page space; `None` for a singular view matrix.
pub fn to_page(view: Matrix, at: Point) -> Option<(f64, f64)> {
    view.inverse().map(|inverse| inverse.apply(at.x, at.y))
}

/// What a drag from `a` to `b` is in page space.
pub fn page_delta(view: Matrix, a: Point, b: Point) -> Option<(f64, f64)> {
    let (x0, y0) = to_page(view, a)?;
    let (x1, y1) = to_page(view, b)?;
    Some((x1 - x0, y1 - y0))
}

// ---------------------------------------------------------------------- what is hit

/// The page's objects as the view sees them.
#[derive(Debug, Clone, Copy)]
pub struct Objects<'a> {
    /// Each object's kind, in PDFium order.
    pub kinds: &'a [Kind],
    /// Each object's box in page points.
    pub bounds: &'a [[f64; 4]],
    /// The kinds that may not be selected (the Filter menu).
    pub hidden: &'a BTreeSet<Kind>,
}

/// The objects under a point, smallest first.
///
/// Large backgrounds are rarely what one wants, so the smallest box wins; of two equal
/// boxes the later one, which is drawn on top.
pub fn hits(view: Matrix, zoom: f64, at: Point, objects: Objects<'_>) -> Vec<usize> {
    let Some((x, y)) = to_page(view, at) else {
        return Vec::new();
    };
    let tolerance = HIT_SLACK / zoom;
    let mut found: Vec<(f64, usize)> = Vec::new();
    for (index, [left, bottom, right, top]) in objects.bounds.iter().copied().enumerate() {
        if objects
            .kinds
            .get(index)
            .is_none_or(|kind| objects.hidden.contains(kind))
        {
            continue;
        }
        if left - tolerance <= x
            && x <= right + tolerance
            && bottom - tolerance <= y
            && y <= top + tolerance
        {
            found.push(((right - left) * (top - bottom), index));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    found.into_iter().map(|(_, index)| index).collect()
}

/// The selectable objects lying entirely inside a rubber band.
pub fn band_hits(view: Matrix, band: Rect, objects: Objects<'_>) -> Vec<usize> {
    objects
        .bounds
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            objects
                .kinds
                .get(*index)
                .is_some_and(|kind| !objects.hidden.contains(kind))
        })
        .filter(|(_, bounds)| band.contains(&object_rect(view, **bounds)))
        .map(|(index, _)| index)
        .collect()
}

// ---------------------------------------------------------------------- handles

/// One of the eight handles around a selected object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// Top left corner.
    NorthWest,
    /// Middle of the top edge.
    North,
    /// Top right corner.
    NorthEast,
    /// Middle of the left edge.
    West,
    /// Middle of the right edge.
    East,
    /// Bottom left corner.
    SouthWest,
    /// Middle of the bottom edge.
    South,
    /// Bottom right corner.
    SouthEast,
}

impl Handle {
    /// All eight, row by row from the top left.
    pub const ALL: [Handle; 8] = [
        Handle::NorthWest,
        Handle::North,
        Handle::NorthEast,
        Handle::West,
        Handle::East,
        Handle::SouthWest,
        Handle::South,
        Handle::SouthEast,
    ];

    /// Which way the handle pulls: `-1` left/up, `0` neither, `1` right/down.
    pub fn direction(self) -> (i8, i8) {
        match self {
            Self::NorthWest => (-1, -1),
            Self::North => (0, -1),
            Self::NorthEast => (1, -1),
            Self::West => (-1, 0),
            Self::East => (1, 0),
            Self::SouthWest => (-1, 1),
            Self::South => (0, 1),
            Self::SouthEast => (1, 1),
        }
    }

    /// Where the handle sits on a box.
    pub fn position(self, rect: &Rect) -> Point {
        let (hx, hy) = self.direction();
        let center = rect.center();
        Point::new(
            match hx {
                -1 => rect.left,
                0 => center.x,
                _ => rect.right,
            },
            match hy {
                -1 => rect.top,
                0 => center.y,
                _ => rect.bottom,
            },
        )
    }

    /// The pointer shape that goes with the handle.
    pub fn cursor(self) -> ResizeCursor {
        match self.direction() {
            (0, _) => ResizeCursor::Vertical,
            (_, 0) => ResizeCursor::Horizontal,
            (hx, hy) if hx == hy => ResizeCursor::DiagonalDown,
            _ => ResizeCursor::DiagonalUp,
        }
    }
}

/// The pointer shapes a resize can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeCursor {
    /// Up and down.
    Vertical,
    /// Left and right.
    Horizontal,
    /// Top left to bottom right.
    DiagonalDown,
    /// Bottom left to top right.
    DiagonalUp,
}

/// The box drawn around a selected object.
pub fn selection_rect(object: Rect) -> Rect {
    object.grown(SELECTION_PAD)
}

/// The handle under a point, given the selection box.
pub fn handle_at(selection: &Rect, at: Point) -> Option<Handle> {
    // column by column, as the Python original looks: a point between two handles of a
    // small box gets the same one (tools/karsilastir_gorunum.py)
    const LOOKED_AT: [Handle; 8] = [
        Handle::NorthWest,
        Handle::West,
        Handle::SouthWest,
        Handle::North,
        Handle::South,
        Handle::NorthEast,
        Handle::East,
        Handle::SouthEast,
    ];
    LOOKED_AT.into_iter().find(|handle| {
        let (hx, hy) = handle.direction();
        // the edge handles of a flat box would sit on top of its corners
        if (hx == 0 && selection.width() < 4.0 * HANDLE_HIT)
            || (hy == 0 && selection.height() < 4.0 * HANDLE_HIT)
        {
            return false;
        }
        let place = handle.position(selection);
        (at.x - place.x).abs() <= HANDLE_HIT && (at.y - place.y).abs() <= HANDLE_HIT
    })
}

// ---------------------------------------------------------------------- dragging

/// A drag moved by one axis only, when Shift is held.
pub fn drag_offset(drag: Point, modifiers: Modifiers) -> Point {
    if !modifiers.shift {
        drag
    } else if drag.x.abs() >= drag.y.abs() {
        Point::new(drag.x, 0.0)
    } else {
        Point::new(0.0, drag.y)
    }
}

/// A resize in device space: the factors and the point that stays where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    /// The horizontal factor.
    pub sx: f64,
    /// The vertical factor.
    pub sy: f64,
    /// The fixed point: the opposite corner or edge.
    pub anchor: Point,
}

impl Scale {
    /// Whether the resize changes anything.
    pub fn is_change(&self) -> bool {
        (self.sx - 1.0).abs() > 1e-6 || (self.sy - 1.0).abs() > 1e-6
    }
}

/// What dragging `handle` by `drag` does to an object whose box is `rect`.
pub fn resize_scale(handle: Handle, rect: &Rect, drag: Point, modifiers: Modifiers) -> Scale {
    let (hx, hy) = handle.direction();
    let center = rect.center();
    let anchor = Point::new(
        match hx {
            0 => center.x,
            h if h < 0 => rect.right,
            _ => rect.left,
        },
        match hy {
            0 => center.y,
            h if h < 0 => rect.bottom,
            _ => rect.top,
        },
    );
    let mut sx = 1.0;
    let mut sy = 1.0;
    if hx != 0 && rect.width() >= 1.0 {
        sx = (rect.width() + f64::from(hx) * drag.x).max(MIN_SIZE) / rect.width();
    }
    if hy != 0 && rect.height() >= 1.0 {
        sy = (rect.height() + f64::from(hy) * drag.y).max(MIN_SIZE) / rect.height();
    }
    if hx != 0 && hy != 0 && modifiers.shift {
        let s = if (sx - 1.0).abs() >= (sy - 1.0).abs() {
            sx
        } else {
            sy
        };
        sx = s;
        sy = s;
    }
    Scale { sx, sy, anchor }
}

/// The box a resize leaves.
pub fn resized_rect(rect: &Rect, scale: Scale) -> Rect {
    let along = |from: f64, to: f64, factor: f64, anchor: f64| {
        let a = anchor + (from - anchor) * factor;
        let b = anchor + (to - anchor) * factor;
        (a.min(b), a.max(b))
    };
    let (left, right) = along(rect.left, rect.right, scale.sx, scale.anchor.x);
    let (top, bottom) = along(rect.top, rect.bottom, scale.sy, scale.anchor.y);
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

/// The page-space matrix of a device-space scale about an anchor.
///
/// Applied to an object it scales it the way the drag showed; `None` when the view matrix
/// is singular.
pub fn resize_matrix(view: Matrix, scale: Scale) -> Option<Matrix> {
    let device = Matrix::translate(-scale.anchor.x, -scale.anchor.y)
        .then(Matrix::scale(scale.sx, scale.sy))
        .then(Matrix::translate(scale.anchor.x, scale.anchor.y));
    Some(view.then(device).then(view.inverse()?))
}

// ---------------------------------------------------------------------- zoom

/// A zoom, kept inside the range.
pub fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(ZOOM_MIN, ZOOM_MAX)
}

/// The zoom one step further in (`steps > 0`) or out.
pub fn zoom_stepped(zoom: f64, steps: i32) -> f64 {
    clamp_zoom(zoom * ZOOM_STEP.powi(steps))
}

/// The zoom that makes a page fit into `room` pixels; `None` for a page without size.
pub fn zoom_fitting(page: (f64, f64), room: (f64, f64), width_only: bool) -> Option<f64> {
    if page.0 <= 0.0 || page.1 <= 0.0 {
        return None;
    }
    let by_width = room.0 / page.0;
    let zoom = if width_only {
        by_width
    } else {
        by_width.min(room.1 / page.1)
    };
    Some(clamp_zoom(zoom))
}
