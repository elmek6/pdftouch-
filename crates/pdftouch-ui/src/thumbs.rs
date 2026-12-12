//! The page thumbnails' arithmetic: how large a page is drawn in its cell, which cells are
//! in view, and where to scroll to bring a page into view. No window here.

use std::ops::Range;

/// The longest side of a thumbnail, in pixels.
pub const SIZE: f64 = 96.0;

/// The room around a thumbnail: left and right, and below it for the page number.
pub const CELL_PAD: f32 = 8.0;

/// The height of the page number's line.
pub const LABEL: f32 = 16.0;

/// How a page is drawn in its cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// The thumbnail's width in pixels.
    pub width: usize,
    /// The thumbnail's height in pixels.
    pub height: usize,
    /// Pixels per point.
    pub scale: f64,
}

/// The size a page of `width` x `height` points is drawn at: the longest side is [`SIZE`].
///
/// A side is never less than one pixel, and a page without a size is a square.
pub fn fit(width: f64, height: f64) -> Fit {
    let (width, height) = if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0
    {
        (width, height)
    } else {
        (1.0, 1.0)
    };
    let scale = SIZE / width.max(height).max(1.0);
    // halves go to the even neighbour, as Python's `round` does (tools/karsilastir_serit.py)
    let side = |points: f64| ((points * scale).round_ties_even() as usize).max(1);
    Fit {
        width: side(width),
        height: side(height),
        scale,
    }
}

/// The height of one cell: the thumbnail, its number and the room around them.
pub fn row_height() -> f32 {
    SIZE as f32 + LABEL + CELL_PAD
}

/// The cells that show in a view `height` tall scrolled `offset` down, counted from zero.
///
/// A cell that shows only in part counts. The range never reaches past `count`.
pub fn visible_rows(count: usize, row: f32, offset: f32, height: f32) -> Range<usize> {
    if count == 0 || row <= 0.0 || height <= 0.0 {
        return 0..0;
    }
    let first = (offset.max(0.0) / row).floor() as usize;
    let last = ((offset.max(0.0) + height) / row).ceil() as usize;
    first.min(count)..last.min(count)
}

/// Where to scroll so that `page` shows in full, or `None` when it does already.
pub fn offset_to_show(page: usize, row: f32, offset: f32, height: f32) -> Option<f32> {
    let top = page as f32 * row;
    let bottom = top + row;
    if top < offset {
        Some(top)
    } else if bottom > offset + height {
        Some((bottom - height).max(0.0))
    } else {
        None
    }
}
