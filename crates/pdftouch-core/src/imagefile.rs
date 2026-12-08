//! What a JPEG file says about itself, and how an image that is stored turned is placed.
//!
//! A JPEG goes into a PDF as it is (`DCTDecode`), so nothing here decodes pixels: the header
//! is read for the size, the colour components, the resolution and the EXIF orientation.
//! A phone photo is stored sideways with an orientation tag; the Python original turns the
//! pixels, this program cannot (it has no JPEG decoder), so it turns the *placement*
//! instead: [`oriented`] gives the matrix that draws the stored image the way it is meant
//! to be seen.
//!
//! The input is a file somebody chose, so it is not trusted: every read is bounded and a
//! damaged header is an error, never a panic.

use std::fmt;

use crate::insert::{Placement, Point};

/// Why a file cannot be used as an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes do not start like the format they should.
    NotThisFormat(&'static str),
    /// The header ends too soon or says something impossible.
    Damaged(&'static str),
    /// A kind of file this program cannot put in a PDF yet; the text says which.
    Unsupported(&'static str),
    /// The picture is larger than the program is willing to hold.
    TooLarge,
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotThisFormat(what) => write!(f, "This is not {what}."),
            Self::Damaged(what) => write!(f, "The image file is damaged: {what}."),
            Self::Unsupported(what) => write!(f, "Not supported yet: {what}."),
            Self::TooLarge => f.write_str("The image is too large."),
        }
    }
}

impl std::error::Error for ImageError {}

/// The longest side an image may have, in pixels.
pub const MAX_SIDE: u32 = 30_000;

/// How an image is stored relative to how it is meant to be seen: the EXIF orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Seen as stored (1).
    #[default]
    Normal,
    /// Stored mirrored left to right (2).
    MirrorH,
    /// Stored upside down (3).
    Rotate180,
    /// Stored mirrored top to bottom (4).
    MirrorV,
    /// Stored mirrored along the main diagonal (5).
    Transpose,
    /// Stored a quarter turn counterclockwise of how it is seen (6).
    Rotate90Cw,
    /// Stored mirrored along the other diagonal (7).
    Transverse,
    /// Stored a quarter turn clockwise of how it is seen (8).
    Rotate90Ccw,
}

impl Orientation {
    /// The orientation an EXIF tag value stands for; anything out of range is "as stored".
    pub fn from_exif(value: u16) -> Self {
        match value {
            2 => Self::MirrorH,
            3 => Self::Rotate180,
            4 => Self::MirrorV,
            5 => Self::Transpose,
            6 => Self::Rotate90Cw,
            7 => Self::Transverse,
            8 => Self::Rotate90Ccw,
            _ => Self::Normal,
        }
    }

    /// Whether the seen picture's width is the stored picture's height.
    pub fn swaps_sides(self) -> bool {
        matches!(
            self,
            Self::Transpose | Self::Rotate90Cw | Self::Transverse | Self::Rotate90Ccw
        )
    }
}

/// What a JPEG's header says.
#[derive(Debug, Clone, PartialEq)]
pub struct JpegInfo {
    /// Width in pixels, as stored.
    pub width: u32,
    /// Height in pixels, as stored.
    pub height: u32,
    /// 1 (grey), 3 (colour) or 4 (CMYK).
    pub components: u8,
    /// Bits per sample.
    pub precision: u8,
    /// Whether the file is progressive.
    pub progressive: bool,
    /// Pixels to the inch, when the file says so.
    pub dpi: Option<(f64, f64)>,
    /// How the picture is turned.
    pub orientation: Orientation,
}

/// The bytes at `at`, or an error that the header ends too soon.
fn bytes(data: &[u8], at: usize, len: usize) -> Result<&[u8], ImageError> {
    at.checked_add(len)
        .and_then(|end| data.get(at..end))
        .ok_or(ImageError::Damaged("the header ends too soon"))
}

fn be16(data: &[u8], at: usize) -> Result<u16, ImageError> {
    let &[a, b] = bytes(data, at, 2)? else {
        return Err(ImageError::Damaged("the header ends too soon"));
    };
    Ok(u16::from_be_bytes([a, b]))
}

/// Read a JPEG's header. Stops at the start of the scan; pixels are not touched.
pub fn parse_jpeg(data: &[u8]) -> Result<JpegInfo, ImageError> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) {
        return Err(ImageError::NotThisFormat("a JPEG file"));
    }
    let mut info: Option<(u32, u32, u8, u8, bool)> = None;
    let mut dpi = None;
    let mut exif_dpi = None;
    let mut orientation = Orientation::Normal;
    let mut at = 2;
    loop {
        // a marker is 0xFF and a code, with any number of 0xFF fill bytes before the code
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let Some([0xFF, code]) = data.get(at..at + 2) else {
            return Err(ImageError::Damaged("no start of frame"));
        };
        let code = *code;
        at += 2;
        match code {
            // markers without a length: padding, restart markers, TEM
            0x00 | 0x01 | 0xD0..=0xD7 | 0xD8 => continue,
            0xD9 | 0xDA => break, // end of image, start of scan
            _ => {}
        }
        let length = usize::from(be16(data, at)?);
        if length < 2 {
            return Err(ImageError::Damaged("a segment is shorter than itself"));
        }
        let body = bytes(data, at + 2, length - 2)?;
        match code {
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                let (Some(&precision), Some(&components)) = (body.get(5), body.first()) else {
                    return Err(ImageError::Damaged("the frame header is short"));
                };
                if !matches!(code, 0xC0..=0xC2) {
                    return Err(ImageError::Unsupported(
                        "this kind of JPEG (lossless or arithmetic coding)",
                    ));
                }
                let height = u32::from(be16(body, 1)?);
                let width = u32::from(be16(body, 3)?);
                info = Some((width, height, precision, components, code == 0xC2));
            }
            0xE0 if body.starts_with(b"JFIF\0") && body.len() >= 12 => {
                let (x, y) = (f64::from(be16(body, 8)?), f64::from(be16(body, 10)?));
                dpi = match body.get(7).copied() {
                    Some(1) => Some((x, y)),
                    Some(2) => Some((x * 2.54, y * 2.54)),
                    _ => None, // only the shape of a pixel
                };
            }
            0xE1 if body.starts_with(b"Exif\0\0") => {
                let (turned, resolution) = parse_exif(body.get(6..).unwrap_or_default());
                if let Some(turned) = turned {
                    orientation = turned;
                }
                exif_dpi = resolution;
            }
            _ => {}
        }
        at += length;
    }
    let (width, height, components, precision, progressive) =
        info.ok_or(ImageError::Damaged("no start of frame"))?;
    if width == 0 || height == 0 {
        return Err(ImageError::Damaged("the picture has no size"));
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(ImageError::TooLarge);
    }
    Ok(JpegInfo {
        width,
        height,
        components,
        precision,
        progressive,
        dpi: dpi.or(exif_dpi),
        orientation,
    })
}

/// The orientation and the resolution an EXIF block (a TIFF header and its first directory)
/// holds, whichever of them it holds.
fn parse_exif(tiff: &[u8]) -> (Option<Orientation>, Option<(f64, f64)>) {
    let Some(order) = tiff.get(..2) else {
        return (None, None);
    };
    let little = match order {
        b"II" => true,
        b"MM" => false,
        _ => return (None, None),
    };
    let u16_at = |at: usize| -> Option<u16> {
        let two: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(two)
        } else {
            u16::from_be_bytes(two)
        })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let array: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(array)
        } else {
            u32::from_be_bytes(array)
        })
    };
    let rational = |at: usize| -> Option<f64> {
        let (number, divisor) = (u32_at(at)?, u32_at(at + 4)?);
        (divisor != 0).then(|| f64::from(number) / f64::from(divisor))
    };
    let Some(directory) = u32_at(4).and_then(|offset| usize::try_from(offset).ok()) else {
        return (None, None);
    };
    let count = u16_at(directory).unwrap_or(0);
    let (mut turned, mut x, mut y, mut unit) = (None, None, None, 2_u16);
    for entry in 0..usize::from(count.min(256)) {
        let at = directory + 2 + 12 * entry;
        let (Some(tag), Some(kind)) = (u16_at(at), u16_at(at + 2)) else {
            break;
        };
        match (tag, kind) {
            (0x0112, 3) => turned = u16_at(at + 8).map(Orientation::from_exif),
            (0x011A, 5) => x = u32_at(at + 8).and_then(|o| rational(usize::try_from(o).ok()?)),
            (0x011B, 5) => y = u32_at(at + 8).and_then(|o| rational(usize::try_from(o).ok()?)),
            (0x0128, 3) => unit = u16_at(at + 8).unwrap_or(2),
            _ => {}
        }
    }
    let scale = if unit == 3 { 2.54 } else { 1.0 };
    let resolution = match (x, y) {
        (Some(x), Some(y)) if unit == 2 || unit == 3 => Some((x * scale, y * scale)),
        _ => None,
    };
    (turned, resolution)
}

/// Where and how large the *stored* picture is drawn so that it is *seen* the right way up.
///
/// `seen` places the picture as it is meant to be seen, `width` by `height` points; the
/// answer is the placement and the width and height to give the stored image, which
/// [`crate::insert::add_image`] draws with its bottom-left corner and two axes.
pub fn oriented(
    seen: &Placement,
    orientation: Orientation,
    width: f64,
    height: f64,
) -> (Placement, f64, f64) {
    let (r, u) = (seen.right, seen.up);
    let neg = |p: Point| Point::new(-p.x, -p.y);
    let at = |along_r: f64, along_u: f64| {
        Point::new(
            seen.origin.x + r.x * along_r + u.x * along_u,
            seen.origin.y + r.y * along_r + u.y * along_u,
        )
    };
    // the direction the stored x and y axes take, where the stored corner lands, and the
    // stored picture's own width and height
    let (x_axis, y_axis, origin, stored_w, stored_h) = match orientation {
        Orientation::Normal => (r, u, at(0.0, 0.0), width, height),
        Orientation::MirrorH => (neg(r), u, at(width, 0.0), width, height),
        Orientation::Rotate180 => (neg(r), neg(u), at(width, height), width, height),
        Orientation::MirrorV => (r, neg(u), at(0.0, height), width, height),
        Orientation::Transpose => (neg(u), neg(r), at(width, height), height, width),
        Orientation::Rotate90Cw => (neg(u), r, at(0.0, height), height, width),
        Orientation::Transverse => (u, r, at(0.0, 0.0), height, width),
        Orientation::Rotate90Ccw => (u, neg(r), at(width, 0.0), height, width),
    };
    (
        Placement {
            origin,
            right: x_axis,
            up: y_axis,
        },
        stored_w,
        stored_h,
    )
}
