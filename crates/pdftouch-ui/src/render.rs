//! The renderer the document layer talks to.
//!
//! `pdfium.dll` is loaded once for the whole program — PDFium keeps global state and
//! binding it twice is an error — and that one library is held for as long as the program
//! runs, which is what lets a document hold a [`pdftouch_pdfium::PdfiumViewer`] borrowed
//! from it for `'static`.
//!
//! Without the library the program still opens files: [`Render::Blind`] answers the
//! document layer's two questions without drawing anything, so every page is shown as
//! unreadable rather than the window refusing to start. `Tam-Derle.bat` stops when the DLL is
//! missing, and the About window says so too.
//!
//! Since M6a the type is `pdftouch-mcp`'s (the window lends its documents to the MCP tools in
//! live mode, so both must hold the same kind of document, and the library is bound once).

pub use pdftouch_mcp::render::{Render, library};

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
