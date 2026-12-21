//! The PDF object model the Qt-free core was written against.
//!
//! Stage A4 deliberately stopped at two trait boundaries: [`pdftouch_core::interpreter::Resources`]
//! answers what a content stream does not say, and [`pdftouch_core::editor::PageModel`]
//! answers what only the file knows — a page's resource buckets, where an opacity state
//! lives, where edited bytes go. This crate fills both with `lopdf`, and nothing more:
//! rendering (PDFium), the undo stacks and the render cache belong to the document layer
//! above it.
//!
//! The division of labour is the one the migration was built on. A content stream is
//! edited as **bytes** by the core, byte for byte as the Python original does it; the
//! object model only ever hands those bytes over and takes them back. So `lopdf`'s own
//! number formatting never touches a content stream, and the fourth invariant — the cache
//! key is the page version — stays meaningful, because one page's edit writes into one
//! page's stream.
//!
//! ```no_run
//! use pdftouch_pdf::{PdfFile, PdfWorkspace};
//!
//! let workspace = PdfWorkspace::new();
//! let file = PdfFile::open_path(&workspace, "a.pdf")?;
//! let editor = file.editor(0)?;
//! println!("{} objects", editor.objects().len());
//! # Ok::<(), pdftouch_pdf::FileError>(())
//! ```

pub mod clip;
pub mod convert;
pub mod embed;
pub mod file;
pub mod form;
pub mod image;
pub mod page;
pub mod pages;
pub mod single;
pub mod workspace;

pub use clip::{clip_from_bytes, clip_to_bytes};
pub use embed::{embed, find_embedded};
pub use file::{FileError, PdfFile, Result};
pub use form::{FormError, FormField, FormFieldKind, FormValue, FormWidget};
pub use image::{ImageData, LoadedImage, encode_jpeg, load_dib, load_image};
pub use page::PageSurface;
pub use pages::{BlankPage, PageSetup};
pub use workspace::{PdfWorkspace, ResourceHandle};
