//! `Windows.Media.Ocr` through the `windows` crate.
//!
//! The work runs on a thread of its own: WinRT wants an initialised apartment, and the
//! caller's thread (the window's) is not one this code may block in.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::{OcrEngine, OcrLine as WinLine, OcrWord as WinWord};
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

use crate::{OcrError, OcrLine, OcrWord, Rect};

fn engine_error(error: &windows::core::Error) -> OcrError {
    OcrError::Engine(error.message())
}

/// Read a BGRA picture of `width` x `height` pixels.
pub fn recognize(bgra: &[u8], width: usize, height: usize) -> Result<Vec<OcrLine>, OcrError> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| on_thread(bgra, width, height))
            .join()
            .unwrap_or_else(|_| Err(OcrError::Engine("the engine's thread stopped".to_owned())))
    })
}

fn on_thread(bgra: &[u8], width: usize, height: usize) -> Result<Vec<OcrLine>, OcrError> {
    // SAFETY: RoInitialize has no pointer arguments; it is paired with the RoUninitialize
    // below when it succeeded, on this same thread.
    let initialised = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let result = read(bgra, width, height);
    if initialised {
        // SAFETY: balances the successful RoInitialize above, on the same thread.
        unsafe { RoUninitialize() };
    }
    result
}

fn engine() -> Result<OcrEngine, OcrError> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    let languages = OcrEngine::AvailableRecognizerLanguages().map_err(|e| engine_error(&e))?;
    for language in languages {
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
            return Ok(engine);
        }
    }
    Err(OcrError::NoLanguage)
}

fn read(bgra: &[u8], width: usize, height: usize) -> Result<Vec<OcrLine>, OcrError> {
    let engine = engine()?;
    let limit = OcrEngine::MaxImageDimension().map_err(|e| engine_error(&e))?;
    let limit = usize::try_from(limit).unwrap_or(crate::MAX_DIMENSION);
    if width > limit || height > limit {
        return Err(OcrError::TooLarge {
            width,
            height,
            limit,
        });
    }
    let (w, h) = (
        i32::try_from(width).map_err(|_| OcrError::BadPicture("too wide".to_owned()))?,
        i32::try_from(height).map_err(|_| OcrError::BadPicture("too high".to_owned()))?,
    );
    let writer = DataWriter::new().map_err(|e| engine_error(&e))?;
    writer.WriteBytes(bgra).map_err(|e| engine_error(&e))?;
    let buffer = writer.DetachBuffer().map_err(|e| engine_error(&e))?;
    let bitmap =
        SoftwareBitmap::Create(BitmapPixelFormat::Bgra8, w, h).map_err(|e| engine_error(&e))?;
    bitmap
        .CopyFromBuffer(&buffer)
        .map_err(|e| engine_error(&e))?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|operation| operation.join())
        .map_err(|e| engine_error(&e))?;
    let lines = result.Lines().map_err(|e| engine_error(&e))?;
    Ok(lines_of(lines))
}

fn lines_of(lines: impl IntoIterator<Item = WinLine>) -> Vec<OcrLine> {
    let mut out = Vec::new();
    for line in lines {
        let words: Vec<OcrWord> = line
            .Words()
            .map(|words| words.into_iter().filter_map(word_of).collect())
            .unwrap_or_default();
        let Some(rect) = Rect::around(words.iter().map(|word| word.rect)) else {
            continue;
        };
        let text = line.Text().map(|t| t.to_string()).unwrap_or_default();
        out.push(OcrLine { text, words, rect });
    }
    out
}

fn word_of(word: WinWord) -> Option<OcrWord> {
    let rect = word.BoundingRect().ok()?;
    Some(OcrWord {
        text: word.Text().ok()?.to_string(),
        rect: Rect {
            x: f64::from(rect.X),
            y: f64::from(rect.Y),
            width: f64::from(rect.Width),
            height: f64::from(rect.Height),
        },
    })
}
