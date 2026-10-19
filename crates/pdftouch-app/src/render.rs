//! The renderer the document layer talks to.
//!
//! `pdfium.dll` is loaded once for the whole program — PDFium keeps global state and
//! binding it twice is an error — and that one library is held for as long as the program
//! runs, which is what lets a document hold a [`pdftouch_pdfium::PdfiumViewer`] borrowed
//! from it for `'static`.
//!
//! Without the library the program still opens files: [`Render::Blind`] answers the
//! document layer's two questions without drawing anything, so every page is shown as
//! unreadable rather than the window refusing to start. `Derle.bat` warns when the DLL is
//! missing, and the About window says so too.

use std::sync::OnceLock;

use pdftouch_doc::Viewer;
use pdftouch_pdf::PdfFile;
use pdftouch_pdfium::{Pdfium, PdfiumViewer, load_library};

/// The library, bound once for the whole program.
///
/// `None` means `pdfium.dll` was not found; the reason is kept in [`library_error`].
pub fn library() -> Option<&'static Pdfium> {
    static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| load_library().map_err(|error| error.to_string()))
        .as_ref()
        .ok()
}

/// Why `pdfium.dll` could not be loaded, when it could not.
pub fn library_error() -> Option<String> {
    match library() {
        Some(_) => None,
        None => Some(
            "pdfium.dll was not found next to the program or in vendor/: pages cannot be shown."
                .to_owned(),
        ),
    }
}

/// What a document is shown with.
///
/// One type rather than a generic document: whether the library is there is decided once,
/// at startup, and the window holds the same kind of document either way.
pub enum Render {
    /// PDFium, the real thing.
    Pdfium(Box<PdfiumViewer<'static>>),
    /// No library: the document layer is answered, nothing is drawn.
    Blind,
}

impl Render {
    /// A renderer for a file's bytes: PDFium when the library is there.
    pub fn of(data: &[u8]) -> Self {
        match library() {
            Some(pdfium) => Self::Pdfium(Box::new(PdfiumViewer::open(pdfium, data, ""))),
            None => Self::Blind,
        }
    }

    /// The viewer behind it, when there is one.
    pub fn pdfium(&mut self) -> Option<&mut PdfiumViewer<'static>> {
        match self {
            Self::Pdfium(viewer) => Some(viewer),
            Self::Blind => None,
        }
    }
}

impl Viewer for Render {
    fn page_changed(&mut self, page: usize, file: &PdfFile) -> bool {
        match self {
            Self::Pdfium(viewer) => viewer.page_changed(page, file),
            Self::Blind => true,
        }
    }

    fn file_changed(&mut self, file: &PdfFile) {
        if let Self::Pdfium(viewer) = self {
            viewer.file_changed(file);
        }
    }
}
