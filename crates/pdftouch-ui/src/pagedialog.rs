//! The page dialogs of the Document menu: what they ask and what they do with the answer.
//!
//! One window type with a kind: they all ask the same few things — which pages, which
//! number, which place — and hand the answer to [`Shell`], which does the work and says what
//! happened. A refusal is shown inside the window, which stays open. No window library is
//! known here; `dialogs` draws it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::filedialog::{FileDialogs, FileFilter};
use crate::printjob::Raster;
use crate::shell::{BoxLayout, Position, Scope, Shell, SourceFile};

/// The longest side of the import preview, in pixels.
pub const PREVIEW_SIDE: f64 = 500.0;

/// Gives every Import window a number of its own, so that pictures kept for one file are not
/// shown for another.
static SERIAL: AtomicU64 = AtomicU64::new(0);

/// What a page window is for.
#[derive(Debug, Clone, PartialEq)]
pub enum PageKind {
    /// Document > Delete Pages.
    Delete,
    /// Document > Rotate Pages.
    Rotate,
    /// Document > Export Page(s).
    Export,
    /// Document > Layout.
    Layout,
    /// Document > Insert Page.
    Insert,
    /// Document > Move Page.
    Move,
    /// Document > Import Page(s): the file chosen and what it holds.
    Import(PathBuf, SourceFile),
}

/// Which of the three page choices is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The page on screen.
    Current,
    /// Every page.
    All,
    /// The pages typed in the range field.
    Range,
}

/// A box as the window edits it: left, bottom, width, height, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxFields(pub [f64; 4]);

impl BoxFields {
    /// The labels of the four fields, in order.
    pub const LABELS: [&'static str; 4] = ["Left margin:", "Bottom margin:", "Width:", "Height:"];

    /// The fields of a box given by its corners (left, bottom, right, top).
    pub fn of(corners: [f64; 4]) -> Self {
        let [left, bottom, right, top] = corners;
        Self([left, bottom, right - left, top - bottom])
    }

    /// The corners (left, bottom, right, top) the fields describe.
    pub fn corners(self) -> [f64; 4] {
        let [left, bottom, width, height] = self.0;
        [left, bottom, left + width, bottom + height]
    }

    /// The range a field may be given: margins either way, sizes from one point up.
    pub fn range(field: usize) -> std::ops::RangeInclusive<f64> {
        if field >= 2 {
            1.0..=14_400.0
        } else {
            -14_400.0..=14_400.0
        }
    }
}

/// A page window and what has been entered in it.
#[derive(Debug, Clone)]
pub struct PageDialog {
    /// What the window is for.
    pub kind: PageKind,
    /// The page on screen when it opened, from zero.
    pub page: usize,
    /// How many pages the document has.
    pub count: usize,
    /// Which of the page choices is on.
    pub choice: Choice,
    /// What is typed in the range field.
    pub range: String,
    /// Rotate: the turn chosen.
    pub degrees: i64,
    /// Move: the new place, from one.
    pub target: usize,
    /// Insert and Import: before or after the current page.
    pub position: Position,
    /// The page box as typed.
    pub media: BoxFields,
    /// The content box as typed.
    pub content: BoxFields,
    /// Layout: the page rotation chosen.
    pub rotation: i64,
    /// What the last try was refused for.
    pub error: Option<String>,
    /// Import: the page shown (from one).
    pub preview_page: usize,
    /// Import: tells this window's pictures from another window's.
    pub serial: u64,
}

impl PageDialog {
    /// A window of this kind for the page on screen, filled from what the page has now.
    pub fn new(kind: PageKind, shell: &mut Shell) -> Option<Self> {
        let open = shell.current()?;
        let (page, count) = (open.page, open.document.page_count());
        let layout = shell.page_box_layout().unwrap_or(BoxLayout {
            media: [0.0, 0.0, 595.276, 841.89],
            crop: None,
            rotation: 0,
        });
        Some(Self {
            kind,
            page,
            count,
            choice: Choice::Current,
            range: String::new(),
            degrees: 90,
            target: page + 1,
            position: Position::Before,
            media: BoxFields::of(layout.media),
            content: BoxFields::of(layout.crop.unwrap_or(layout.media)),
            rotation: layout.rotation,
            error: None,
            preview_page: 1,
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// The window's title.
    pub fn title(&self) -> &'static str {
        match self.kind {
            PageKind::Delete => "Delete Pages",
            PageKind::Rotate => "Rotate Pages",
            PageKind::Export => "Export Page(s)",
            PageKind::Layout => "Layout",
            PageKind::Insert => "New page attribute",
            PageKind::Move => "Move Page",
            PageKind::Import(..) => "Import Page(s)",
        }
    }

    /// The text of the button that carries the answer out.
    pub fn ok_text(&self) -> &'static str {
        match self.kind {
            PageKind::Delete => "Delete",
            PageKind::Rotate => "Rotate",
            PageKind::Export => "Continue",
            PageKind::Move => "Move",
            PageKind::Insert => "Insert",
            PageKind::Import(..) => "Import",
            PageKind::Layout => "OK",
        }
    }

    /// The pages the window's choice names.
    pub fn scope(&self) -> Scope {
        match self.choice {
            Choice::Current => Scope::Current,
            Choice::All => Scope::All,
            Choice::Range => Scope::Range(self.range.clone()),
        }
    }

    /// Something was typed in the range field: the range is the choice.
    pub fn range_typed(&mut self) {
        self.choice = Choice::Range;
    }

    /// "Page size is content size".
    pub fn content_is_page(&mut self) {
        self.content = self.media;
    }

    /// The preview page kept within the file.
    pub fn clamp_preview(&mut self, pages: usize) -> usize {
        let last = pages.max(1);
        self.preview_page = self.preview_page.clamp(1, last);
        last
    }

    /// The pixels of one page of the file to import, `None` when it cannot be drawn.
    pub fn preview(
        &self,
        shell: &Shell,
        path: &std::path::Path,
        source: &SourceFile,
        page: usize,
    ) -> Option<Raster> {
        let bitmap =
            shell.source_preview(path, &source.password, page.checked_sub(1)?, PREVIEW_SIDE)?;
        Some(Raster::of(&bitmap))
    }

    /// Carry the answer out; `true` when the window is done.
    pub fn apply(&mut self, shell: &mut Shell, file_dialogs: Option<&dyn FileDialogs>) -> bool {
        let outcome = match self.kind.clone() {
            PageKind::Delete => shell.delete_pages(&self.scope()),
            PageKind::Rotate => shell.rotate_pages(&self.scope(), self.degrees),
            PageKind::Move => shell.move_page(self.target.saturating_sub(1)),
            PageKind::Export => match self.export_target(shell, file_dialogs) {
                Some(path) => shell.export_pages(&self.scope(), &path),
                None => return false, // the file dialog was cancelled: stay here
            },
            PageKind::Insert => {
                let media = self.media.corners();
                let crop = self.crop();
                shell.insert_blank_page(self.position, media, crop)
            }
            PageKind::Layout => {
                let layout = BoxLayout {
                    media: self.media.corners(),
                    crop: self.crop(),
                    rotation: self.rotation,
                };
                shell.set_page_layout(&self.scope(), &layout)
            }
            PageKind::Import(path, source) => {
                let password = source.password.clone();
                let pages = match self.choice {
                    Choice::Range => {
                        match Scope::Range(self.range.clone()).pages(0, source.pages) {
                            Ok(pages) => Some(pages),
                            Err(error) => {
                                self.error = Some(error);
                                return false;
                            }
                        }
                    }
                    _ => None,
                };
                shell.import_pages(&path, pages.as_deref(), self.position, &password)
            }
        };
        match outcome {
            Ok(said) => {
                shell.say(said);
                true
            }
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    /// The content box, or `None` when it is the page box (no `/CropBox` is written).
    pub fn crop(&self) -> Option<[f64; 4]> {
        let (media, crop) = (self.media.corners(), self.content.corners());
        let same = media.iter().zip(&crop).all(|(a, b)| (a - b).abs() < 1e-6);
        (!same).then_some(crop)
    }

    /// Ask where the exported pages go.
    fn export_target(
        &self,
        shell: &Shell,
        file_dialogs: Option<&dyn FileDialogs>,
    ) -> Option<PathBuf> {
        let open = shell.current()?;
        let directory = open.document.path().and_then(|path| path.parent());
        let file_name = open
            .document
            .path()
            .map(|path| {
                let stem = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!("{stem}_pages.pdf")
            })
            .unwrap_or_else(|| "Untitled_pages.pdf".to_owned());
        let filters = [FileFilter {
            name: "PDF documents",
            extensions: &["pdf"],
        }];
        let mut path = file_dialogs?.save_file(directory, Some(&file_name), &filters)?;
        if path
            .extension()
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("pdf"))
        {
            path.as_mut_os_string().push(".pdf");
        }
        Some(path)
    }
}

/// How a rotation reads in the list.
pub fn degrees_text(degrees: i64) -> &'static str {
    match degrees {
        90 => "90° clockwise",
        -90 => "90° counterclockwise",
        _ => "180°",
    }
}
