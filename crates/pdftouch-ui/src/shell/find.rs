//! The two modes of the window, and finding text.
//!
//! The window opens in **View** mode: pages can be read, searched and moved through, but
//! nothing on them can be selected or changed. **Edit** mode brings back the editing tools.
//! Every open document has its own mode: Edit on one tab leaves the others in View.
//!
//! Finding is PDFium's text search, run over every page of the current document when the
//! search is started; the hits are kept until the document or the search changes.

use pdftouch_core::clipboard::DocumentId;
use pdftouch_core::interpreter::ObjectData;
use pdftouch_pdfium::{FindOptions, FindPattern};

use super::Shell;

/// Whether the window lets the pages be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Reading: nothing can be selected or edited.
    #[default]
    View,
    /// Editing: the object tools, selection and page commands.
    Edit,
}

impl Mode {
    /// The text a button for the *other* mode shows.
    pub fn switch_label(self) -> &'static str {
        match self {
            Self::View => "Edit",
            Self::Edit => "View",
        }
    }
}

/// Past this many hits in one document the search stops: a one-letter query on a long
/// book is not a search anybody wants the answer to.
pub const MAX_TOTAL_HITS: usize = 5_000;

/// One place the text was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The page, counted from zero.
    pub page: usize,
    /// The boxes the hit covers (one per line piece), `[left, bottom, right, top]` in points.
    pub rects: Vec<[f64; 4]>,
}

/// The state of the search of the current document.
#[derive(Debug, Default)]
pub struct Find {
    /// What was searched for.
    query: String,
    /// How `query` was read.
    options: FindOptions,
    /// The document it was searched in.
    document: Option<DocumentId>,
    /// Every hit, in page order.
    hits: Vec<Hit>,
    /// The hit that is shown as the current one.
    current: Option<usize>,
}

impl Shell {
    /// The mode of the document being shown; with nothing open, the mode new documents get.
    pub fn mode(&self) -> Mode {
        self.current().map_or(self.mode, |open| open.mode)
    }

    /// Change the mode of the document being shown (the others keep theirs); with nothing
    /// open, the mode new documents get. Going back to View drops the selection and the tool
    /// in hand.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode() == mode {
            return;
        }
        // an open form field is written before the mode changes; selected text is dropped
        self.form_commit();
        self.text_clear();
        match self.current_mut() {
            Some(open) => open.mode = mode,
            None => self.mode = mode,
        }
        // the pages may change in Edit mode, so what was found may no longer be there
        self.find = Find::default();
        self.settle_mode();
        self.say(match mode {
            Mode::View => "View mode: pages can be read and searched.",
            Mode::Edit => "Edit mode: select objects, or pick a tool.",
        });
    }

    /// Put the window's state in line with the mode of the document now shown: a document
    /// that is only read has no selection, no tool in hand and no Edit Object request.
    pub(super) fn settle_mode(&mut self) {
        if self.mode() == Mode::View {
            self.deselect();
            self.tools.tool = super::tools::Tool::Select;
            self.tools.wanted = None;
            self.edit_wanted = false;
        }
    }

    /// Search the current document for `query` and show the first hit at or after the
    /// page being shown. An empty query clears the search.
    ///
    /// `options` say how the query is read (Python's `SearchOptions`); a regular
    /// expression that does not parse is said so in the status line and finds nothing.
    pub fn find(&mut self, query: &str, options: FindOptions) {
        self.find = Find::default();
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let Ok(pattern) = FindPattern::new(query, options) else {
            self.say(format!("\"{query}\" is not a valid regular expression."));
            return;
        };
        let Some(open) = self.current_mut() else {
            return;
        };
        let document = open.document.id();
        let from = open.page;
        let count = open.document.page_count();
        let mut hits = Vec::new();
        let mut capped = false;
        {
            let (viewer, _) = open.document.viewer_and_file();
            if let Some(viewer) = viewer.pdfium() {
                'pages: for page in 0..count {
                    for rects in viewer.find_pattern(page, &pattern) {
                        if hits.len() >= MAX_TOTAL_HITS {
                            capped = true;
                            break 'pages;
                        }
                        hits.push(Hit { page, rects });
                    }
                }
            }
        }
        let current = hits
            .iter()
            .position(|hit| hit.page >= from)
            .or(if hits.is_empty() { None } else { Some(0) });
        let found = hits.len();
        self.find = Find {
            query: query.to_owned(),
            options,
            document: Some(document),
            hits,
            current,
        };
        self.show_current_hit();
        self.say(match (found, capped) {
            (0, _) => format!("\"{query}\" was not found."),
            (1, _) => "1 match.".to_owned(),
            (n, true) => format!("{n}+ matches (the search stops there)."),
            (n, false) => format!("{n} matches."),
        });
    }

    /// Go to the next (`step > 0`) or previous hit, wrapping round.
    pub fn find_step(&mut self, step: isize) {
        if !self.find_is_current() || self.find.hits.is_empty() {
            return;
        }
        let length = self.find.hits.len() as isize;
        let at = self.find.current.map_or(-1, |at| at as isize);
        let next = if at < 0 && step < 0 {
            length - 1
        } else {
            (at + step).rem_euclid(length)
        };
        self.find.current = Some(next as usize);
        self.show_current_hit();
        self.say(format!("Match {} of {}.", next + 1, length));
    }

    /// How the last search read its query.
    pub fn find_options(&self) -> FindOptions {
        self.find.options
    }

    /// What Ctrl+F starts searching for (Python's `show_find`): in Edit mode, the text of the
    /// one selected text object, when it is a single short line.
    pub fn find_seed(&mut self) -> Option<String> {
        let [index] = *self.selection() else {
            return None;
        };
        if self.mode() != Mode::Edit {
            return None;
        }
        let (page, open) = self.require_mut().ok()?;
        let object = open.document.editor(page).ok()?.object(index).ok()?;
        let ObjectData::Text(text) = &object.data else {
            return None;
        };
        let line = text.text.trim();
        (!line.is_empty() && !line.contains('\n') && line.chars().count() < 80)
            .then(|| line.to_owned())
    }

    /// What was last searched for.
    pub fn find_query(&self) -> &str {
        &self.find.query
    }

    /// How many hits the search of this document found, and which one is current (from 1).
    pub fn find_progress(&self) -> Option<(usize, usize)> {
        if !self.find_is_current() || self.find.query.is_empty() {
            return None;
        }
        Some((
            self.find.current.map_or(0, |at| at + 1),
            self.find.hits.len(),
        ))
    }

    /// The hits on the page being shown, each with whether it is the current one.
    pub fn find_marks(&self) -> Vec<(bool, Vec<[f64; 4]>)> {
        let Some(page) = self.current().map(|open| open.page) else {
            return Vec::new();
        };
        if !self.find_is_current() {
            return Vec::new();
        }
        self.find
            .hits
            .iter()
            .enumerate()
            .filter(|(_, hit)| hit.page == page)
            .map(|(index, hit)| (self.find.current == Some(index), hit.rects.clone()))
            .collect()
    }

    /// Forget the search.
    pub fn find_clear(&mut self) {
        self.find = Find::default();
    }

    /// Whether the search belongs to the document being shown.
    fn find_is_current(&self) -> bool {
        self.find.document.is_some()
            && self.find.document == self.current().map(|open| open.document.id())
    }

    /// Turn to the page of the current hit.
    fn show_current_hit(&mut self) {
        if let Some(hit) = self.find.current.and_then(|at| self.find.hits.get(at)) {
            let page = hit.page;
            self.go_page(page);
        }
    }
}
