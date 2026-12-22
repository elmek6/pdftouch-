//! The page dialogs' work: which pages, then delete, rotate, move, import, export and lay out.
//!
//! The windows ask for numbers and a choice of pages; this module turns that into the
//! document layer's calls, each one an undo step, and says what happened.

use std::path::Path;

use pdftouch_core::pagerange::parse_page_range;
use pdftouch_doc::Document;
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{PdfFile, PdfWorkspace};

use super::{OpenError, Outcome, Shell, normal, said};
use crate::render::Render;

/// Which pages a dialog's "Pages" box chose.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    /// The page on screen.
    #[default]
    Current,
    /// Every page.
    All,
    /// What was typed: `1-3, 5, 8-`.
    Range(String),
}

impl Scope {
    /// The chosen pages as zero-based indices, or what is wrong with the range.
    pub fn pages(&self, current: usize, count: usize) -> Result<Vec<usize>, String> {
        match self {
            Self::Current => Ok(vec![current]),
            Self::All => Ok((0..count).collect()),
            Self::Range(text) => parse_page_range(text, count).map_err(|error| error.to_string()),
        }
    }
}

/// Where imported or new pages go, relative to the page on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Position {
    /// Before the current page.
    #[default]
    Before,
    /// After the current page.
    After,
}

impl Position {
    /// The index the pages are inserted at.
    pub fn index(self, current: usize) -> usize {
        match self {
            Self::Before => current,
            Self::After => current + 1,
        }
    }
}

/// A page's boxes and turn, in points and degrees: what Document > Layout shows and sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxLayout {
    /// `[left, bottom, right, top]` of the page.
    pub media: [f64; 4],
    /// The content box, `None` when it is the page box.
    pub crop: Option<[f64; 4]>,
    /// The page's `/Rotate`: 0, 90, 180 or 270.
    pub rotation: i64,
}

/// What a file to import holds, for the Import window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Its pages.
    pub pages: usize,
    /// The password that opened it (`""` when it is not locked).
    pub password: String,
}

impl Shell {
    /// The pages `scope` chooses in the current document.
    fn scoped(&self, scope: &Scope) -> Result<Vec<usize>, String> {
        let open = self.current().ok_or("No document is open.")?;
        scope.pages(open.page, open.document.page_count())
    }

    /// Where the reader is after a page operation: on `page`, nothing selected.
    pub(super) fn land_on(&mut self, page: usize) {
        if let Some(open) = self.current_mut() {
            open.selection.clear();
            open.page = page.min(open.document.page_count().saturating_sub(1));
        }
    }

    /// Delete the chosen pages. At least one page has to stay.
    pub fn delete_pages(&mut self, scope: &Scope) -> Outcome {
        let pages = self.scoped(scope)?;
        let open = self.current_mut().ok_or("No document is open.")?;
        let focus = open.document.delete_pages(&pages).map_err(said)?;
        self.land_on(focus);
        Ok(format!(
            "{} deleted (Ctrl+Z undoes it).",
            count_of(pages.len())
        ))
    }

    /// Turn the chosen pages by 90, -90 or 180 degrees.
    pub fn rotate_pages(&mut self, scope: &Scope, delta: i64) -> Outcome {
        let pages = self.scoped(scope)?;
        let open = self.current_mut().ok_or("No document is open.")?;
        let focus = open.document.rotate_pages(&pages, delta).map_err(said)?;
        self.land_on(focus);
        Ok(format!(
            "{} rotated (Ctrl+Z undoes it).",
            count_of(pages.len())
        ))
    }

    /// Move the current page to a place in the order, counted from zero.
    pub fn move_page(&mut self, to: usize) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().ok_or("No document is open.")?;
        let last = open.document.page_count().saturating_sub(1);
        let to = to.min(last);
        if to == page {
            return Ok("The page stays where it is.".to_owned());
        }
        let focus = open.document.move_page(page, to).map_err(said)?;
        self.land_on(focus);
        Ok(format!(
            "Page {} moved to position {} (Ctrl+Z undoes it).",
            page + 1,
            to + 1
        ))
    }

    /// Save the chosen pages as a new file. The open document does not change.
    pub fn export_pages(&mut self, scope: &Scope, path: &Path) -> Outcome {
        let pages = self.scoped(scope)?;
        let open = self.current_mut().ok_or("No document is open.")?;
        if open
            .document
            .path()
            .is_some_and(|own| normal(own) == normal(path))
        {
            return Err("Cannot overwrite the open document; choose another name.".to_owned());
        }
        open.document.extract_pages(&pages, path).map_err(said)?;
        Ok(format!(
            "{} saved: {}",
            count_of(pages.len()),
            path.display()
        ))
    }

    /// How many pages a file has, for the Import window. A locked file asks for its password.
    pub fn inspect_pdf(&self, path: &Path, password: &str) -> Result<SourceFile, OpenError> {
        let data = std::fs::read(path)
            .map_err(|error| OpenError::Failed(format!("{}: {error}", path.display())))?;
        let workspace = PdfWorkspace::new();
        let file =
            PdfFile::open_with_password(&workspace, &data, password).map_err(OpenError::of)?;
        Ok(SourceFile {
            pages: file.page_count(),
            password: password.to_owned(),
        })
    }

    /// A small picture of one page (counted from zero) of a file to import, its longest side
    /// about `longest` pixels. `None` without pdfium.dll or when the page cannot be drawn.
    pub fn source_preview(
        &self,
        path: &Path,
        password: &str,
        page: usize,
        longest: f64,
    ) -> Option<pdftouch_pdfium::Bitmap> {
        let data = std::fs::read(path).ok()?;
        let mut document = Document::open_with(
            &self.workspace,
            &data,
            password,
            Render::of(&data, password),
        )
        .ok()?;
        if page >= document.page_count() {
            return None;
        }
        let (viewer, file) = document.viewer_and_file();
        let viewer = viewer.pdfium()?;
        let (width, height) = viewer.page_size(page, file);
        let side = width.max(height);
        if !(side.is_finite() && side > 0.0) {
            return None;
        }
        Some(viewer.render(page, longest / side, false, file))
    }

    /// Put pages of another file (`None`: all of them) before or after the current page.
    pub fn import_pages(
        &mut self,
        path: &Path,
        pages: Option<&[usize]>,
        position: Position,
        password: &str,
    ) -> Outcome {
        let page = self.require()?;
        let open = self.current_mut().ok_or("No document is open.")?;
        let at = position.index(page);
        let before = open.document.page_count();
        let focus = open
            .document
            .insert_file(at, path, pages, password)
            .map_err(said)?;
        let added = open.document.page_count().saturating_sub(before);
        self.land_on(focus);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(format!(
            "{} imported from {name} (Ctrl+Z undoes it).",
            count_of(added)
        ))
    }

    /// The current page's boxes and turn, as they are written in the file.
    pub fn page_box_layout(&mut self) -> Option<BoxLayout> {
        let page = self.require().ok()?;
        let open = self.current()?;
        let boxes = open.document.file().page_boxes_effective(page).ok()?;
        let rotation = open.document.file().page_rotation(page).ok()?;
        let media = boxes.media.unwrap_or([0.0, 0.0, 595.276, 841.89]);
        Some(BoxLayout {
            media,
            crop: boxes.crop,
            rotation,
        })
    }

    /// Set the boxes and the turn of the chosen pages.
    pub fn set_page_layout(&mut self, scope: &Scope, layout: &BoxLayout) -> Outcome {
        let pages = self.scoped(scope)?;
        let [left, bottom, right, top] = layout.media;
        if !(layout.media.iter().all(|v| v.is_finite()) && right > left && top > bottom) {
            return Err("The page needs a width and a height.".to_owned());
        }
        let open = self.current_mut().ok_or("No document is open.")?;
        let focus = open
            .document
            .set_layout(&pages, layout.media, layout.crop, layout.rotation)
            .map_err(said)?;
        self.land_on(focus);
        Ok(format!(
            "{} changed (Ctrl+Z undoes it).",
            count_of(pages.len())
        ))
    }

    /// Put an empty page of this size before or after the current page.
    pub fn insert_blank_page(
        &mut self,
        position: Position,
        media: [f64; 4],
        crop: Option<[f64; 4]>,
    ) -> Outcome {
        let page = self.require()?;
        let [left, bottom, right, top] = media;
        if !(media.iter().all(|v| v.is_finite()) && right > left && top > bottom) {
            return Err("The page needs a width and a height.".to_owned());
        }
        let blank = match crop {
            Some(crop) => BlankPage::of_box(media).cropped(crop),
            None => BlankPage::of_box(media),
        };
        let open = self.current_mut().ok_or("No document is open.")?;
        let at = position.index(page);
        let focus = open.document.insert_blank(at, blank, 1).map_err(said)?;
        self.land_on(focus);
        Ok("Empty page inserted (Ctrl+Z undoes it).".to_owned())
    }
}

/// "1 page" / "3 pages".
fn count_of(count: usize) -> String {
    if count == 1 {
        "1 page".to_owned()
    } else {
        format!("{count} pages")
    }
}
