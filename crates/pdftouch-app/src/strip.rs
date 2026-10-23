//! Continuous scrolling's arithmetic: all pages of a document one under the other, which of
//! them are in view, which keep their bitmap, and how a place survives a zoom. No window here.
//!
//! The model is the one the viewers that do this well share (pdf.js, the Python `PageStrip`):
//! every page has a known height from the start, so the whole strip has a stable length;
//! only the pages near the view are drawn, the others wait as empty places.

use std::ops::Range;

/// Pages within this many view heights of the view keep their bitmap.
pub const KEEP: f64 = 1.5;

/// A page in view and how much of it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visible {
    /// The page's index.
    pub page: usize,
    /// The height of its part in view, in pixels.
    pub height: f64,
}

/// A place in the document: a page and how far down it (0 is its top, 1 its bottom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// The page's index.
    pub page: usize,
    /// How far down the page, from 0 to 1.
    pub fraction: f64,
}

/// The pages of a document laid one under the other.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strip {
    tops: Vec<f64>,
    heights: Vec<f64>,
}

impl Strip {
    /// A strip of pages with these heights (pixels), `gap` apart. A height that is not a
    /// number or is negative counts as nothing; so does a gap like that.
    pub fn new(heights: &[f64], gap: f64) -> Self {
        let clean = |value: f64| {
            if value.is_finite() && value > 0.0 {
                value
            } else {
                0.0
            }
        };
        let gap = clean(gap);
        let mut tops = Vec::with_capacity(heights.len());
        let mut kept = Vec::with_capacity(heights.len());
        let mut next = 0.0;
        for &height in heights {
            let height = clean(height);
            tops.push(next);
            kept.push(height);
            next += height + gap;
        }
        Self {
            tops,
            heights: kept,
        }
    }

    /// How many pages.
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    /// Whether there are no pages.
    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// The strip's whole length, from the top of the first page to the bottom of the last.
    pub fn total(&self) -> f64 {
        match (self.tops.last(), self.heights.last()) {
            (Some(top), Some(height)) => top + height,
            _ => 0.0,
        }
    }

    /// Where a page starts.
    pub fn top(&self, page: usize) -> Option<f64> {
        self.tops.get(page).copied()
    }

    /// How tall a page is.
    pub fn height(&self, page: usize) -> Option<f64> {
        self.heights.get(page).copied()
    }

    /// The pages in a view `view` tall whose top is `scroll` down the strip, with how much of
    /// each is in view. Pages are in order.
    pub fn visible(&self, scroll: f64, view: f64) -> Vec<Visible> {
        let (scroll, bottom) = (scroll, scroll + view);
        let mut seen = Vec::new();
        for (page, (&top, &height)) in self.tops.iter().zip(&self.heights).enumerate() {
            if top >= bottom {
                break;
            }
            let part = bottom.min(top + height) - scroll.max(top);
            if part > 0.0 {
                seen.push(Visible { page, height: part });
            }
        }
        seen
    }

    /// The page with most of itself in view; the lower index when two are equal.
    pub fn most_visible(&self, scroll: f64, view: f64) -> Option<usize> {
        let mut best: Option<Visible> = None;
        for seen in self.visible(scroll, view) {
            if best.is_none_or(|kept| seen.height > kept.height) {
                best = Some(seen);
            }
        }
        best.map(|seen| seen.page)
    }

    /// The pages that keep their bitmap: those in view and those within [`KEEP`] view heights
    /// of it. The rest let theirs go.
    pub fn keep(&self, scroll: f64, view: f64) -> Range<usize> {
        let top = scroll - KEEP * view;
        let bottom = scroll + view + KEEP * view;
        let first = self
            .tops
            .iter()
            .zip(&self.heights)
            .position(|(&page_top, &height)| page_top + height >= top)
            .unwrap_or(self.len());
        let end = self
            .tops
            .iter()
            .position(|&page_top| page_top > bottom)
            .unwrap_or(self.len());
        first..end.max(first)
    }

    /// The place at the top of the view: what to keep across a zoom.
    pub fn place(&self, scroll: f64) -> Option<Place> {
        let page = self
            .tops
            .iter()
            .zip(&self.heights)
            .position(|(&top, &height)| top + height > scroll)
            .or_else(|| self.len().checked_sub(1))?;
        let (top, height) = (self.top(page)?, self.height(page)?);
        let fraction = if height > 0.0 {
            ((scroll - top) / height).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some(Place { page, fraction })
    }

    /// How far down the strip to scroll to have `place` at the top of the view, never above
    /// the strip's top or past the point where its last page ends at the view's bottom.
    pub fn scroll_for(&self, place: Place, view: f64) -> f64 {
        let (Some(top), Some(height)) = (self.top(place.page), self.height(place.page)) else {
            return 0.0;
        };
        let fraction = if place.fraction.is_finite() {
            place.fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let furthest = (self.total() - view.max(0.0)).max(0.0);
        (top + fraction * height).clamp(0.0, furthest)
    }
}
