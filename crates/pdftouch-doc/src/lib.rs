//! The open document: what the program holds while a file is being edited.
//!
//! This is the half of the Python original's `document.py` that needs no renderer. It
//! owns the file ([`pdftouch_pdf::PdfFile`]), the page editors, the undo and redo stacks
//! and the version counters a render cache is keyed by; the renderer itself plugs in
//! behind [`Viewer`], which stage B0/4 implements with PDFium.
//!
//! Two kinds of change, and they are not the same kind of undo step:
//!
//! * **An edit of one page** goes through [`Document::edit`]. It is undone by putting
//!   that page's content stream bytes (and its page boxes) back, and it bumps only that
//!   page's version — so the fourth invariant holds: the render cache of every other
//!   page stays valid.
//! * **A page operation** goes through [`Document::page_op`]: adding, removing,
//!   reordering, rotating or resizing pages, and the document information. Page indices
//!   move, so the whole file is the undo step, every page editor is dropped (the fifth
//!   invariant) and the epoch is bumped, which invalidates every cached page.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pdftouch_core::clipboard::{
    Clip, ClipSource, DocumentId, PasteTarget, copy_object, copy_objects, paste, paste_all,
};
use pdftouch_core::editor::{EditError, PageEditor, ResourceCategory};
use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::{InfoField, PageSize};
use pdftouch_pdf::pages::{BlankPage, PageBoxes, PageSetup};
use pdftouch_pdf::{FileError, PageSurface, PdfFile, PdfWorkspace, ResourceHandle};

/// What a change tells the renderer.
///
/// The Python original renders one changed page from a small single-page document and
/// reloads the whole file for anything else; which of the two it can do is the renderer's
/// own business, so [`Viewer::page_changed`] says whether it managed.
pub trait Viewer {
    /// Only this page changed. `false` asks the document for a full reload instead.
    fn page_changed(&mut self, page: usize, file: &PdfFile) -> bool;

    /// Any page may have changed, so everything is reloaded.
    fn file_changed(&mut self, file: &PdfFile);
}

/// A document with nothing watching it, for headless use and for tests.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoViewer;

impl Viewer for NoViewer {
    fn page_changed(&mut self, _page: usize, _file: &PdfFile) -> bool {
        true
    }

    fn file_changed(&mut self, _file: &PdfFile) {}
}

/// What one undo step puts back.
#[derive(Debug, Clone, PartialEq)]
enum Snapshot {
    /// One page's content stream bytes and its own page boxes.
    Page {
        page: usize,
        content: Vec<u8>,
        boxes: PageBoxes,
    },
    /// The whole file, for a change that moves page indices around.
    File { page: usize, data: Vec<u8> },
}

impl Snapshot {
    /// The page to show again once this snapshot is back.
    fn page(&self) -> usize {
        match self {
            Self::Page { page, .. } | Self::File { page, .. } => *page,
        }
    }

    /// The page a change was confined to, or `None` when any page may have changed.
    fn only_page(&self) -> Option<usize> {
        match self {
            Self::Page { page, .. } => Some(*page),
            Self::File { .. } => None,
        }
    }
}

/// Who made a step of the undo stack: the person at the window or the assistant over MCP.
///
/// The two share one stack (`docs/MCP.md`, principle 12): either may take back any step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Author {
    /// The person at the window (and every headless use that says nothing else).
    #[default]
    User,
    /// The assistant, over MCP.
    Ai,
}

/// What the history says about one step: who made it and in a few words what it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Who made the step.
    pub by: Author,
    /// A short label ("edit page 2", "page change", or what the caller named it).
    pub label: String,
    /// Whether the caller named it ([`Document::name_last_step`]); otherwise the label is the default.
    pub named: bool,
}

impl Note {
    fn new(by: Author, label: String) -> Self {
        Self {
            by,
            label,
            named: false,
        }
    }
}

/// One step of the undo stack: the state before a change and the state after it.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    before: Snapshot,
    after: Snapshot,
    /// The resources the step put on its page (none for a whole-file step).
    pasted: Vec<Pasted>,
    /// Undo and redo of this step leave the shown page alone (it belongs to no page).
    stays: bool,
    note: Note,
}

/// One resource a paste, a new text or a new image put on a page, so that undo can take it out of the file again.
#[derive(Debug, Clone, PartialEq)]
struct Pasted {
    category: ResourceCategory,
    name: String,
    /// The resource itself while the step is undone and the file does not hold it.
    resource: Option<ResourceHandle>,
}

/// The counters a render cache keys an entry by.
///
/// The epoch changes whenever more than one page may have changed; the page version only
/// when that one page did. This is the fourth invariant in two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageVersion {
    /// Bumped by every page operation.
    pub epoch: u64,
    /// Bumped by every edit of this page alone.
    pub page: u64,
}

/// The whole state of a document, put back by [`Document::end_trial`]: what a dry run needs so
/// that the document, its undo stack and its counters are afterwards exactly as before.
pub struct Trial {
    data: Vec<u8>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    version: u64,
    epoch: u64,
    page_versions: BTreeMap<usize, u64>,
    dirty: bool,
}

/// An open document.
pub struct Document<V: Viewer = NoViewer> {
    file: PdfFile,
    workspace: PdfWorkspace,
    path: Option<PathBuf>,
    dirty: bool,
    version: u64,
    epoch: u64,
    page_versions: BTreeMap<usize, u64>,
    editors: BTreeMap<usize, PageEditor<PageSurface>>,
    /// The object kinds of pages as the file holds them, see [`Document::object_kinds`].
    kinds: BTreeMap<usize, Rc<[Kind]>>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Who the next steps are made by.
    author: Author,
    viewer: V,
}

/// What can go wrong while a document is open.
pub type Result<T> = std::result::Result<T, FileError>;

impl Document<NoViewer> {
    /// Open a file from bytes, with nothing watching it.
    pub fn open(workspace: &PdfWorkspace, data: &[u8]) -> Result<Self> {
        Self::open_with(workspace, data, "", NoViewer)
    }

    /// Open a file from disk, with nothing watching it.
    pub fn open_path(workspace: &PdfWorkspace, path: impl AsRef<Path>) -> Result<Self> {
        Self::open_path_with(workspace, path, "", NoViewer)
    }

    /// A new document of one empty page, with nothing watching it.
    pub fn new(workspace: &PdfWorkspace, size: PageSize) -> Result<Self> {
        Self::new_with(workspace, size, NoViewer)
    }
}

impl<V: Viewer> Document<V> {
    /// Open a file from bytes.
    pub fn open_with(
        workspace: &PdfWorkspace,
        data: &[u8],
        password: &str,
        viewer: V,
    ) -> Result<Self> {
        let file = PdfFile::open_with_password(workspace, data, password)?;
        Ok(Self::of(file, workspace.clone(), None, viewer))
    }

    /// Open a file from disk. Its path is remembered, so a save goes back to it.
    pub fn open_path_with(
        workspace: &PdfWorkspace,
        path: impl AsRef<Path>,
        password: &str,
        viewer: V,
    ) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let data = std::fs::read(&path)?;
        let file = PdfFile::open_with_password(workspace, &data, password)?;
        Ok(Self::of(file, workspace.clone(), Some(path), viewer))
    }

    /// A document of one empty page of this box. It has no path and counts as saved: it is
    /// the start of something built from a file, which is not "unsaved work".
    pub fn blank_with(workspace: &PdfWorkspace, page: BlankPage, viewer: V) -> Result<Self> {
        let file = PdfFile::of(workspace, empty_file(page));
        Ok(Self::of(file, workspace.clone(), None, viewer))
    }

    /// A new document of one empty page. It has no path and counts as unsaved.
    pub fn new_with(workspace: &PdfWorkspace, size: PageSize, viewer: V) -> Result<Self> {
        let (width, height) = size.size();
        let file = PdfFile::of(workspace, empty_file(BlankPage::of_size(width, height)));
        let mut document = Self::of(file, workspace.clone(), None, viewer);
        document.dirty = true;
        Ok(document)
    }

    fn of(file: PdfFile, workspace: PdfWorkspace, path: Option<PathBuf>, viewer: V) -> Self {
        Self {
            file,
            workspace,
            path,
            dirty: false,
            version: 0,
            epoch: 0,
            page_versions: BTreeMap::new(),
            editors: BTreeMap::new(),
            kinds: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            author: Author::User,
            viewer,
        }
    }

    // ------------------------------------------------------------------ what it is

    /// The file the document holds.
    pub fn file(&self) -> &PdfFile {
        &self.file
    }

    /// The identity a clip remembers this document by.
    pub fn id(&self) -> DocumentId {
        self.file.id()
    }

    /// The file this document was opened from, or `None` for one never saved.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The name shown for the document.
    pub fn name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("Untitled.pdf"))
    }

    /// How many pages the document has.
    pub fn page_count(&self) -> usize {
        self.file.page_count()
    }

    /// Whether there are changes that have not been saved.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// A number that changes with every change, for anything that only has to notice one.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The epoch: it changes whenever more than one page may have changed.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The render cache key of one page.
    pub fn page_version(&self, page: usize) -> PageVersion {
        PageVersion {
            epoch: self.epoch,
            page: self.page_versions.get(&page).copied().unwrap_or(0),
        }
    }

    /// The renderer behind the document.
    pub fn viewer(&self) -> &V {
        &self.viewer
    }

    /// The renderer behind the document, to ask it for a page.
    pub fn viewer_mut(&mut self) -> &mut V {
        &mut self.viewer
    }

    /// The renderer and the file together.
    ///
    /// A renderer answers questions about a page from PDFium, and falls back to the page
    /// dictionary when PDFium will not open it, so it needs both at once.
    pub fn viewer_and_file(&mut self) -> (&mut V, &PdfFile) {
        (&mut self.viewer, &self.file)
    }

    // ------------------------------------------------------------------ editors

    /// The editor over one page, built on first use and kept until a page operation.
    pub fn editor(&mut self, page: usize) -> Result<&mut PageEditor<PageSurface>> {
        match self.editors.entry(page) {
            std::collections::btree_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let editor = self.file.editor(page)?;
                Ok(entry.insert(editor))
            }
        }
    }

    /// The kinds of one page's objects, in the interpreter's order; empty for a page that
    /// cannot be read. Remembered until the file changes, so asking again costs nothing.
    ///
    /// Only the kinds are kept: merely looking at a page does not leave an editor behind.
    pub fn object_kinds(&mut self, page: usize) -> Rc<[Kind]> {
        if let Some(kinds) = self.kinds.get(&page) {
            return Rc::clone(kinds);
        }
        fn read(editor: &PageEditor<PageSurface>) -> Rc<[Kind]> {
            editor
                .objects()
                .iter()
                .map(|object| object.kind())
                .collect()
        }
        let kinds = match self.editors.get(&page) {
            Some(editor) if !editor.modified() => read(editor),
            _ => match self.file.editor(page) {
                Ok(editor) => read(&editor),
                Err(_) => Rc::from([]),
            },
        };
        self.kinds.insert(page, Rc::clone(&kinds));
        kinds
    }

    /// Forget every editor and what was read from the pages (the fifth invariant).
    fn drop_editors(&mut self) {
        self.editors.clear();
        self.kinds.clear();
    }

    /// Write every editor's bytes into the file, which is what a save or a render sees.
    fn commit(&mut self) {
        if self.editors.values().any(PageEditor::modified) {
            self.kinds.clear();
        }
        let mut written = Vec::new();
        for (page, editor) in &mut self.editors {
            if editor.modified() {
                editor.commit();
                written.push((*page, editor.model().contents().to_vec()));
            }
        }
        // pages may share a content stream: the editor of another page that shows one just
        // written is out of date, and an edit through it would take this change back
        for (page, streams) in written {
            self.editors.retain(|other, editor| {
                let contents = editor.model().contents();
                *other == page || !contents.iter().any(|id| streams.contains(id))
            });
        }
    }

    /// The document as bytes, exactly as a save would write it.
    pub fn to_bytes(&mut self) -> Result<Vec<u8>> {
        self.commit();
        self.file.to_bytes()
    }

    // ------------------------------------------------------------------ editing one page

    /// Run one change to one page as a single undo step.
    ///
    /// Returns what the change returned and whether anything actually changed. When the
    /// change fails, the page is put back as it was and the error is passed on.
    pub fn edit<T, F>(&mut self, page: usize, change: F) -> Result<(T, bool)>
    where
        F: FnOnce(&mut PageEditor<PageSurface>) -> std::result::Result<T, EditError>,
    {
        let before = self.snapshot(page)?;
        let editor = self.editor(page)?;
        editor.model_mut().take_pasted();
        let changed = change(editor);
        let mut pasted: Vec<Pasted> = editor
            .model_mut()
            .take_pasted()
            .into_iter()
            .map(|(category, name)| Pasted {
                category,
                name,
                resource: None,
            })
            .collect();
        let value = match changed {
            Ok(value) => value,
            Err(error) => {
                self.take_out(page, &mut pasted)?;
                self.restore(&before)?;
                return Err(FileError::Content(error));
            }
        };
        let after = self.snapshot(page)?;
        if after == before {
            self.take_out(page, &mut pasted)?;
            return Ok((value, false));
        }
        let note = Note::new(self.author, format!("edit page {}", page.saturating_add(1)));
        self.undo.push(Step {
            before,
            after,
            pasted,
            stays: false,
            note,
        });
        self.redo.clear();
        self.changed(Some(page))?;
        Ok((value, true))
    }

    /// Copy one object of a page to a clip.
    ///
    /// The bounds come from the renderer in the full program; here they are given, because
    /// the object model knows nothing about where an object is drawn.
    pub fn copy_object(
        &mut self,
        page: usize,
        index: usize,
        bounds: [f64; 4],
    ) -> Result<Clip<ResourceHandle>> {
        let source = Some(ClipSource {
            document: self.id(),
            page,
        });
        let editor = self.editor(page)?;
        copy_object(editor, index, bounds, source).map_err(FileError::Content)
    }

    /// Copy several objects of a page to one clip.
    pub fn copy_objects(
        &mut self,
        page: usize,
        indices: &[usize],
        bounds: [f64; 4],
    ) -> Result<Clip<ResourceHandle>> {
        let source = Some(ClipSource {
            document: self.id(),
            page,
        });
        let editor = self.editor(page)?;
        copy_objects(editor, indices, bounds, source).map_err(FileError::Content)
    }

    /// Paste a clip onto a page as one undo step, and say which object it became.
    ///
    /// The clip is given mutably because it counts its own pastes: pasting back onto the
    /// page it came from shifts each copy ten points, as in the Python original.
    pub fn paste(&mut self, page: usize, clip: &mut Clip<ResourceHandle>) -> Result<usize> {
        let into = Some(PasteTarget {
            document: self.id(),
            page,
        });
        let (index, _) = self.edit(page, |editor| paste(editor, clip, into, None))?;
        Ok(index)
    }

    /// Paste a clip onto a page as one undo step, and say which objects it became.
    pub fn paste_objects(
        &mut self,
        page: usize,
        clip: &mut Clip<ResourceHandle>,
    ) -> Result<std::ops::Range<usize>> {
        let into = Some(PasteTarget {
            document: self.id(),
            page,
        });
        let (range, _) = self.edit(page, |editor| paste_all(editor, clip, into, None))?;
        Ok(range)
    }

    // ------------------------------------------------------------------ undo

    /// Whether there is a change to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an undone change to do again.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// How many changes can be undone.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// How many undone changes can be done again.
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// Who the steps made from now on are by.
    pub fn author(&self) -> Author {
        self.author
    }

    /// Say who the steps made from now on are by.
    pub fn set_author(&mut self, author: Author) {
        self.author = author;
    }

    /// Give the newest undo step a label of the caller's.
    pub fn name_last_step(&mut self, label: impl Into<String>) {
        if let Some(step) = self.undo.last_mut() {
            step.note.label = label.into();
            step.note.named = true;
        }
    }

    /// What the history says about the newest undo step.
    pub fn last_step(&self) -> Option<&Note> {
        self.undo.last().map(|step| &step.note)
    }

    /// The undo stack, oldest first, and the redo stack, next to redo first.
    pub fn history(&self) -> (Vec<&Note>, Vec<&Note>) {
        (
            self.undo.iter().map(|step| &step.note).collect(),
            self.redo.iter().rev().map(|step| &step.note).collect(),
        )
    }

    /// Remember the whole document, to try a change and take it back with [`Self::end_trial`].
    pub fn begin_trial(&mut self) -> Result<Trial> {
        let data = self.to_bytes()?;
        Ok(Trial {
            data,
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            version: self.version,
            epoch: self.epoch,
            page_versions: self.page_versions.clone(),
            dirty: self.dirty,
        })
    }

    /// Put the document back as [`Self::begin_trial`] found it: file, undo and redo stacks,
    /// counters and the unsaved flag. Every page editor is dropped (Invariant 5).
    pub fn end_trial(&mut self, trial: Trial) -> Result<()> {
        self.drop_editors();
        self.file.reload(&trial.data)?;
        self.undo = trial.undo;
        self.redo = trial.redo;
        self.version = trial.version;
        self.epoch = trial.epoch;
        self.page_versions = trial.page_versions;
        self.dirty = trial.dirty;
        self.viewer.file_changed(&self.file);
        Ok(())
    }

    /// Keep what was done since [`Self::begin_trial`], as **one** undo step (a batch).
    ///
    /// Every step made since the trial began is folded into one: when all of them changed
    /// the same page, it stays a page step (only that page's version moved); otherwise the
    /// whole file before and after is the step and the epoch moves (Invariant 4). Returns
    /// whether there is a step at all (`false`: nothing changed).
    pub fn keep_trial(&mut self, trial: Trial) -> Result<bool> {
        let depth = trial.undo.len();
        let Some(steps) = self.undo.get(depth..) else {
            return Ok(false);
        };
        let (Some(first), Some(last)) = (steps.first(), steps.last()) else {
            return Ok(false);
        };
        if steps.len() == 1 {
            return Ok(true);
        }
        let one_page = first.before.only_page().filter(|page| {
            steps
                .iter()
                .all(|step| step.before.only_page() == Some(*page))
        });
        let note = Note::new(self.author, format!("batch: {} steps", steps.len()));
        // the pages to show come from the steps that have one
        let stays = steps.iter().all(|step| step.stays);
        let shown = |step: &&Step| !step.stays;
        let undo_page = steps.iter().find(shown).unwrap_or(first).before.page();
        let redo_page = steps.iter().rev().find(shown).unwrap_or(last).after.page();
        let merged = match one_page {
            Some(_) => Step {
                before: first.before.clone(),
                after: last.after.clone(),
                pasted: steps.iter().flat_map(|step| step.pasted.clone()).collect(),
                stays,
                note,
            },
            None => Step {
                before: Snapshot::File {
                    page: undo_page,
                    data: trial.data,
                },
                after: Snapshot::File {
                    page: redo_page,
                    data: self.to_bytes()?,
                },
                pasted: Vec::new(),
                stays,
                note,
            },
        };
        self.undo.truncate(depth);
        self.undo.push(merged);
        if one_page.is_none() {
            self.changed(None)?;
        }
        Ok(true)
    }

    /// Say which page undo and redo of the newest step show; `None` for a change that
    /// belongs to no page, so that the page being looked at stays.
    pub fn set_last_step_page(&mut self, shown: Option<usize>) {
        let Some(step) = self.undo.last_mut() else {
            return;
        };
        step.stays = shown.is_none();
        if let Some(shown) = shown {
            // only a whole-file step: a page step's number says which page it restores
            for snapshot in [&mut step.before, &mut step.after] {
                if let Snapshot::File { page, .. } = snapshot {
                    *page = shown;
                }
            }
        }
    }

    /// Whether the next undo leaves the shown page alone.
    pub fn undo_keeps_page(&self) -> bool {
        self.undo.last().is_some_and(|step| step.stays)
    }

    /// Whether the next redo leaves the shown page alone.
    pub fn redo_keeps_page(&self) -> bool {
        self.redo.last().is_some_and(|step| step.stays)
    }

    /// Undo the last change and say which page to show.
    pub fn undo(&mut self) -> Result<Option<usize>> {
        let Some(mut step) = self.undo.pop() else {
            return Ok(None);
        };
        self.take_out(step.before.page(), &mut step.pasted)?;
        self.restore(&step.before)?;
        let page = step.before.page();
        let only = step.before.only_page();
        self.redo.push(step);
        self.changed(only)?;
        Ok(Some(page))
    }

    /// Do the last undone change again and say which page to show.
    pub fn redo(&mut self) -> Result<Option<usize>> {
        let Some(mut step) = self.redo.pop() else {
            return Ok(None);
        };
        self.put_back(step.after.page(), &mut step.pasted)?;
        self.restore(&step.after)?;
        let page = step.after.page();
        let only = step.after.only_page();
        self.undo.push(step);
        self.changed(only)?;
        Ok(Some(page))
    }

    /// Take the resources a step added out of its page, and out of the file when nothing
    /// else uses them. The step keeps a copy of each for [`Self::put_back`].
    fn take_out(&mut self, page: usize, pasted: &mut [Pasted]) -> Result<()> {
        for item in pasted {
            let surface = self.editor(page)?.model_mut();
            item.resource = surface.remove_pasted(item.category, &item.name);
        }
        Ok(())
    }

    /// Put the resources of an undone step back on its page.
    fn put_back(&mut self, page: usize, pasted: &mut [Pasted]) -> Result<()> {
        for item in pasted {
            if let Some(resource) = item.resource.take() {
                let surface = self.editor(page)?.model_mut();
                surface.put_back(item.category, &item.name, &resource);
            }
        }
        Ok(())
    }

    /// The state of one page: its content stream bytes and its own page boxes.
    fn snapshot(&mut self, page: usize) -> Result<Snapshot> {
        let boxes = self.file.page_boxes(page)?;
        let content = self.editor(page)?.data().to_vec();
        Ok(Snapshot::Page {
            page,
            content,
            boxes,
        })
    }

    /// Put a snapshot back. A whole-file one reloads the file and drops every editor.
    fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        match snapshot {
            Snapshot::Page {
                page,
                content,
                boxes,
            } => {
                self.file.set_page_boxes(*page, boxes)?;
                let editor = self.editor(*page)?;
                if editor.data() != content.as_slice() {
                    editor
                        .restore(content.clone())
                        .map_err(FileError::Content)?;
                }
                Ok(())
            }
            Snapshot::File { data, .. } => {
                // the editors point into the file that is about to go away (Invariant 5)
                self.drop_editors();
                self.file.reload(data)
            }
        }
    }

    // ------------------------------------------------------------------ page operations

    /// Run one change to the file as a whole as a single undo step.
    ///
    /// `change` says which page to show afterwards. On failure the document is put back
    /// as it was and the error is passed on. Every page editor is dropped around the
    /// change, because page indices may move.
    pub fn page_op<F>(&mut self, page: usize, change: F) -> Result<usize>
    where
        F: FnOnce(&PdfFile) -> Result<usize>,
    {
        self.commit();
        let before = Snapshot::File {
            page,
            data: self.file.to_bytes()?,
        };
        self.drop_editors();
        let focus = match change(&self.file) {
            Ok(focus) => focus,
            Err(error) => {
                self.restore(&before)?;
                return Err(error);
            }
        };
        self.drop_editors();
        let after = Snapshot::File {
            page: focus,
            data: self.file.to_bytes()?,
        };
        if let (Snapshot::File { data: old, .. }, Snapshot::File { data: new, .. }) =
            (&before, &after)
            && old == new
        {
            return Ok(focus); // nothing changed: no undo step
        }
        let note = Note::new(self.author, "page change".to_owned());
        self.undo.push(Step {
            before,
            after,
            pasted: Vec::new(),
            stays: false,
            note,
        });
        self.redo.clear();
        self.changed(None)?;
        Ok(focus)
    }

    /// Add `count` empty pages before `at`.
    pub fn insert_blank(&mut self, at: usize, page: BlankPage, count: usize) -> Result<usize> {
        let focus = at.min(self.page_count().saturating_sub(1));
        self.page_op(focus, |file| {
            file.insert_blank(at, page, count)?;
            Ok(at)
        })
    }

    /// Add pages of another file before `at`.
    pub fn insert_pages_from(
        &mut self,
        at: usize,
        source: &PdfFile,
        pages: &[usize],
    ) -> Result<usize> {
        let focus = at.min(self.page_count().saturating_sub(1));
        self.page_op(focus, |file| {
            file.insert_pages_from(at, source, pages)?;
            Ok(at)
        })
    }

    /// Add pages of a file on disk before `at`. `pages` of `None` takes all of them.
    pub fn insert_file(
        &mut self,
        at: usize,
        path: impl AsRef<Path>,
        pages: Option<&[usize]>,
        password: &str,
    ) -> Result<usize> {
        let data = std::fs::read(path.as_ref())?;
        let source = PdfFile::open_with_password(&self.workspace, &data, password)?;
        let all: Vec<usize> = (0..source.page_count()).collect();
        let chosen = pages.unwrap_or(&all).to_vec();
        self.insert_pages_from(at, &source, &chosen)
    }

    /// Remove pages. At least one page has to be left.
    pub fn delete_pages(&mut self, pages: &[usize]) -> Result<usize> {
        let first = pages.iter().copied().min().unwrap_or(0);
        let chosen = pages.to_vec();
        self.page_op(first, move |file| {
            file.delete_pages(&chosen)?;
            Ok(first.min(file.page_count().saturating_sub(1)))
        })
    }

    /// Put a copy of a page right after it.
    pub fn duplicate_page(&mut self, page: usize) -> Result<usize> {
        self.page_op(page, |file| {
            file.duplicate_page(page)?;
            Ok(page + 1)
        })
    }

    /// Move a page to another index.
    pub fn move_page(&mut self, page: usize, to: usize) -> Result<usize> {
        self.page_op(page, |file| {
            file.move_page(page, to)?;
            Ok(to)
        })
    }

    /// Turn pages by `delta` degrees on top of the rotation they have.
    pub fn rotate_pages(&mut self, pages: &[usize], delta: i64) -> Result<usize> {
        let first = pages.first().copied().unwrap_or(0);
        let chosen = pages.to_vec();
        self.page_op(first, move |file| {
            file.rotate_pages(&chosen, delta)?;
            Ok(first)
        })
    }

    /// Set the size and rotation of pages, and what happens to the content on them.
    pub fn set_page_setup(&mut self, pages: &[usize], setup: PageSetup) -> Result<usize> {
        let first = pages.first().copied().unwrap_or(0);
        let chosen = pages.to_vec();
        self.page_op(first, move |file| {
            file.set_page_setup(&chosen, &setup)?;
            Ok(first)
        })
    }

    /// Set the page box, the content box and the rotation of pages outright.
    pub fn set_layout(
        &mut self,
        pages: &[usize],
        media: [f64; 4],
        crop: Option<[f64; 4]>,
        rotation: i64,
    ) -> Result<usize> {
        let first = pages.first().copied().unwrap_or(0);
        let chosen = pages.to_vec();
        self.page_op(first, move |file| {
            file.set_layout(&chosen, media, crop, rotation)?;
            Ok(first)
        })
    }

    /// The document information fields, every one of them, missing ones empty.
    pub fn info(&self) -> BTreeMap<InfoField, String> {
        self.file.info()
    }

    /// Change information fields, as one undo step. An empty value removes a field.
    ///
    /// Returns whether anything changed; setting a field to what it already says is not
    /// a change, as in the Python original.
    pub fn set_info(&mut self, values: &[(InfoField, String)]) -> Result<bool> {
        let current = self.info();
        if values
            .iter()
            .all(|(field, value)| current.get(field) == Some(value))
        {
            return Ok(false);
        }
        let chosen = values.to_vec();
        let before = self.version;
        self.page_op(0, move |file| {
            file.set_info(&chosen)?;
            Ok(0)
        })?;
        let changed = self.version != before;
        if changed {
            self.set_last_step_page(None);
        }
        Ok(changed)
    }

    /// Every form field of the document (empty without a form).
    pub fn form_fields(&self) -> Vec<pdftouch_pdf::FormField> {
        self.file.form_fields()
    }

    /// Fill in form fields by name, as one undo step; all or none. Undo and redo show the
    /// page of the first of these fields.
    pub fn fill_form(&mut self, values: &[(String, pdftouch_pdf::FormValue)]) -> Result<bool> {
        let chosen = values.to_vec();
        let before = self.version;
        self.page_op(0, move |file| {
            file.fill_form(&chosen)?;
            Ok(0)
        })?;
        let changed = self.version != before;
        if changed {
            let fields = self.form_fields();
            let page = values.iter().find_map(|(name, _)| {
                let field = fields.iter().find(|field| field.name == *name)?;
                field.widgets.iter().find_map(|widget| widget.page)
            });
            self.set_last_step_page(page);
        }
        Ok(changed)
    }

    /// Write the given pages to a new file. The open document is not changed.
    pub fn extract_pages(&mut self, pages: &[usize], path: impl AsRef<Path>) -> Result<()> {
        let data = self.extract_pages_bytes(pages)?;
        std::fs::write(path.as_ref(), &data)?;
        Ok(())
    }

    /// The bytes of a new file of these pages (indices from 0), as `extract_pages` writes it.
    pub fn extract_pages_bytes(&mut self, pages: &[usize]) -> Result<Vec<u8>> {
        self.commit();
        let mut out = self.file.extract_pages(pages)?;
        let mut data = Vec::new();
        out.save_to(&mut data)?;
        Ok(data)
    }

    // ------------------------------------------------------------------ saving

    /// Write the document to `path`, or back to the file it was opened from.
    pub fn save(&mut self, path: Option<&Path>) -> Result<()> {
        let target = match path.or(self.path.as_deref()) {
            Some(path) => path.to_path_buf(),
            None => return Err(FileError::NoPath),
        };
        self.commit();
        self.file.save_path(&target)?;
        self.path = Some(target);
        self.dirty = false;
        Ok(())
    }

    /// Count the document as saved: its picture was written somewhere other than the file.
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    /// Count the document as having changes that are not saved (a new document made of a
    /// picture, which has no file yet).
    pub fn mark_unsaved(&mut self) {
        self.dirty = true;
    }

    // ------------------------------------------------------------------ bookkeeping

    /// Tell the renderer, bump the counters and mark the document changed.
    ///
    /// `page` is the page that changed (others that share its content follow); `None` means any page may have.
    fn changed(&mut self, page: Option<usize>) -> Result<()> {
        self.commit();
        // all pages, not only this one: pages may share a content stream
        self.kinds.clear();
        match page {
            Some(page) => {
                let mut followed = true;
                for page in std::iter::once(page).chain(self.sharing_content(page)) {
                    followed = followed && self.viewer.page_changed(page, &self.file);
                    *self.page_versions.entry(page).or_insert(0) += 1;
                }
                if !followed {
                    // the renderer could not follow one page on its own: everything reloads,
                    // but only these pages' content did change, so only their versions move
                    self.viewer.file_changed(&self.file);
                }
            }
            None => {
                // the per-page counters are left where they are: the epoch already makes
                // every key different, and the Python original keeps them too
                self.viewer.file_changed(&self.file);
                self.epoch += 1;
            }
        }
        self.dirty = true;
        self.version += 1;
        Ok(())
    }

    /// The other pages that draw one of this page's content streams, and so change with it.
    fn sharing_content(&self, page: usize) -> Vec<usize> {
        let shared = self.file.shared();
        let file = shared.borrow();
        let pages = file.get_pages();
        let Some(id) = pages.values().nth(page) else {
            return Vec::new();
        };
        let streams = file.get_page_contents(*id);
        pages
            .values()
            .enumerate()
            .filter(|(other, id)| {
                *other != page
                    && file
                        .get_page_contents(**id)
                        .iter()
                        .any(|stream| streams.contains(stream))
            })
            .map(|(other, _)| other)
            .collect()
    }
}

/// A file of one empty page, which is what a new document starts as.
fn empty_file(page: BlankPage) -> lopdf::Document {
    let mut file = lopdf::Document::with_version("1.7");
    let pages_id = file.new_object_id();
    let content = file.add_object(lopdf::Object::Stream(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        Vec::new(),
    )));
    let mut dict = lopdf::Dictionary::new();
    dict.set("Type", lopdf::Object::Name(b"Page".to_vec()));
    dict.set("Parent", lopdf::Object::Reference(pages_id));
    dict.set("MediaBox", pdftouch_pdf::convert::box_array(page.media));
    if let Some(crop) = page.crop {
        dict.set("CropBox", pdftouch_pdf::convert::box_array(crop));
    }
    dict.set(
        "Resources",
        lopdf::Object::Dictionary(lopdf::Dictionary::new()),
    );
    dict.set("Contents", lopdf::Object::Reference(content));
    let page_id = file.add_object(lopdf::Object::Dictionary(dict));
    let mut tree = lopdf::Dictionary::new();
    tree.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
    tree.set(
        "Kids",
        lopdf::Object::Array(vec![lopdf::Object::Reference(page_id)]),
    );
    tree.set("Count", lopdf::Object::Integer(1));
    file.objects
        .insert(pages_id, lopdf::Object::Dictionary(tree));
    let mut catalog = lopdf::Dictionary::new();
    catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", lopdf::Object::Reference(pages_id));
    let catalog_id = file.add_object(lopdf::Object::Dictionary(catalog));
    file.trailer
        .set("Root", lopdf::Object::Reference(catalog_id));
    file
}
