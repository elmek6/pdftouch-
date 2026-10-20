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
const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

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
    /// Replace the clipboard with copied objects (and the text they hold, if any).
    fn put_objects(
        &mut self,
        objects: &[u8],
        token: &str,
        text: Option<&str>,
    ) -> Result<(), String>;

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
        Ok(())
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
    ) -> Result<(), String> {
        self.objects = Some((objects.to_vec(), token.to_owned()));
        self.text = text.map(str::to_owned);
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
