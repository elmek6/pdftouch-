//! The renderer the documents are shown with: PDFium when `pdfium.dll` loads, nothing otherwise.
//!
//! Same idea as the window program's own `render.rs` (PDFium keeps global state, so the library
//! is bound once per process and held for as long as the process runs). Without the library the
//! server still opens files; rendering and searching say `unavailable`.

use std::sync::OnceLock;

use pdftouch_doc::Viewer;
use pdftouch_pdf::PdfFile;
use pdftouch_pdfium::{PageLayout, Pdfium, PdfiumViewer, fallback_layout, load_library};

/// The library, bound once for the whole process; `None` when `pdfium.dll` was not found.
pub fn library() -> Option<&'static Pdfium> {
    static PDFIUM: OnceLock<Option<Pdfium>> = OnceLock::new();
    PDFIUM.get_or_init(|| load_library().ok()).as_ref()
}

/// What a document is shown with.
pub enum Render {
    /// PDFium, the real thing.
    Pdfium(Box<PdfiumViewer<'static>>),
    /// No library: the document layer is answered, nothing is drawn.
    Blind,
}

impl Render {
    /// A renderer for a file's bytes: PDFium when the library is there.
    pub fn of(data: &[u8], password: &str) -> Self {
        match library() {
            Some(pdfium) => Self::Pdfium(Box::new(PdfiumViewer::open(pdfium, data, password))),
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

    /// What one page looks like; a page PDFium cannot read (or no PDFium) gets the layout of
    /// its page dictionary with the reason in `error`.
    pub fn layout(&mut self, page: usize, file: &PdfFile) -> PageLayout {
        match self {
            Self::Pdfium(viewer) => viewer.layout(page, file).clone(),
            Self::Blind => {
                let mut blind = fallback_layout(file, page);
                blind.error = Some("pdfium.dll is missing".to_owned());
                blind
            }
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
