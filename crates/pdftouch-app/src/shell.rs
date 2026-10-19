//! What the window shows: the open documents, the current page, the status line.
//!
//! Everything here is decided without a window, so it is tested without one. The `egui`
//! half asks this module a question and draws the answer; it keeps no state of its own
//! beyond what the user is typing at that moment.

use std::path::{Path, PathBuf};

use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::PageSize;
use pdftouch_doc::Document;
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{FileError, PdfWorkspace};
use pdftouch_pdfium::fallback_layout;

use crate::render::Render;

/// What a command leaves behind: the line for the status bar, or what went wrong.
pub type Outcome = Result<String, String>;

/// Turn a document-layer error into the sentence the status bar shows.
fn said(error: FileError) -> String {
    error.to_string()
}

/// One open document and where the reader is in it.
pub struct OpenDoc {
    /// The document itself.
    pub document: Document<Render>,
    /// The page being shown, counted from zero.
    pub page: usize,
}

impl OpenDoc {
    /// The name shown in the title bar and the Window menu, with `*` while unsaved.
    pub fn label(&self) -> String {
        let star = if self.document.dirty() { " *" } else { "" };
        format!("{}{}", self.document.name(), star)
    }
}

/// What is known about the page on screen.
///
/// The first invariant lives in `editable`: PDFium's object list and the interpreter's
/// have to be the same list in the same order, or the page is shown read-only.
#[derive(Debug, Clone, PartialEq)]
pub struct PageFacts {
    /// The page's index, counted from zero.
    pub index: usize,
    /// How many pages the document has.
    pub count: usize,
    /// The displayed size in points, rotation applied.
    pub size: (f64, f64),
    /// The page's `/Rotate`.
    pub rotation: i64,
    /// How many objects the interpreter finds.
    pub objects: usize,
    /// How many objects the renderer finds.
    pub drawn: usize,
    /// Whether the objects may be selected.
    pub editable: bool,
    /// Why the page cannot be shown, when it cannot.
    pub error: Option<String>,
    /// Whether the page is being shown from its own one-page document.
    pub overlaid: bool,
}

/// The open documents and the state the window shows them with.
pub struct Shell {
    workspace: PdfWorkspace,
    docs: Vec<OpenDoc>,
    current: Option<usize>,
    status: String,
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}

impl Shell {
    /// An empty window: no document open.
    pub fn new() -> Self {
        Self {
            workspace: PdfWorkspace::new(),
            docs: Vec::new(),
            current: None,
            status: String::new(),
        }
    }

    // ------------------------------------------------------------------ what is open

    /// The open documents, in the order they were opened.
    pub fn docs(&self) -> &[OpenDoc] {
        &self.docs
    }

    /// Which document is being shown.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// The document being shown.
    pub fn current(&self) -> Option<&OpenDoc> {
        self.current.and_then(|index| self.docs.get(index))
    }

    /// The document being shown, to be changed.
    pub fn current_mut(&mut self) -> Option<&mut OpenDoc> {
        match self.current {
            Some(index) => self.docs.get_mut(index),
            None => None,
        }
    }

    /// The names the Window menu lists, with `*` on the unsaved ones.
    pub fn labels(&self) -> Vec<String> {
        self.docs.iter().map(OpenDoc::label).collect()
    }

    /// The names of the documents with unsaved changes.
    pub fn unsaved(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|open| open.document.dirty())
            .map(|open| open.document.name())
            .collect()
    }

    /// The window title: the program's name, and the current document in brackets.
    pub fn title(&self) -> String {
        match self.current() {
            Some(open) => format!("{} - [{}]", crate::app::WINDOW_TITLE, open.label()),
            None => crate::app::WINDOW_TITLE.to_owned(),
        }
    }

    /// The last thing the program said.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Say something in the status bar.
    pub fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
    }

    /// Put the outcome of a command in the status bar.
    pub fn report(&mut self, outcome: Outcome) {
        self.status = match outcome {
            Ok(text) | Err(text) => text,
        };
    }

    // ------------------------------------------------------------------ opening

    /// Show a new, empty document of this page size.
    pub fn new_document(&mut self, size: PageSize) -> Outcome {
        let mut document =
            Document::new_with(&self.workspace, size, Render::Blind).map_err(said)?;
        let data = document.to_bytes().map_err(said)?;
        *document.viewer_mut() = Render::of(&data);
        self.add(OpenDoc { document, page: 0 });
        Ok("New document: use Save to give it a file name.".to_owned())
    }

    /// Open a file, or show it when it is open already.
    pub fn open_path(&mut self, path: impl AsRef<Path>) -> Outcome {
        let path = path.as_ref();
        if let Some(index) = self.index_of(path) {
            self.switch_to(index);
            return Ok(format!(
                "{} is already open.",
                self.docs[index].document.name()
            ));
        }
        let data = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let document =
            Document::open_path_with(&self.workspace, path, "", Render::of(&data)).map_err(said)?;
        let pages = document.page_count();
        let name = document.name();
        self.add(OpenDoc { document, page: 0 });
        Ok(format!("{name} opened: {pages} pages"))
    }

    /// Which open document was read from this path, if any.
    fn index_of(&self, path: &Path) -> Option<usize> {
        let wanted = normal(path);
        self.docs
            .iter()
            .position(|open| open.document.path().map(normal) == Some(wanted.clone()))
    }

    /// Put a document at the end of the list and show it.
    fn add(&mut self, open: OpenDoc) {
        self.docs.push(open);
        self.current = Some(self.docs.len() - 1);
    }

    /// Show the document with this index.
    pub fn switch_to(&mut self, index: usize) {
        if index < self.docs.len() {
            self.current = Some(index);
        }
    }

    /// Close a document, without asking anything: the window asks before it calls this.
    pub fn close(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        self.docs.remove(index);
        self.current = match self.docs.len() {
            0 => None,
            length => Some(index.min(length - 1)),
        };
    }

    /// Close the document being shown.
    pub fn close_current(&mut self) {
        if let Some(index) = self.current {
            self.close(index);
        }
    }

    /// Close every document.
    pub fn close_all(&mut self) {
        self.docs.clear();
        self.current = None;
    }

    // ------------------------------------------------------------------ pages

    /// How many pages the current document has; zero when nothing is open.
    pub fn page_count(&self) -> usize {
        self.current().map_or(0, |open| open.document.page_count())
    }

    /// Go to a page, as far as the document reaches.
    pub fn go_page(&mut self, page: usize) {
        let last = self.page_count().saturating_sub(1);
        if let Some(open) = self.current_mut() {
            open.page = page.min(last);
        }
    }

    /// Go `delta` pages on, clamped to the document.
    pub fn step_page(&mut self, delta: isize) {
        let page = self.current().map_or(0, |open| open.page) as isize + delta;
        self.go_page(page.max(0) as usize);
    }

    /// What is known about the current page.
    pub fn facts(&mut self) -> Option<PageFacts> {
        let page = self.current()?.page;
        let count = self.page_count();
        let open = self.current_mut()?;
        let rotation = open.document.file().page_rotation(page).unwrap_or(0);
        let objects = open
            .document
            .file()
            .editor(page)
            .map(|editor| {
                editor
                    .objects()
                    .iter()
                    .map(|object| object.kind())
                    .collect::<Vec<Kind>>()
            })
            .unwrap_or_default();
        let (viewer, file) = open.document.viewer_and_file();
        let overlaid = viewer
            .pdfium()
            .is_some_and(|viewer| viewer.is_overlaid(page));
        let layout = match viewer.pdfium() {
            Some(viewer) => viewer.layout(page, file).clone(),
            None => {
                let mut blind = fallback_layout(file, page);
                blind.error = Some("pdfium.dll is missing".to_owned());
                blind
            }
        };
        Some(PageFacts {
            index: page,
            count,
            size: layout.size,
            rotation,
            objects: objects.len(),
            drawn: layout.kinds.len(),
            editable: layout.error.is_none() && layout.kinds == objects,
            error: layout.error,
            overlaid,
        })
    }

    /// Put an empty page of the current page's size after the current page.
    pub fn insert_page(&mut self) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().expect("a document is open");
        let boxes = open
            .document
            .file()
            .page_boxes_effective(page)
            .map_err(said)?;
        let media = boxes.media.unwrap_or([0.0, 0.0, 595.276, 841.89]);
        open.document
            .insert_blank(page + 1, BlankPage::of_box(media), 1)
            .map_err(said)?;
        open.page = page + 1;
        Ok(format!("Page {} inserted (Ctrl+Z undoes it).", page + 2))
    }

    /// Delete the current page.
    pub fn delete_page(&mut self) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().expect("a document is open");
        open.document.delete_pages(&[page]).map_err(said)?;
        let last = open.document.page_count().saturating_sub(1);
        open.page = page.min(last);
        Ok(format!("Page {} deleted (Ctrl+Z undoes it).", page + 1))
    }

    /// Put a copy of the current page after it.
    pub fn duplicate_page(&mut self) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().expect("a document is open");
        open.document.duplicate_page(page).map_err(said)?;
        open.page = page + 1;
        Ok(format!("Page {} duplicated (Ctrl+Z undoes it).", page + 1))
    }

    /// Turn the current page by a quarter.
    pub fn rotate_page(&mut self, delta: i64) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().expect("a document is open");
        open.document.rotate_pages(&[page], delta).map_err(said)?;
        let way = if delta > 0 { "right" } else { "left" };
        Ok(format!("Page {} rotated {way}.", page + 1))
    }

    /// Take back the last change.
    pub fn undo(&mut self) -> Outcome {
        let _ = self.require()?;
        let open = self.current_mut().expect("a document is open");
        match open.document.undo().map_err(said)? {
            Some(page) => {
                open.page = page.min(open.document.page_count().saturating_sub(1));
                Ok("Undone.".to_owned())
            }
            None => Ok("There is nothing to undo.".to_owned()),
        }
    }

    /// Do the change that was taken back again.
    pub fn redo(&mut self) -> Outcome {
        let _ = self.require()?;
        let open = self.current_mut().expect("a document is open");
        match open.document.redo().map_err(said)? {
            Some(page) => {
                open.page = page.min(open.document.page_count().saturating_sub(1));
                Ok("Redone.".to_owned())
            }
            None => Ok("There is nothing to redo.".to_owned()),
        }
    }

    /// Write the document to `path`, or back to the file it came from.
    pub fn save(&mut self, path: Option<PathBuf>) -> Outcome {
        let _ = self.require()?;
        let open = self.current_mut().expect("a document is open");
        open.document.save(path.as_deref()).map_err(said)?;
        let where_to = open
            .document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        Ok(format!("Saved: {where_to}"))
    }

    /// Whether anything is open, and which page is current.
    fn require(&self) -> Result<usize, String> {
        match self.current() {
            Some(open) => Ok(open.page),
            None => Err("No document is open.".to_owned()),
        }
    }
}

/// A path as it is compared: absolute where it can be, lower case on Windows.
fn normal(path: &Path) -> PathBuf {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path
    }
}
