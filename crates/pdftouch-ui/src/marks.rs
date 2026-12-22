//! What the page view draws over the page, as a flat list of marks, with no window library.
//!
//! [`crate::gesture::Overlay`] says what is on the page (hits, boxes, handles, the band); the
//! interface that has no painter of its own (the Slint window did) wants a list of rectangles to place over
//! the page picture. [`marks`] makes that list, in the order they are painted. Every number is
//! in view pixels, the page's top-left corner being the origin.

use crate::gesture::{FieldLook, Overlay, union};
use crate::shell::Tool;
use crate::view::{HANDLE, Point, Rect};

/// What a mark looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    /// A search hit.
    Find,
    /// The search hit that is current.
    FindCurrent,
    /// The outline of the object under the pointer.
    Hover,
    /// One of several selected objects.
    Many,
    /// The box round several selected objects.
    All,
    /// The box of the one selected object.
    Single,
    /// A handle square of that box.
    Handle,
    /// The rubber band.
    Band,
    /// A rectangle being drawn.
    DrawRect,
    /// A line being drawn: [`Mark::line`] has its ends.
    DrawLine,
    /// A part of the page picture shown somewhere else, as the object follows the pointer.
    Ghost,
    /// A form field that can be filled in (pale blue).
    Field,
    /// A form field that must be filled in and is empty (pale blue, red edge).
    FieldRequired,
    /// The form field open for typing.
    FieldFocused,
    /// Selected text (View mode).
    TextSelection,
}

/// One thing to paint over the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// What it looks like.
    pub kind: MarkKind,
    /// Where it is.
    pub rect: Rect,
    /// For [`MarkKind::Ghost`]: the part of the page picture it shows.
    pub source: Option<Rect>,
    /// For [`MarkKind::DrawLine`]: the two ends.
    pub line: Option<(Point, Point)>,
}

impl Mark {
    fn of(kind: MarkKind, rect: Rect) -> Self {
        Self {
            kind,
            rect,
            source: None,
            line: None,
        }
    }
}

/// The ghost of `from` shown at `to`, cut to what the page picture has: the part of `from`
/// outside the page has no picture, and the part of `to` it would have landed on goes too.
/// `None` when nothing of it is on the page.
fn ghost(from: Rect, to: Rect, page: (f64, f64)) -> Option<Mark> {
    let page_rect = Rect {
        left: 0.0,
        top: 0.0,
        right: page.0,
        bottom: page.1,
    };
    let cut = Rect {
        left: from.left.max(page_rect.left),
        top: from.top.max(page_rect.top),
        right: from.right.min(page_rect.right),
        bottom: from.bottom.min(page_rect.bottom),
    };
    if !(cut.width() > 0.0 && cut.height() > 0.0 && from.width() > 0.0 && from.height() > 0.0) {
        return None;
    }
    let (kx, ky) = (to.width() / from.width(), to.height() / from.height());
    let target = Rect {
        left: to.left + (cut.left - from.left) * kx,
        top: to.top + (cut.top - from.top) * ky,
        right: to.right - (from.right - cut.right) * kx,
        bottom: to.bottom - (from.bottom - cut.bottom) * ky,
    };
    Some(Mark {
        source: Some(cut),
        ..Mark::of(MarkKind::Ghost, target)
    })
}

/// The marks of an overlay on a page of `page` view pixels, in painting order.
pub fn marks(overlay: &Overlay, page: (f64, f64)) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (rect, look) in &overlay.fields {
        let kind = match look {
            FieldLook::Plain => MarkKind::Field,
            FieldLook::Required => MarkKind::FieldRequired,
            FieldLook::Focused => MarkKind::FieldFocused,
        };
        marks.push(Mark::of(kind, *rect));
    }
    for rect in &overlay.text {
        marks.push(Mark::of(MarkKind::TextSelection, *rect));
    }
    for (current, rect) in &overlay.finds {
        let kind = if *current {
            MarkKind::FindCurrent
        } else {
            MarkKind::Find
        };
        marks.push(Mark::of(kind, *rect));
    }
    if let Some(rect) = overlay.hover {
        marks.push(Mark::of(MarkKind::Hover, rect));
    }
    if let Some((from, to)) = overlay.dragged {
        marks.extend(ghost(from, to, page));
    }
    // the picture holds the whole selection, so it is drawn once, over the box round it all
    let moving = overlay
        .many
        .iter()
        .filter_map(|shown| Some((shown.ghost_from?, shown.rect)))
        .reduce(|(from, to), (f, t)| (union(from, f), union(to, t)));
    if let Some((from, to)) = moving {
        marks.extend(ghost(from, to, page));
    }
    for shown in &overlay.many {
        marks.push(Mark::of(MarkKind::Many, shown.rect));
    }
    if let Some(all) = overlay.all {
        marks.push(Mark::of(MarkKind::All, all));
    }
    if let Some(single) = &overlay.single {
        if let Some((object, resized)) = single.ghost {
            marks.extend(ghost(object, resized, page));
        }
        marks.push(Mark::of(MarkKind::Single, single.rect));
        for place in &single.handles {
            let square = Rect {
                left: place.x - HANDLE,
                top: place.y - HANDLE,
                right: place.x + HANDLE,
                bottom: place.y + HANDLE,
            };
            marks.push(Mark::of(MarkKind::Handle, square));
        }
    }
    if let Some((start, to, tool)) = overlay.drawing {
        if tool == Tool::Line {
            marks.push(Mark {
                line: Some((start, to)),
                ..Mark::of(MarkKind::DrawLine, Rect::from_corners(start, to))
            });
        } else {
            marks.push(Mark::of(MarkKind::DrawRect, Rect::from_corners(start, to)));
        }
    }
    if let Some(band) = overlay.band {
        marks.push(Mark::of(MarkKind::Band, band));
    }
    marks
}
