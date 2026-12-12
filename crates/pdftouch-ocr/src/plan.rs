//! From recognised lines to places on a page.
//!
//! A picture sits on the page through a matrix (the PDF way: `x' = a x + c y + e`,
//! `y' = b x + d y + f` on the unit square). A line of text goes where its pixels are, as
//! big as its pixels are tall, turned the way the picture is turned.

use crate::OcrLine;

/// The picture's matrix: `[a, b, c, d, e, f]`, from the unit square to the page.
pub type PictureMatrix = [f64; 6];

/// Where one line of text goes on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine {
    /// The text.
    pub text: String,
    /// The start of its baseline, in page space.
    pub origin: (f64, f64),
    /// The page-space unit vector of the text direction.
    pub right: (f64, f64),
    /// The page-space unit vector that points up from the baseline.
    pub up: (f64, f64),
    /// The font size in points.
    pub size: f64,
}

/// The font size is this part of the line's box: a box holds ascenders and descenders.
const SIZE_OF_BOX: f64 = 0.8;
/// The baseline lies this part of the size above the bottom of the box (the descender).
const DESCENT: f64 = 0.2;
/// The smallest and the largest font size the plan asks for, in points.
const SIZES: (f64, f64) = (1.0, 300.0);

fn unit(x: f64, y: f64) -> Option<(f64, f64)> {
    let length = x.hypot(y);
    (length.is_finite() && length > 0.0).then(|| (x / length, y / length))
}

/// Place the lines of a `width` x `height` pixel picture on the page. A line that cannot be
/// placed (a broken matrix, a box with no height) is left out.
pub fn place(
    lines: &[OcrLine],
    width: usize,
    height: usize,
    matrix: PictureMatrix,
) -> Vec<PlacedLine> {
    let [a, b, c, d, e, f] = matrix;
    if width == 0 || height == 0 || ![a, b, c, d, e, f].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let (w, h) = (width as f64, height as f64);
    let (Some(right), Some(up)) = (unit(a, b), unit(c, d)) else {
        return Vec::new();
    };
    // points per pixel, along the text and across it
    let across = c.hypot(d) / h;
    let mut placed = Vec::new();
    for line in lines {
        let text = line.text.trim();
        let rect = line.rect;
        if text.is_empty()
            || ![rect.x, rect.y, rect.width, rect.height]
                .iter()
                .all(|v| v.is_finite())
            || rect.height <= 0.0
        {
            continue;
        }
        let size = (rect.height * across * SIZE_OF_BOX).clamp(SIZES.0, SIZES.1);
        // the box's bottom-left corner, up by the descender
        let u = rect.x / w;
        let v = 1.0 - (rect.y + rect.height) / h;
        let (x, y) = (a * u + c * v + e, b * u + d * v + f);
        let lift = size * DESCENT;
        placed.push(PlacedLine {
            text: text.to_owned(),
            origin: (x + up.0 * lift, y + up.1 * lift),
            right,
            up,
            size,
        });
    }
    placed
}
