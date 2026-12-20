//! An open PDF file: its pages, an editor over one of them, and saving.
//!
//! This is the half of the Python original's `document.py` that needs no renderer. The
//! other half — the render cache, the undo stacks and the single-page overlays — is the
//! document layer on top of this, and PDFium only ever reads what a save would produce.

use std::cell::RefCell;
use std::io;
use std::path::Path;
use std::rc::Rc;

use pdftouch_core::clipboard::DocumentId;
use pdftouch_core::editor::{EditError, PageEditor};
use pdftouch_core::imagefile::ImageError;
use pdftouch_core::truetype::{TrueTypeError, TrueTypeFont};

use crate::page::PageSurface;
use crate::workspace::{PdfWorkspace, ResourceHandle, SharedDocument};

/// What can go wrong between a file on disk and a page the core can edit.
#[derive(Debug)]
pub enum FileError {
    /// The bytes are not a PDF this program can read.
    Pdf(lopdf::Error),
    /// The file could not be read or written.
    Io(io::Error),
    /// The file has no page with that index.
    NoSuchPage(usize),
    /// The page's content stream could not be read as PDF content.
    Content(EditError),
    /// The font cannot be read or its licence forbids embedding.
    Font(TrueTypeError),
    /// Every page would be gone; a document keeps at least one.
    LastPage,
    /// A document that was never saved needs a file name first.
    NoPath,
    /// A page can only be turned by a multiple of 90 degrees.
    Rotation(i64),
    /// The bytes are a PDF file but not a clip of copied objects; the text says what is wrong.
    NotAClip(&'static str),
    /// A picture file cannot be used.
    Image(ImageError),
    /// The file is password protected and no password (or a wrong one) was given.
    Locked,
    /// A form could not be filled in.
    Form(crate::form::FormError),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pdf(error) => write!(f, "the file could not be read as a PDF: {error}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::NoSuchPage(page) => write!(f, "the document has no page {}", page + 1),
            Self::Content(error) => write!(f, "{error}"),
            Self::Font(error) => write!(f, "{error}"),
            Self::LastPage => f.write_str("Cannot delete all pages; at least one must remain."),
            Self::NoPath => f.write_str("A new document needs a file name"),
            Self::Image(error) => write!(f, "{error}"),
            Self::Locked => f.write_str("The file is password protected."),
            Self::Form(error) => write!(f, "{error}"),
            Self::NotAClip(what) => write!(f, "These are not copied objects: {what}"),
            Self::Rotation(degrees) => {
                write!(
                    f,
                    "Rotation must be a multiple of 90 degrees, not {degrees}"
                )
            }
        }
    }
}

impl FileError {
    /// Whether the file is locked and asking again with a password could open it.
    pub fn needs_password(&self) -> bool {
        matches!(
            self,
            Self::Locked
                | Self::Pdf(
                    lopdf::Error::InvalidPassword
                        | lopdf::Error::Decryption(
                            lopdf::encryption::DecryptionError::IncorrectPassword
                                | lopdf::encryption::DecryptionError::MissingUserPassword
                        )
                )
        )
    }
}

impl std::error::Error for FileError {}

impl From<lopdf::Error> for FileError {
    fn from(error: lopdf::Error) -> Self {
        Self::Pdf(error)
    }
}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<TrueTypeError> for FileError {
    fn from(error: TrueTypeError) -> Self {
        Self::Font(error)
    }
}

impl From<EditError> for FileError {
    fn from(error: EditError) -> Self {
        Self::Content(error)
    }
}

/// How far one compressed stream may expand while a file is being read.
///
/// A few bytes can be made to expand into gigabytes; the object and cross-reference
/// streams are decompressed before any of this program's code runs, so the limit has to
/// be here. It is far above any real document. The Python original has no such limit —
/// this is one of the few places where the Rust version is deliberately stricter.
pub const MAX_STREAM: usize = 512 * 1024 * 1024;

/// The result of anything that touches a file.
pub type Result<T> = std::result::Result<T, FileError>;

/// An open PDF file.
///
/// The file itself is shared, because every page surface holds a handle on it: a page's
/// resources may be inherited from a parent node, and adding a resource makes a new object
/// in the file.
pub struct PdfFile {
    file: SharedDocument,
    workspace: PdfWorkspace,
    id: DocumentId,
    password: String,
}

impl PdfFile {
    /// Read a file from bytes.
    pub fn open(workspace: &PdfWorkspace, data: &[u8]) -> Result<Self> {
        Self::open_with_password(workspace, data, "")
    }

    /// Read a file from bytes, with the password of an encrypted file.
    ///
    /// Parsing is lenient, as it is in the Python original: a file a viewer still shows
    /// opens here too. The one limit that is new is [`MAX_STREAM`].
    pub fn open_with_password(
        workspace: &PdfWorkspace,
        data: &[u8],
        password: &str,
    ) -> Result<Self> {
        let options = lopdf::LoadOptions {
            password: (!password.is_empty()).then(|| password.to_owned()),
            strict: false,
            max_decompressed_size: Some(MAX_STREAM),
            ..Default::default()
        };
        let document = lopdf::Document::load_mem_with_options(data, options)?;
        // without the password lopdf still returns the file, with its contents unreadable
        if document.is_encrypted() && !document.was_encrypted() {
            return Err(FileError::Locked);
        }
        let mut file = Self::of(workspace, document);
        file.password = password.to_owned();
        Ok(file)
    }

    /// Read a file from disk.
    pub fn open_path(workspace: &PdfWorkspace, path: impl AsRef<Path>) -> Result<Self> {
        Self::open(workspace, &std::fs::read(path)?)
    }

    /// Take over a file `lopdf` already holds.
    pub fn of(workspace: &PdfWorkspace, file: lopdf::Document) -> Self {
        Self {
            file: Rc::new(RefCell::new(file)),
            workspace: workspace.clone(),
            id: workspace.next_id(),
            password: String::new(),
        }
    }

    /// The identity this file is known by, which is what a clip remembers.
    pub fn id(&self) -> DocumentId {
        self.id
    }

    /// The file itself, for the document layer and for page operations.
    pub fn shared(&self) -> SharedDocument {
        Rc::clone(&self.file)
    }

    /// The workspace this file belongs to.
    pub fn workspace(&self) -> &PdfWorkspace {
        &self.workspace
    }

    /// How many pages the file has.
    pub fn page_count(&self) -> usize {
        self.file.borrow().get_pages().len()
    }

    /// The object id of a page, counted from zero.
    pub fn page_id(&self, page: usize) -> Result<lopdf::ObjectId> {
        let file = self.file.borrow();
        let pages = file.get_pages();
        let number = u32::try_from(page)
            .ok()
            .and_then(|page| page.checked_add(1))
            .ok_or(FileError::NoSuchPage(page))?;
        pages
            .get(&number)
            .copied()
            .ok_or(FileError::NoSuchPage(page))
    }

    /// Runs `read` on the stream of an XObject of a page, found by its resource name.
    fn with_xobject<T>(
        &self,
        page: usize,
        name: &str,
        read: impl FnOnce(&lopdf::Stream) -> T,
    ) -> Option<T> {
        let page_id = self.page_id(page).ok()?;
        let file = self.file.borrow();
        let resources = crate::page::inherited_resources(&file, page_id)?;
        let bucket = resources.get(b"XObject").ok()?;
        let bucket = crate::convert::resolved(&*file, bucket)?.as_dict().ok()?;
        let entry = bucket.get(name.as_bytes()).ok()?;
        let stream = crate::convert::resolved(&*file, entry)?.as_stream().ok()?;
        Some(read(stream))
    }

    /// The still-encoded bytes of an XObject's stream (an image: a JPEG file when its filter is
    /// `DCTDecode` alone).
    pub fn xobject_bytes(&self, page: usize, name: &str) -> Option<Vec<u8>> {
        self.with_xobject(page, name, |stream| stream.content.clone())
    }

    /// How many encoded bytes an XObject's stream has, without copying them.
    pub fn xobject_len(&self, page: usize, name: &str) -> Option<usize> {
        self.with_xobject(page, name, |stream| stream.content.len())
    }

    /// A surface over one page, which is what the core's traits are implemented on.
    pub fn surface(&self, page: usize) -> Result<PageSurface> {
        Ok(PageSurface::new(
            self.shared(),
            self.workspace.clone(),
            self.id,
            self.page_id(page)?,
        ))
    }

    /// An editor over one page, with its content streams already joined.
    pub fn editor(&self, page: usize) -> Result<PageEditor<PageSurface>> {
        let surface = self.surface(page)?;
        let content = surface.content();
        Ok(PageEditor::new(surface, content)?)
    }

    /// Replace the file's contents with other bytes, keeping its identity.
    ///
    /// This is the Python original's `_load_bytes`, which undo of a page operation goes
    /// through. The identity has to survive it: a clip remembers the document it was
    /// copied from, and after an undo it is still the same document. Every surface and
    /// editor built before this call is stale — the fifth invariant — so the document
    /// layer drops them around it.
    pub fn reload(&mut self, data: &[u8]) -> Result<()> {
        let options = lopdf::LoadOptions {
            password: (!self.password.is_empty()).then(|| self.password.clone()),
            strict: false,
            max_decompressed_size: Some(MAX_STREAM),
            ..Default::default()
        };
        let fresh = lopdf::Document::load_mem_with_options(data, options)?;
        *self.file.borrow_mut() = fresh;
        Ok(())
    }

    /// The version in the file header (`1.7`).
    pub fn version(&self) -> String {
        self.file.borrow().version.clone()
    }

    /// Whether the file was encrypted when it was read (it is held decrypted).
    pub fn was_encrypted(&self) -> bool {
        self.file.borrow().was_encrypted()
    }

    /// The password the file was opened with, which a reload needs again.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// Embed a whole TrueType font as a Type0 font and hand back the resource handle
    /// [`pdftouch_core::insert::add_text`] takes.
    ///
    /// A font this program already embedded in this file is used again, so inserting text
    /// twice with the same font does not carry the font program twice.
    pub fn embed_font(&self, font: &TrueTypeFont) -> Result<ResourceHandle> {
        let embedding = pdftouch_core::truetype::embedding(font)?;
        let object = crate::embed::embed(&mut self.file.borrow_mut(), &embedding);
        Ok(ResourceHandle::new(self.id, object))
    }

    /// The file as bytes, which is exactly what a save would write.
    ///
    /// The renderer is always fed from here, so what is shown is what would be saved
    /// (the Python original reloads PDFium from the same bytes).
    pub fn to_bytes(&mut self) -> Result<Vec<u8>> {
        self.bytes()
    }

    /// The file as bytes, from a shared handle.
    ///
    /// The same thing as [`PdfFile::to_bytes`]; the renderer is handed the file through a
    /// shared reference, so it needs this one.
    pub fn bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.file.borrow_mut().save_to(&mut out)?;
        Ok(out)
    }

    /// Write the file to disk through a temporary file in the same folder, so a failed
    /// save never leaves half a PDF behind.
    pub fn save_path(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let data = self.to_bytes()?;
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        let temporary = match folder {
            Some(folder) => folder.join(temporary_name(path)),
            None => Path::new(&temporary_name(path)).to_path_buf(),
        };
        match std::fs::write(&temporary, &data).and_then(|()| std::fs::rename(&temporary, path)) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                Err(FileError::Io(error))
            }
        }
    }
}

/// The name of the temporary file a save goes through: beside the target, never over it.
fn temporary_name(path: &Path) -> String {
    let stem = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("document.pdf"));
    format!(".{stem}.pdftouch-save")
}
