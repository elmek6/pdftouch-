//! Text recognition in a picture: pixels in, lines and words with their boxes out.
//!
//! The engine is the one Windows ships (`Windows.Media.Ocr`), so nothing is downloaded and
//! nothing leaves the machine. This crate knows neither PDF nor a window: [`recognize`] takes
//! a pixel buffer, [`plan`] turns the lines into places on a page for whoever has a matrix.
//! Anywhere but Windows [`recognize`] answers [`OcrError::Unsupported`].

use std::fmt;

pub mod plan;
#[cfg(windows)]
mod winocr;

/// The longest side of a picture this crate will hand to the engine, in pixels. Windows'
/// own `OcrEngine.MaxImageDimension` is 10000 and the engine is asked as well.
pub const MAX_DIMENSION: usize = 10_000;

/// A box in pixels, from the top-left corner of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

impl Rect {
    /// The smallest box that holds both.
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    /// The smallest box that holds all of them; `None` for none.
    pub fn around(rects: impl IntoIterator<Item = Self>) -> Option<Self> {
        rects.into_iter().reduce(Self::union)
    }
}

/// One recognised word.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    /// The word.
    pub text: String,
    /// Where it is, in pixels.
    pub rect: Rect,
}

/// One recognised line.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    /// The line as the engine reads it.
    pub text: String,
    /// Its words.
    pub words: Vec<OcrWord>,
    /// The box around the words, in pixels.
    pub rect: Rect,
}

/// How the bytes of a pixel buffer are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Three bytes a pixel: red, green, blue.
    Rgb,
    /// Four bytes a pixel: red, green, blue, alpha (straight, not premultiplied).
    Rgba,
}

impl PixelFormat {
    /// Bytes a pixel takes.
    pub const fn bytes(self) -> usize {
        match self {
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }
}

/// Why nothing was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrError {
    /// The picture has no pixels, or fewer than its size says.
    BadPicture(String),
    /// The picture is bigger than the engine takes.
    TooLarge {
        /// Width asked for.
        width: usize,
        /// Height asked for.
        height: usize,
        /// The longest side allowed.
        limit: usize,
    },
    /// No OCR language is installed (Settings > Time & Language > Language).
    NoLanguage,
    /// This system has no OCR engine.
    Unsupported,
    /// The engine failed.
    Engine(String),
}

impl fmt::Display for OcrError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadPicture(why) => write!(out, "The picture cannot be read: {why}."),
            Self::TooLarge {
                width,
                height,
                limit,
            } => write!(
                out,
                "The picture is {width} x {height} pixels; text recognition takes at most {limit} on a side."
            ),
            Self::NoLanguage => out.write_str(
                "No OCR language is installed. Add a language with its text recognition in Windows Settings > Time & language > Language.",
            ),
            Self::Unsupported => out.write_str("Text recognition is only available on Windows."),
            Self::Engine(why) => write!(out, "Text recognition failed: {why}."),
        }
    }
}

impl std::error::Error for OcrError {}

/// Check the buffer against its size and the limits, so that bad input never reaches the
/// engine. Returns the number of pixels.
fn check(data: &[u8], width: usize, height: usize, format: PixelFormat) -> Result<usize, OcrError> {
    if width == 0 || height == 0 {
        return Err(OcrError::BadPicture("it has no pixels".to_owned()));
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(OcrError::TooLarge {
            width,
            height,
            limit: MAX_DIMENSION,
        });
    }
    let pixels = width
        .checked_mul(height)
        .ok_or_else(|| OcrError::BadPicture("its size is absurd".to_owned()))?;
    let wanted = pixels
        .checked_mul(format.bytes())
        .ok_or_else(|| OcrError::BadPicture("its size is absurd".to_owned()))?;
    if data.len() != wanted {
        return Err(OcrError::BadPicture(format!(
            "{width} x {height} pixels need {wanted} bytes, there are {}",
            data.len()
        )));
    }
    Ok(pixels)
}

/// Opaque BGRA bytes of a buffer: the channels swapped, transparency laid over white (the
/// engine reads dark on light).
#[cfg_attr(not(windows), allow(dead_code))]
fn to_bgra(data: &[u8], pixels: usize, format: PixelFormat) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.saturating_mul(4));
    for pixel in data.chunks_exact(format.bytes()) {
        let (r, g, b) = match pixel {
            [r, g, b, ..] => (u32::from(*r), u32::from(*g), u32::from(*b)),
            _ => continue,
        };
        let (r, g, b) = match pixel.get(3) {
            Some(&alpha) if alpha != 255 => {
                let alpha = u32::from(alpha);
                let over = |c: u32| (c * alpha + 255 * (255 - alpha) + 127) / 255;
                (over(r), over(g), over(b))
            }
            _ => (r, g, b),
        };
        out.extend_from_slice(&[b as u8, g as u8, r as u8, 255]);
    }
    out
}

/// Read the text in a picture.
///
/// The language is the user's profile language when it has OCR, else the first OCR language
/// installed. An empty answer means the engine found no text.
pub fn recognize(
    data: &[u8],
    width: usize,
    height: usize,
    format: PixelFormat,
) -> Result<Vec<OcrLine>, OcrError> {
    let pixels = check(data, width, height, format)?;
    #[cfg(windows)]
    {
        winocr::recognize(&to_bgra(data, pixels, format), width, height)
    }
    #[cfg(not(windows))]
    {
        let _ = pixels;
        Err(OcrError::Unsupported)
    }
}
