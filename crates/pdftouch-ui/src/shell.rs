//! What the window shows: the open documents, the current page, the status line.
//!
//! Everything here is decided without a window, so it is tested without one. The window
//! asks this module a question and draws the answer; it keeps no state of its own
//! beyond what the user is typing at that moment.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pdftouch_core::clipboard::{self, DocumentId, Moved};
use pdftouch_core::editor::{EditError, PageEditor};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;
use pdftouch_core::pagerange::PageSize;
use pdftouch_doc::{Document, PageVersion};
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{FileError, PageSurface, PdfWorkspace};
use pdftouch_pdfium::{Bitmap, PageLayout, fallback_layout};

use crate::render::Render;
use crate::store::Store;
use crate::sysclip::{SystemClipboard, WindowsClipboard};
use crate::thumbs;
use crate::view;

mod clip;
mod find;
mod form;
mod imagedoc;
mod images;
mod lend;
mod objects;
mod ocr;
mod pages;
mod prefs;
mod printing;
mod props;
mod tools;

use clip::Held;
pub use clip::Pasted;
pub use find::{Find, Hit, MAX_TOTAL_HITS, Mode};
pub use form::{FieldEdit, FormSpot, TextSelection};
pub use imagedoc::{ImageFormat, ImageSource, NewPicture, is_image_file};
pub use lend::LiveDocs;
pub use objects::{ObjectEdit, ObjectInfo};
pub use pages::{BoxLayout, Position, Scope, SourceFile};
pub use prefs::MAX_RECENT;
pub use printing::PrintSource;
pub use props::{
    Edit, Group, GroupId, Prop, Row, TEXT_MODES, Value, color_text, format_number, geometry_change,
    group_origin,
};
use tools::Tools;
pub use tools::{FaceId, NewText, TEXT_SIZES, TextStyle, Tool, system_font_folder};

/// What a command leaves behind: the line for the status bar, or what went wrong.
pub type Outcome = Result<String, String>;

/// Turn a document-layer error into the sentence the status bar shows.
fn said(error: FileError) -> String {
    error.to_string()
}

/// Apply a page-space matrix to the objects, then take each out of the clipping paths that
/// framed it where it was (its box in `bounds`) and would cut it where it is now. Every way
/// of moving an object goes through here. Returns their indices afterwards.
fn transform_out_of_clips(
    editor: &mut PageEditor<PageSurface>,
    objects: &[usize],
    bounds: &[[f64; 4]],
    matrix: Matrix,
) -> Result<Vec<usize>, EditError> {
    editor.batch(|editor| {
        for &index in objects {
            editor.transform_object(index, matrix)?;
        }
        Ok(())
    })?;
    let moved: Vec<Moved> = objects
        .iter()
        .filter_map(|&index| {
            let was = *bounds.get(index)?;
            let corners = [
                matrix.apply(was[0], was[1]),
                matrix.apply(was[2], was[1]),
                matrix.apply(was[2], was[3]),
                matrix.apply(was[0], was[3]),
            ];
            let xs = corners.map(|corner| corner.0);
            let ys = corners.map(|corner| corner.1);
            let low = |values: [f64; 4]| values.into_iter().fold(f64::INFINITY, f64::min);
            let high = |values: [f64; 4]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            Some(Moved {
                index,
                was,
                now: [low(xs), low(ys), high(xs), high(ys)],
            })
        })
        .collect();
    if moved.len() != objects.len() {
        // no box to go by (PDFium could not read the page): nothing can be told about clips
        return Ok(objects.to_vec());
    }
    clipboard::free_from_clips(editor, &moved)
}

/// Why a file did not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The file is locked: it needs a password, or the one given was wrong.
    Password,
    /// Anything else, in words.
    Failed(String),
}

impl OpenError {
    fn of(error: FileError) -> Self {
        if error.needs_password() {
            Self::Password
        } else {
            Self::Failed(said(error))
        }
    }

    /// The sentence for the status bar.
    pub fn said(self, path: &Path) -> String {
        match self {
            Self::Password => format!("{}: the file is password protected.", path.display()),
            Self::Failed(text) => text,
        }
    }
}

/// One open document and where the reader is in it.
pub struct OpenDoc {
    /// The document itself.
    pub document: Document<Render>,
    /// The page being shown, counted from zero.
    pub page: usize,
    /// How large the page is drawn, as a factor of its own size.
    pub zoom: f64,
    /// The selected objects of the current page, ascending.
    selection: Vec<usize>,
    /// The picture file this document was made from, when it is one.
    pub image: Option<ImageSource>,
    /// Whether the window has fitted it to its width yet (each document once, when first shown).
    pub fitted: bool,
    /// The document's id for the MCP tools in live mode: increasing, never reused.
    pub key: u64,
    /// Whether this document may be changed: every document has its own mode.
    mode: Mode,
    /// The form fields as last read.
    form: form::FormCache,
    /// The text box or list open for typing (View mode).
    editing: Option<FieldEdit>,
    /// The characters of a page as last read, for text selection.
    chars: form::CharCache,
    /// The selected text (View mode).
    text_selection: Option<TextSelection>,
}

impl OpenDoc {
    /// A document just opened: first page, natural size, nothing selected.
    fn start(document: Document<Render>, mode: Mode) -> Self {
        Self {
            mode,
            document,
            page: 0,
            zoom: 1.0,
            selection: Vec::new(),
            image: None,
            fitted: false,
            key: next_key(),
            form: form::FormCache::default(),
            editing: None,
            chars: form::CharCache::default(),
            text_selection: None,
        }
    }

    /// The file's name, or the picture's when the document is one.
    pub fn name(&self) -> String {
        match (&self.image, self.document.path()) {
            (Some(image), None) => image.name(),
            _ => self.document.name(),
        }
    }

    /// The name shown in the title bar and the Window menu, with `*` while unsaved.
    pub fn label(&self) -> String {
        let star = if self.document.dirty() { " *" } else { "" };
        format!("{}{}", self.name(), star)
    }
}

/// The next document key (the MCP doc id in live mode).
fn next_key() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The layout of a page when there is no renderer: blank and read-only.
fn blind_layout(file: &pdftouch_pdf::PdfFile, page: usize) -> PageLayout {
    let mut blind = fallback_layout(file, page);
    blind.error = Some("pdfium.dll is missing".to_owned());
    blind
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
    /// The kinds the Filter menu has switched off: they cannot be selected.
    hidden: BTreeSet<Kind>,
    /// The adding tools and the fonts they use.
    tools: Tools,
    /// Whether the Edit Object window is asked for.
    edit_wanted: bool,
    /// The system clipboard.
    clipboard: Box<dyn SystemClipboard>,
    /// The last clip made or read, kept so pasting it again needs no reading.
    held: Option<Held>,
    /// How many copies this run has made; part of a copy's token.
    serial: u64,
    /// The settings kept between runs.
    store: Store,
    /// The mode a document gets when it is opened (and the one shown with nothing open).
    /// A bare shell (headless, tests) edits; the window puts it in View mode when it opens.
    mode: Mode,
    /// The text search of the current document.
    find: Find,
    /// View > Highlight Fields: the form fields are painted pale blue.
    highlight: bool,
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
            hidden: BTreeSet::new(),
            tools: Tools::new(),
            edit_wanted: false,
            clipboard: Box::new(WindowsClipboard::new()),
            held: None,
            serial: 0,
            store: Store::in_memory(),
            mode: Mode::Edit,
            find: Find::default(),
            highlight: true,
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
            .map(OpenDoc::name)
            .collect()
    }

    /// The window title: the program's name, and the current document in brackets.
    pub fn title(&self) -> String {
        match self.current() {
            Some(open) => format!("{} - [{}]", crate::controller::WINDOW_TITLE, open.label()),
            None => crate::controller::WINDOW_TITLE.to_owned(),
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
        let (width, height) = size.size();
        self.new_sized(width, height)
    }

    /// Show a new, empty document of one page, `width` × `height` points.
    pub fn new_sized(&mut self, width: f64, height: f64) -> Outcome {
        let mut document = Document::blank_with(
            &self.workspace,
            pdftouch_pdf::pages::BlankPage::of_size(width, height),
            Render::Blind,
        )
        .map_err(said)?;
        document.mark_unsaved();
        let data = document.to_bytes().map_err(said)?;
        *document.viewer_mut() = Render::of(&data, "");
        self.add(OpenDoc::start(document, self.mode));
        Ok("New document: use Save to give it a file name.".to_owned())
    }

    /// Open a file, or show it when it is open already. A locked file is refused here;
    /// [`Shell::open_with_password`] is how the window asks for the password.
    pub fn open_path(&mut self, path: impl AsRef<Path>) -> Outcome {
        let path = path.as_ref();
        self.open_with_password(path, "")
            .map_err(|error| error.said(path))
    }

    /// Open a file with the password of a locked one (`""` for none).
    pub fn open_with_password(&mut self, path: &Path, password: &str) -> Result<String, OpenError> {
        if let Some(index) = self.index_of(path) {
            self.switch_to(index);
            self.remember(path);
            let name = self
                .docs
                .get(index)
                .map(|doc| doc.name())
                .unwrap_or_default();
            return Ok(format!("{name} is already open."));
        }
        if imagedoc::is_image_file(path) {
            return self.open_image(path).map_err(OpenError::Failed);
        }
        let data = std::fs::read(path)
            .map_err(|error| OpenError::Failed(format!("{}: {error}", path.display())))?;
        let document =
            Document::open_path_with(&self.workspace, path, password, Render::of(&data, ""))
                .map_err(OpenError::of)?;
        let pages = document.page_count();
        let name = document.name();
        self.add(OpenDoc::start(document, self.mode));
        self.remember(path);
        Ok(format!("{name} opened: {pages} pages"))
    }

    /// Which open document was read from this path, if any.
    fn index_of(&self, path: &Path) -> Option<usize> {
        let wanted = normal(path);
        self.docs.iter().position(|open| {
            let file = match &open.image {
                Some(image) => Some(image.path.as_path()),
                None => open.document.path(),
            };
            file.map(normal) == Some(wanted.clone())
        })
    }

    /// Put a document at the end of the list and show it.
    fn add(&mut self, open: OpenDoc) {
        self.docs.push(open);
        self.current = Some(self.docs.len() - 1);
    }

    /// Show the document with this index.
    pub fn switch_to(&mut self, index: usize) {
        if index < self.docs.len() && self.current != Some(index) {
            self.current = Some(index);
            self.settle_mode();
        }
    }

    /// Show the next (or previous) document, going round from the last to the first.
    pub fn cycle(&mut self, forward: bool) {
        let length = self.docs.len();
        let Some(index) = self.current else {
            return;
        };
        if length == 0 {
            return;
        }
        let next = if forward {
            (index + 1) % length
        } else {
            (index + length - 1) % length
        };
        self.switch_to(next);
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
        self.settle_mode();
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
            let page = page.min(last);
            if page != open.page {
                open.selection.clear();
            }
            open.page = page;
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
        let mode = open.mode;
        let rotation = open.document.file().page_rotation(page).unwrap_or(0);
        let objects = open.document.object_kinds(page);
        let (viewer, file) = open.document.viewer_and_file();
        let overlaid = viewer
            .pdfium()
            .is_some_and(|viewer| viewer.is_overlaid(page));
        let blind;
        let layout = match viewer.pdfium() {
            Some(viewer) => viewer.layout(page, file),
            None => {
                blind = blind_layout(file, page);
                &blind
            }
        };
        Some(PageFacts {
            index: page,
            count,
            size: layout.size,
            rotation,
            objects: objects.len(),
            drawn: layout.kinds.len(),
            editable: mode == Mode::Edit && layout.error.is_none() && *layout.kinds == *objects,
            error: layout.error.clone(),
            overlaid,
        })
    }

    // ------------------------------------------------------------------ the page view

    /// How the page on screen is laid out, or `None` when nothing is open.
    pub fn layout(&mut self) -> Option<PageLayout> {
        self.with_layout(PageLayout::clone)
    }

    /// Read the layout of the page on screen where it is kept, without copying it.
    fn with_layout<T>(&mut self, read: impl FnOnce(&PageLayout) -> T) -> Option<T> {
        let open = self.current_mut()?;
        let page = open.page;
        let (viewer, file) = open.document.viewer_and_file();
        Some(match viewer.pdfium() {
            Some(viewer) => read(viewer.layout(page, file)),
            None => read(&blind_layout(file, page)),
        })
    }

    /// Whether the current page's objects may be selected (the first invariant).
    pub fn editable(&mut self) -> bool {
        self.facts().is_some_and(|facts| facts.editable)
    }

    /// The current page drawn at `scale` pixels per point; `None` without the renderer.
    pub fn render(&mut self, scale: f64) -> Option<Bitmap> {
        let open = self.current_mut()?;
        let page = open.page;
        let (viewer, file) = open.document.viewer_and_file();
        viewer
            .pdfium()
            .map(|viewer| viewer.render(page, scale, true, file))
    }

    /// The selected objects of the page shown, drawn alone on a see-through ground at
    /// `scale`: the picture a dragged selection's ghost is cut from.
    pub fn render_selection(&mut self, scale: f64) -> Option<pdftouch_pdfium::Pixels> {
        let open = self.current_mut()?;
        let (page, keep) = (open.page, open.selection.clone());
        if keep.is_empty() {
            return None;
        }
        let (viewer, file) = open.document.viewer_and_file();
        viewer
            .pdfium()
            .and_then(|viewer| viewer.render_objects(page, &keep, scale, file))
    }

    /// What a thumbnail of a page is made from: the document and the page's version
    /// (the fourth invariant). A thumbnail drawn for the same key is still right.
    pub fn thumbnail_key(&self, page: usize) -> Option<(DocumentId, PageVersion)> {
        let open = self.current()?;
        (page < open.document.page_count())
            .then(|| (open.document.id(), open.document.page_version(page)))
    }

    /// A page drawn small, its longest side [`crate::thumbs::SIZE`] pixels; `None` without
    /// the renderer.
    pub fn thumbnail(&mut self, page: usize) -> Option<Bitmap> {
        self.thumbnail_at(page, 1.0)
    }

    /// A thumbnail drawn with `density` pixels to each of its own (the screen's scale, so that
    /// a 150% screen shows it sharp); a density that is not a positive number counts as one.
    pub fn thumbnail_at(&mut self, page: usize, density: f64) -> Option<Bitmap> {
        let density = if density.is_finite() && density > 0.0 {
            density.min(4.0)
        } else {
            1.0
        };
        let open = self.current_mut()?;
        if page >= open.document.page_count() {
            return None;
        }
        let (viewer, file) = open.document.viewer_and_file();
        let viewer = viewer.pdfium()?;
        let (width, height) = viewer.page_size(page, file);
        let fit = thumbs::fit(width, height);
        Some(viewer.render(page, fit.scale * density, true, file))
    }

    /// The size of every page of the current document in points, as the page is shown (turned,
    /// cropped), read from the page dictionaries so that no page has to be opened for it. The
    /// current page's own size (`facts`) is the exact one; this one may differ from it by what
    /// PDFium does with a broken box.
    pub fn page_sizes(&mut self) -> Vec<(f64, f64)> {
        let Some(open) = self.current_mut() else {
            return Vec::new();
        };
        let count = open.document.page_count();
        let file = open.document.file();
        (0..count)
            .map(|page| fallback_layout(file, page).size)
            .collect()
    }

    /// The zoom of the current document.
    pub fn zoom(&self) -> f64 {
        self.current().map_or(1.0, |open| open.zoom)
    }

    /// Set the zoom of the current document, kept inside the range.
    pub fn set_zoom(&mut self, zoom: f64) {
        if let Some(open) = self.current_mut() {
            open.zoom = view::clamp_zoom(zoom);
        }
    }

    /// The kinds that cannot be selected right now.
    pub fn hidden(&self) -> &BTreeSet<Kind> {
        &self.hidden
    }

    /// Switch one kind on or off for selection.
    pub fn toggle_kind(&mut self, kind: Kind) {
        if !self.hidden.remove(&kind) {
            self.hidden.insert(kind);
            let kept = self.selection().to_vec();
            self.select(&kept);
        }
        self.keep_filter();
    }

    /// Let every kind be selected again.
    pub fn show_all_kinds(&mut self) {
        self.hidden.clear();
        self.keep_filter();
    }

    /// The selected objects of the current page.
    pub fn selection(&self) -> &[usize] {
        self.current().map_or(&[], |open| &open.selection)
    }

    /// Select these objects: sorted, without repeats, only ones that exist and may be
    /// selected, and none at all on a page that is not editable.
    pub fn select(&mut self, objects: &[usize]) {
        let editable = self.editable();
        let hidden = self.hidden.clone();
        let Some(mut found) = self.with_layout(|layout| {
            objects
                .iter()
                .copied()
                .filter(|&index| {
                    layout
                        .kinds
                        .get(index)
                        .is_some_and(|kind| !hidden.contains(kind))
                })
                .collect::<Vec<usize>>()
        }) else {
            return;
        };
        if let Some(open) = self.current_mut() {
            found.sort_unstable();
            found.dedup();
            open.selection = if editable { found } else { Vec::new() };
        }
    }

    /// Select nothing.
    pub fn deselect(&mut self) {
        if let Some(open) = self.current_mut() {
            open.selection.clear();
        }
    }

    /// Select every object that may be selected.
    pub fn select_all(&mut self) {
        let count = self.with_layout(|layout| layout.kinds.len()).unwrap_or(0);
        let all: Vec<usize> = (0..count).collect();
        self.select(&all);
    }

    /// Select the next (`step > 0`) or previous selectable object, wrapping round.
    pub fn step_selection(&mut self, step: isize) {
        let hidden = self.hidden.clone();
        let Some(allowed) = self.with_layout(|layout| {
            layout
                .kinds
                .iter()
                .enumerate()
                .filter(|(_, kind)| !hidden.contains(kind))
                .map(|(index, _)| index)
                .collect::<Vec<usize>>()
        }) else {
            return;
        };
        if allowed.is_empty() || !self.editable() {
            return;
        }
        let current = match self.selection() {
            [one] => allowed.iter().position(|index| index == one),
            _ => None,
        };
        let next = match current {
            Some(at) => (at as isize + step).rem_euclid(allowed.len() as isize) as usize,
            None if step > 0 => 0,
            None => allowed.len() - 1,
        };
        if let Some(&target) = allowed.get(next) {
            self.select(&[target]);
        }
    }

    /// Move the selected objects by a page-space offset, as one undo step.
    ///
    /// An object moved out of a clipping path that only framed it is taken out of that
    /// clip, at its own place in the stacking order, so it does not vanish where the clip ends.
    pub fn move_selection(&mut self, dx: f64, dy: f64) -> Outcome {
        let bounds = self
            .layout()
            .map(|layout| layout.bounds)
            .unwrap_or_default();
        let (page, open) = self.require_mut()?;
        let mut objects = open.selection.clone();
        objects.sort_unstable();
        objects.dedup();
        if objects.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        let selection = open
            .document
            .edit(page, |editor| {
                transform_out_of_clips(editor, &objects, &bounds, Matrix::translate(dx, dy))
            })
            .map_err(said)?
            .0;
        let count = objects.len();
        open.selection = selection;
        Ok(format!("{} moved.", noun(count)))
    }

    /// Turn the selected objects by `degrees` (counterclockwise) about the centre of the
    /// box around them, as one undo step.
    pub fn rotate_selection(&mut self, degrees: f64) -> Outcome {
        if !degrees.is_finite() {
            return Err("The value must be a number.".to_owned());
        }
        let bounds = self
            .layout()
            .map(|layout| layout.bounds)
            .unwrap_or_default();
        let (page, open) = self.require_mut()?;
        let mut objects = open.selection.clone();
        objects.sort_unstable();
        objects.dedup();
        if objects.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        let boxes: Vec<[f64; 4]> = objects
            .iter()
            .filter_map(|&index| bounds.get(index).copied())
            .collect();
        if boxes.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        let edge = |pick: fn([f64; 4]) -> f64, fold: fn(f64, f64) -> f64, start: f64| {
            boxes.iter().map(|&b| pick(b)).fold(start, fold)
        };
        let cx = (edge(|b| b[0], f64::min, f64::INFINITY)
            + edge(|b| b[2], f64::max, f64::NEG_INFINITY))
            / 2.0;
        let cy = (edge(|b| b[1], f64::min, f64::INFINITY)
            + edge(|b| b[3], f64::max, f64::NEG_INFINITY))
            / 2.0;
        let turn = Matrix::translate(-cx, -cy)
            .then(Matrix::rotate(degrees))
            .then(Matrix::translate(cx, cy));
        let selection = open
            .document
            .edit(page, |editor| {
                transform_out_of_clips(editor, &objects, &bounds, turn)
            })
            .map_err(said)?
            .0;
        let count = objects.len();
        open.selection = selection;
        Ok(format!("{} rotated.", noun(count)))
    }

    /// Scale one object by a page-space matrix, as one undo step; a clip it outgrows lets go of
    /// it, as in [`Self::move_selection`].
    pub fn resize_object(&mut self, index: usize, matrix: Matrix) -> Outcome {
        let bounds = self
            .layout()
            .map(|layout| layout.bounds)
            .unwrap_or_default();
        let (page, open) = self.require_mut()?;
        let now = open
            .document
            .edit(page, |editor| {
                transform_out_of_clips(editor, &[index], &bounds, matrix)
            })
            .map_err(said)?
            .0;
        if now != [index] {
            open.selection = now;
        }
        Ok("Object resized.".to_owned())
    }

    /// Run a change on every selected object of the page as one undo step.
    fn change_selection<F>(&mut self, mut change: F) -> Result<usize, String>
    where
        F: FnMut(&mut PageEditor<PageSurface>, usize) -> Result<(), EditError>,
    {
        let (page, open) = self.require_mut()?;
        let objects = open.selection.clone();
        if objects.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        open.document
            .edit(page, |editor| {
                editor.batch(|editor| {
                    for &index in &objects {
                        change(editor, index)?;
                    }
                    Ok(())
                })
            })
            .map_err(said)?;
        Ok(objects.len())
    }

    /// Put an empty page of the current page's size after the current page.
    pub fn insert_page(&mut self) -> Outcome {
        let (page, open) = self.require_mut()?;
        let boxes = open
            .document
            .file()
            .page_boxes_effective(page)
            .map_err(said)?;
        let media = boxes.media.unwrap_or([0.0, 0.0, 595.276, 841.89]);
        open.selection.clear();
        open.document
            .insert_blank(page + 1, BlankPage::of_box(media), 1)
            .map_err(said)?;
        open.page = page + 1;
        Ok(format!("Page {} inserted (Ctrl+Z undoes it).", page + 2))
    }

    /// Delete the current page.
    pub fn delete_page(&mut self) -> Outcome {
        let (page, open) = self.require_mut()?;
        open.selection.clear();
        open.document.delete_pages(&[page]).map_err(said)?;
        let last = open.document.page_count().saturating_sub(1);
        open.page = page.min(last);
        Ok(format!("Page {} deleted (Ctrl+Z undoes it).", page + 1))
    }

    /// Put a copy of the current page after it.
    pub fn duplicate_page(&mut self) -> Outcome {
        let (page, open) = self.require_mut()?;
        open.selection.clear();
        open.document.duplicate_page(page).map_err(said)?;
        open.page = page + 1;
        Ok(format!("Page {} duplicated (Ctrl+Z undoes it).", page + 1))
    }

    /// Turn the current page by a quarter.
    pub fn rotate_page(&mut self, delta: i64) -> Outcome {
        let (page, open) = self.require_mut()?;
        open.selection.clear();
        open.document.rotate_pages(&[page], delta).map_err(said)?;
        let way = if delta > 0 { "right" } else { "left" };
        Ok(format!("Page {} rotated {way}.", page + 1))
    }

    /// Take back the last change.
    pub fn undo(&mut self) -> Outcome {
        let (_, open) = self.require_mut()?;
        open.selection.clear();
        let stays = open.document.undo_keeps_page();
        match open.document.undo().map_err(said)? {
            Some(page) => {
                let page = if stays { open.page } else { page };
                open.page = page.min(open.document.page_count().saturating_sub(1));
                Ok("Undone.".to_owned())
            }
            None => Ok("There is nothing to undo.".to_owned()),
        }
    }

    /// Do the change that was taken back again.
    pub fn redo(&mut self) -> Outcome {
        let (_, open) = self.require_mut()?;
        open.selection.clear();
        let stays = open.document.redo_keeps_page();
        match open.document.redo().map_err(said)? {
            Some(page) => {
                let page = if stays { open.page } else { page };
                open.page = page.min(open.document.page_count().saturating_sub(1));
                Ok("Redone.".to_owned())
            }
            None => Ok("There is nothing to redo.".to_owned()),
        }
    }

    /// Write the document to `path`, or back to the file it came from.
    pub fn save(&mut self, path: Option<PathBuf>) -> Outcome {
        if let Some(target) = path.as_deref()
            && imagedoc::is_picture_name(target)
        {
            return self.export_picture(target);
        }
        let (_, open) = self.require_mut()?;
        open.document.save(path.as_deref()).map_err(said)?;
        let where_to = open
            .document
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        if !where_to.is_empty() {
            self.remember(&PathBuf::from(&where_to));
        }
        Ok(format!("Saved: {where_to}"))
    }

    /// The current page and the open document, to be changed.
    fn require_mut(&mut self) -> Result<(usize, &mut OpenDoc), String> {
        match self.current_mut() {
            Some(open) => Ok((open.page, open)),
            None => Err("No document is open.".to_owned()),
        }
    }

    /// Whether anything is open, and which page is current.
    fn require(&self) -> Result<usize, String> {
        match self.current() {
            Some(open) => Ok(open.page),
            None => Err("No document is open.".to_owned()),
        }
    }
}

/// "1 object" / "3 objects".
fn noun(count: usize) -> String {
    if count == 1 {
        "1 object".to_owned()
    } else {
        format!("{count} objects")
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
