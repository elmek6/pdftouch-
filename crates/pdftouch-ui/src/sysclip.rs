//! The Windows clipboard, as far as this program uses it.
//!
//! Objects travel as a small PDF under a format named like the Python original names it
//! (`application/x-pdftouch-objects`), so the two programs can paste each other's copies,
//! next to a token that says which copy it is and, when the objects hold text, plain text
//! for other programs. The rest of the program talks to [`SystemClipboard`], which a test
//! replaces with a [`MemoryClipboard`]: no test ever touches the real clipboard.
//!
//! What is on the clipboard is not trusted. A format larger than [`MAX_BYTES`] is ignored.

use std::num::NonZeroU32;
use std::path::PathBuf;

use clipboard_win::options::NoClear;
use clipboard_win::{Clipboard, raw};

/// The format the objects themselves are put in, a small PDF file.
pub const OBJECTS_FORMAT: &str = "application/x-pdftouch-objects";
/// The format that says which copy the objects are.
pub const TOKEN_FORMAT: &str = "application/x-pdftouch-token";

/// The largest piece of the clipboard that is read, in bytes.
pub const MAX_BYTES: usize = 256 * 1024 * 1024;

/// How often opening the clipboard is tried before it counts as busy.
const ATTEMPTS: usize = 10;

/// The Unicode text format of Windows (`CF_UNICODETEXT`).
const UNICODE_TEXT: u32 = 13;
/// The packed bitmap format of Windows (`CF_DIB`).
const DIB: u32 = 8;
/// The list of files copied in Explorer (`CF_HDROP`).
const FILE_LIST: u32 = 15;
/// The picture files the clipboard may point at.
const IMAGE_EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];

/// Pixels laid over white: red, green and blue of every pixel, `width * height * 3` bytes.
/// A packed bitmap on the clipboard has no transparency programs agree on.
pub fn flatten_over_white(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0.iter() {
        let alpha = u32::from(pixel[3]);
        for &channel in &pixel[..3] {
            let mixed = (u32::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255;
            out.push(u8::try_from(mixed).unwrap_or(255));
        }
    }
    out
}

/// A packed bitmap (`CF_DIB`: header and 24-bit pixels, bottom row first, rows padded to four
/// bytes) from tightly packed red-green-blue rows. `None` when the sizes do not fit the data.
pub fn dib_of_rgb(width: usize, height: usize, rgb: &[u8]) -> Option<Vec<u8>> {
    let row = width.checked_mul(3)?;
    if width == 0 || height == 0 || rgb.len() != row.checked_mul(height)? {
        return None;
    }
    let padded = row.checked_add(3)? / 4 * 4;
    let size = padded.checked_mul(height)?;
    let mut out = Vec::with_capacity(size.checked_add(40)?);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&i32::try_from(width).ok()?.to_le_bytes());
    out.extend_from_slice(&i32::try_from(height).ok()?.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&u32::try_from(size).ok()?.to_le_bytes());
    out.extend_from_slice(&[0; 16]); // resolution and palette: none
    for line in rgb.chunks_exact(row).rev() {
        for pixel in line.as_chunks::<3>().0.iter() {
            out.extend(pixel.iter().rev());
        }
        out.resize(out.len() + (padded - row), 0);
    }
    Some(out)
}

/// A picture on the clipboard, in whichever form it was put there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipImage {
    /// A PNG file's bytes (the `PNG` format browsers and screenshot tools provide).
    Png(Vec<u8>),
    /// A packed bitmap (`CF_DIB`), which every program that copies a picture provides.
    Dib(Vec<u8>),
    /// An image file copied in Explorer.
    File(PathBuf),
}

/// What the program does with the system clipboard.
pub trait SystemClipboard {
    /// Replace the clipboard with copied objects (and the text they hold and the picture of a
    /// single image object as a packed bitmap, if any).
    fn put_objects(
        &mut self,
        objects: &[u8],
        token: &str,
        text: Option<&str>,
        picture: Option<&[u8]>,
    ) -> Result<(), String>;

    /// Replace the clipboard with a picture alone, a packed bitmap (see [`dib_of_rgb`]).
    fn put_picture(&mut self, dib: &[u8]) -> Result<(), String>;

    /// Replace the clipboard with plain text alone (text selected in View mode).
    fn put_text(&mut self, text: &str) -> Result<(), String>;

    /// The copied objects on the clipboard and the token of the copy, if there are any.
    fn objects(&mut self) -> Option<(Vec<u8>, String)>;

    /// The plain text on the clipboard, if there is any.
    fn text(&mut self) -> Option<String>;

    /// A picture on the clipboard, if there is one (a PNG, a bitmap or an image file).
    fn image(&mut self) -> Option<ClipImage>;

    /// Whether there may be a picture on the clipboard. Cheap: it opens nothing.
    fn has_image(&mut self) -> bool;

    /// Whether there is anything this program could paste. Cheap: it opens nothing.
    fn can_paste(&mut self) -> bool;
}

/// The real thing.
pub struct WindowsClipboard {
    objects: Option<NonZeroU32>,
    token: Option<NonZeroU32>,
    png: Option<NonZeroU32>,
}

impl WindowsClipboard {
    /// Register the program's two formats.
    pub fn new() -> Self {
        Self {
            objects: raw::register_format(OBJECTS_FORMAT),
            token: raw::register_format(TOKEN_FORMAT),
            png: raw::register_format("PNG"),
        }
    }
}

impl Default for WindowsClipboard {
    fn default() -> Self {
        Self::new()
    }
}

/// Put plain text on the Windows clipboard (replacing what was there).
pub fn put_plain_text(text: &str) -> Result<(), String> {
    let _open = Clipboard::new_attempts(ATTEMPTS)
        .map_err(|_| "The clipboard is in use by another program.".to_owned())?;
    let failed = |error: clipboard_win::ErrorCode| format!("The clipboard refused it: {error}");
    raw::empty().map_err(failed)?;
    raw::set_string_with(text, NoClear).map_err(failed)
}

/// A format's bytes, if the clipboard is open, holds the format and it is not too large.
fn read(format: Option<NonZeroU32>) -> Option<Vec<u8>> {
    let format = format?.get();
    if raw::size(format)?.get() > MAX_BYTES {
        return None;
    }
    let mut out = Vec::new();
    raw::get_vec(format, &mut out).ok()?;
    Some(out)
}

impl SystemClipboard for WindowsClipboard {
    fn put_objects(
        &mut self,
        objects: &[u8],
        token: &str,
        text: Option<&str>,
        picture: Option<&[u8]>,
    ) -> Result<(), String> {
        let (Some(objects_format), Some(token_format)) = (self.objects, self.token) else {
            return Err("Windows would not register the clipboard format.".to_owned());
        };
        let _open = Clipboard::new_attempts(ATTEMPTS)
            .map_err(|_| "The clipboard is in use by another program.".to_owned())?;
        let failed = |error: clipboard_win::ErrorCode| format!("The clipboard refused it: {error}");
        raw::empty().map_err(failed)?;
        raw::set_without_clear(objects_format.get(), objects).map_err(failed)?;
        raw::set_without_clear(token_format.get(), token.as_bytes()).map_err(failed)?;
        if let Some(text) = text {
            raw::set_string_with(text, NoClear).map_err(failed)?;
        }
        if let Some(dib) = picture {
            raw::set_without_clear(DIB, dib).map_err(failed)?;
        }
        Ok(())
    }

    fn put_picture(&mut self, dib: &[u8]) -> Result<(), String> {
        let _open = Clipboard::new_attempts(ATTEMPTS)
            .map_err(|_| "The clipboard is in use by another program.".to_owned())?;
        let failed = |error: clipboard_win::ErrorCode| format!("The clipboard refused it: {error}");
        raw::empty().map_err(failed)?;
        raw::set_without_clear(DIB, dib).map_err(failed)
    }

    fn put_text(&mut self, text: &str) -> Result<(), String> {
        put_plain_text(text)
    }

    fn objects(&mut self) -> Option<(Vec<u8>, String)> {
        let format = self.objects?.get();
        if !raw::is_format_avail(format) {
            return None;
        }
        let _open = Clipboard::new_attempts(ATTEMPTS).ok()?;
        let objects = read(self.objects)?;
        let token = read(self.token)
            .map(|token| String::from_utf8_lossy(&token).into_owned())
            .unwrap_or_default();
        Some((objects, token))
    }

    fn text(&mut self) -> Option<String> {
        if !raw::is_format_avail(UNICODE_TEXT) {
            return None;
        }
        let _open = Clipboard::new_attempts(ATTEMPTS).ok()?;
        let mut bytes = Vec::new();
        raw::get_string(&mut bytes).ok()?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let text = text.trim_end_matches('\0').replace("\r\n", "\n");
        (!text.is_empty()).then_some(text)
    }

    fn image(&mut self) -> Option<ClipImage> {
        if !self.has_image() {
            return None;
        }
        let _open = Clipboard::new_attempts(ATTEMPTS).ok()?;
        if let Some(format) = self.png
            && raw::is_format_avail(format.get())
            && let Some(bytes) = read(Some(format))
        {
            return Some(ClipImage::Png(bytes));
        }
        if raw::is_format_avail(DIB)
            && let Some(bytes) = read(NonZeroU32::new(DIB))
        {
            return Some(ClipImage::Dib(bytes));
        }
        if raw::is_format_avail(FILE_LIST) {
            let mut files = Vec::new();
            raw::get_file_list_path(&mut files).ok()?;
            return files
                .into_iter()
                .find(|path| {
                    path.extension().is_some_and(|extension| {
                        IMAGE_EXTENSIONS
                            .iter()
                            .any(|wanted| extension.eq_ignore_ascii_case(wanted))
                    })
                })
                .map(ClipImage::File);
        }
        None
    }

    fn has_image(&mut self) -> bool {
        self.png
            .is_some_and(|format| raw::is_format_avail(format.get()))
            || raw::is_format_avail(DIB)
            || raw::is_format_avail(FILE_LIST)
    }

    fn can_paste(&mut self) -> bool {
        self.objects
            .is_some_and(|format| raw::is_format_avail(format.get()))
            || raw::is_format_avail(UNICODE_TEXT)
            || self.has_image()
    }
}

/// A clipboard that lives in memory, for tests.
#[derive(Debug, Default, Clone)]
pub struct MemoryClipboard {
    /// The objects and their token.
    pub objects: Option<(Vec<u8>, String)>,
    /// The text.
    pub text: Option<String>,
    /// A picture.
    pub image: Option<ClipImage>,
}

impl SystemClipboard for MemoryClipboard {
    fn put_objects(
        &mut self,
        objects: &[u8],
        token: &str,
        text: Option<&str>,
        picture: Option<&[u8]>,
    ) -> Result<(), String> {
        self.objects = Some((objects.to_vec(), token.to_owned()));
        self.text = text.map(str::to_owned);
        self.image = picture.map(|dib| ClipImage::Dib(dib.to_vec()));
        Ok(())
    }

    fn put_picture(&mut self, dib: &[u8]) -> Result<(), String> {
        *self = Self {
            image: Some(ClipImage::Dib(dib.to_vec())),
            ..Self::default()
        };
        Ok(())
    }

    fn put_text(&mut self, text: &str) -> Result<(), String> {
        *self = Self {
            text: Some(text.to_owned()),
            ..Self::default()
        };
        Ok(())
    }

    fn objects(&mut self) -> Option<(Vec<u8>, String)> {
        self.objects.clone()
    }

    fn text(&mut self) -> Option<String> {
        self.text.clone().filter(|text| !text.is_empty())
    }

    fn image(&mut self) -> Option<ClipImage> {
        self.image.clone()
    }

    fn has_image(&mut self) -> bool {
        self.image.is_some()
    }

    fn can_paste(&mut self) -> bool {
        self.objects.is_some() || self.text().is_some() || self.image.is_some()
    }
}
