//! What the two side panels keep and decide, with no window library: which thumbnails are
//! drawn and when, where the strip scrolls to, what a property row offers and how an edit in
//! progress ends. `panels` draws it.
//!
//! The strip is generic over the picture type, so that every interface keeps its own kind
//! (`egui` a texture, another a bitmap) and shares the bookkeeping.

use std::collections::HashMap;

use pdftouch_core::clipboard::DocumentId;
use pdftouch_core::editor::Rgb as DocColor;
use pdftouch_doc::PageVersion;

use crate::printjob::Raster;
use crate::shell::{Edit, Group, GroupId, Prop, Row, Shell, TEXT_MODES, Value};
use crate::thumbs;

/// How many thumbnails are drawn in one frame, so scrolling a long document stays smooth.
pub const PER_FRAME: usize = 3;

/// What a thumbnail was drawn for.
type Key = (DocumentId, PageVersion);

/// The thumbnail of a page, and what it was drawn for.
#[derive(Debug)]
pub struct Thumb<T> {
    key: Key,
    /// The picture, in the interface's own kind.
    pub image: T,
    /// The size it is shown at, in the interface's pixels (its picture may hold more: see
    /// [`StripState::set_density`]).
    pub size: (usize, usize),
}

/// The thumbnail strip's state between frames.
#[derive(Debug)]
pub struct StripState<T> {
    drawn: HashMap<usize, Thumb<T>>,
    /// The document the thumbnails belong to.
    document: Option<usize>,
    /// The page last scrolled to.
    shown: Option<usize>,
    /// Where to scroll next frame.
    scroll_to: Option<f32>,
    /// Picture pixels to each interface pixel.
    density: f64,
}

impl<T> Default for StripState<T> {
    fn default() -> Self {
        Self {
            drawn: HashMap::new(),
            document: None,
            shown: None,
            scroll_to: None,
            density: 1.0,
        }
    }
}

impl<T> StripState<T> {
    /// An empty strip.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start of a frame: the page count and the current page, or `None` when nothing is open.
    /// Pictures of another document, or of pages that are gone, are dropped.
    pub fn begin(&mut self, shell: &Shell) -> Option<(usize, usize)> {
        let count = shell.page_count();
        let current = shell.current().map(|open| open.page)?;
        if self.document != shell.current_index() {
            self.document = shell.current_index();
            self.drawn.clear();
            self.shown = None;
        }
        self.drawn.retain(|&page, _| page < count);
        Some((count, current))
    }

    /// Draw the thumbnails with `density` picture pixels to each interface pixel (the
    /// screen's scale). A change draws them all again; a density that is not a positive
    /// number is ignored.
    pub fn set_density(&mut self, density: f64) {
        if density.is_finite() && density > 0.0 && density != self.density {
            self.density = density;
            self.drawn.clear();
        }
    }

    /// Where to scroll this frame, once.
    pub fn take_scroll(&mut self) -> Option<f32> {
        self.scroll_to.take()
    }

    /// Draw the page again if what it was drawn for is gone and the frame still has budget.
    /// `make` turns the pixels into the interface's picture.
    pub fn refresh(
        &mut self,
        shell: &mut Shell,
        page: usize,
        budget: &mut usize,
        make: impl FnOnce(&Raster) -> T,
    ) {
        let Some(key) = shell.thumbnail_key(page) else {
            return;
        };
        if self.drawn.get(&page).is_some_and(|thumb| thumb.key == key) || *budget == 0 {
            return;
        }
        let Some(bitmap) = shell.thumbnail_at(page, self.density) else {
            return;
        };
        *budget -= 1;
        let raster = Raster::of(&bitmap);
        let shown = |pixels: usize| ((pixels as f64 / self.density).round() as usize).max(1);
        let size = (shown(raster.width), shown(raster.height));
        self.drawn.insert(
            page,
            Thumb {
                key,
                image: make(&raster),
                size,
            },
        );
    }

    /// Whether the page's thumbnail is drawn for the page as it is now (a page that is not
    /// there owes nothing either).
    pub fn is_fresh(&self, shell: &Shell, page: usize) -> bool {
        shell
            .thumbnail_key(page)
            .is_none_or(|key| self.drawn.get(&page).is_some_and(|thumb| thumb.key == key))
    }

    /// The thumbnail of a page, once drawn.
    pub fn get(&self, page: usize) -> Option<&Thumb<T>> {
        self.drawn.get(&page)
    }

    /// The size a page is shown at: a page not drawn yet is a blank sheet of the usual
    /// proportion.
    pub fn size_of(&self, page: usize) -> (usize, usize) {
        self.get(page).map_or((68, 96), |thumb| thumb.size)
    }

    /// End of a frame: the current page changed, so scroll to it. `true` when a scroll is
    /// waiting and another frame is wanted.
    pub fn arrived(&mut self, current: usize, row: f32, offset: f32, height: f32) -> bool {
        if self.shown == Some(current) {
            return false;
        }
        self.shown = Some(current);
        self.scroll_to = thumbs::offset_to_show(current, row, offset, height);
        self.scroll_to.is_some()
    }
}

/// What a row is being edited with.
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    /// The property edited.
    pub prop: Prop,
    /// What has been typed.
    pub text: String,
    focused: bool,
}

/// What the property list was last showing, so an edit in progress is dropped when the
/// selection or the page changes under it.
#[derive(Debug, Clone, PartialEq)]
struct Context {
    document: Option<usize>,
    page: usize,
    selection: Vec<usize>,
}

/// One entry of a drop-down row.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// What it is called.
    pub label: String,
    /// It is the row's value now.
    pub on: bool,
    /// What choosing it sets.
    pub value: Value,
}

/// The property list's state between frames.
#[derive(Debug, Default)]
pub struct PropertyState {
    /// The row being typed in, if any.
    pub editing: Option<Editing>,
    context: Option<Context>,
    // the groups shown by their heading alone; kept across selections, like egui's
    folded: Vec<GroupId>,
}

impl PropertyState {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start of a frame: an edit in progress is dropped when the document, the page or the
    /// selection is not the one it began in.
    pub fn begin(&mut self, shell: &Shell) {
        let context = Context {
            document: shell.current_index(),
            page: shell.current().map_or(0, |open| open.page),
            selection: shell.selection().to_vec(),
        };
        if self.context.as_ref() != Some(&context) {
            self.editing = None;
            self.context = Some(context);
        }
    }

    /// Whether this property is being typed in.
    pub fn is_editing(&self, prop: Prop) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.prop == prop)
    }

    /// Double click on a text or number row: start typing in it.
    pub fn begin_edit(&mut self, prop: Prop, row: &Row) {
        self.editing = Some(Editing {
            prop,
            text: match &row.value {
                Some(Value::Text(text)) => text.clone(),
                Some(Value::Number(_)) | None => row.shown.clone(),
            },
            focused: false,
        });
    }

    /// `true` once, the first frame of an edit: the box should take the keyboard.
    pub fn take_focus(&mut self) -> bool {
        self.editing
            .as_mut()
            .is_some_and(|editing| !std::mem::replace(&mut editing.focused, true))
    }

    /// The box was drawn: Escape drops the edit, leaving the box applies it. Gives what to
    /// apply, if anything.
    pub fn settle(
        &mut self,
        escape: bool,
        lost_focus: bool,
        numeric: bool,
    ) -> Option<(Prop, Value)> {
        if escape {
            self.editing = None;
            return None;
        }
        if !lost_focus {
            return None;
        }
        let editing = self.editing.take()?;
        let value = if numeric {
            Value::Number(parse_number(&editing.text))
        } else {
            Value::Text(editing.text)
        };
        Some((editing.prop, value))
    }
}

/// What a line of the flat property list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// A group's heading.
    Header,
    /// A row that only informs.
    Info,
    /// A drop-down row.
    Choice,
    /// A colour, picked in the colour window.
    Color,
    /// A text or number row, typed in.
    Typed,
}

/// One line of the property list for an interface that draws a flat list: a heading or a row.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// What kind of line it is.
    pub kind: LineKind,
    /// The heading, or the row's left column.
    pub label: String,
    /// The hover text.
    pub tip: String,
    /// The row's right column.
    pub shown: String,
    /// A colour to draw beside the text.
    pub swatch: Option<DocColor>,
    /// The property, when the row can be edited.
    pub prop: Option<Prop>,
    /// A typed row takes a number, not text.
    pub numeric: bool,
    /// The row is being typed in.
    pub editing: bool,
    /// A heading whose rows are hidden.
    pub folded: bool,
}

impl PropertyState {
    /// The groups as one flat list, the row being typed in marked.
    pub fn lines(&self, groups: &[Group]) -> Vec<Line> {
        let mut lines = Vec::new();
        for group in groups {
            let folded = self.folded.contains(&group.id);
            lines.push(Line {
                kind: LineKind::Header,
                label: group.title.to_owned(),
                tip: String::new(),
                shown: String::new(),
                swatch: None,
                prop: None,
                numeric: false,
                editing: false,
                folded,
            });
            if folded {
                continue;
            }
            for row in &group.rows {
                let kind = match (&row.prop, &row.edit) {
                    (Some(_), Some(Edit::Rotation | Edit::Mode | Edit::Choice(_))) => {
                        LineKind::Choice
                    }
                    (Some(_), Some(Edit::Color)) => LineKind::Color,
                    (Some(_), Some(Edit::Text | Edit::Number)) => LineKind::Typed,
                    _ => LineKind::Info,
                };
                lines.push(Line {
                    kind,
                    label: row.label.clone(),
                    tip: row.tip.clone(),
                    shown: row.shown.clone(),
                    swatch: row.swatch,
                    prop: row.prop,
                    numeric: matches!(row.edit, Some(Edit::Number)),
                    editing: row.prop.is_some_and(|prop| self.is_editing(prop)),
                    folded: false,
                });
            }
        }
        lines
    }

    /// The row behind line `line` of the list [`PropertyState::lines`] makes, if it is a row.
    pub fn row_at<'a>(&self, groups: &'a [Group], line: usize) -> Option<&'a Row> {
        rows_at(groups, &self.folded, line)
    }

    /// A click on line `line`: a heading folds or unfolds its group. Gives whether it was one.
    pub fn toggle(&mut self, groups: &[Group], line: usize) -> bool {
        let mut start = 0;
        for group in groups {
            let folded = self.folded.contains(&group.id);
            if start == line {
                if folded {
                    self.folded.retain(|id| *id != group.id);
                } else {
                    self.folded.push(group.id);
                }
                return true;
            }
            start += 1 + if folded { 0 } else { group.rows.len() };
        }
        false
    }
}

/// The row behind line `line` of the flat list [`PropertyState::lines`] makes when no group is
/// folded, if it is a row.
pub fn row_at(groups: &[Group], line: usize) -> Option<&Row> {
    rows_at(groups, &[], line)
}

fn rows_at<'a>(groups: &'a [Group], folded: &[GroupId], line: usize) -> Option<&'a Row> {
    let mut start = 0;
    for group in groups {
        // the heading is line `start`, the rows (unless folded) follow it
        let first = start + 1;
        let shown = if folded.contains(&group.id) {
            0
        } else {
            group.rows.len()
        };
        if (first..first + shown).contains(&line) {
            return group.rows.get(line - first);
        }
        start = first + shown;
    }
    None
}

/// A typed number. A comma is a decimal point to many people; an unreadable number is let
/// through as not-a-number, which the shell turns into a message.
pub fn parse_number(text: &str) -> f64 {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(f64::NAN)
}

/// What a drop-down row offers, with the entry that is on marked. Rows that are not
/// drop-downs offer nothing.
pub fn choices(row: &Row, edit: &Edit) -> Vec<Choice> {
    let number = match row.value {
        Some(Value::Number(number)) => number,
        _ => 0.0,
    };
    match edit {
        Edit::Rotation => [0, 90, 180, 270]
            .into_iter()
            .map(|degrees| Choice {
                label: format!("{degrees}°"),
                on: (number - f64::from(degrees)).abs() < 0.5,
                value: Value::Number(f64::from(degrees)),
            })
            .collect(),
        Edit::Mode => TEXT_MODES
            .iter()
            .enumerate()
            .map(|(at, name)| Choice {
                label: format!("{at} - {name}"),
                on: (number - at as f64).abs() < 0.5,
                value: Value::Number(at as f64),
            })
            .collect(),
        Edit::Choice(pairs) => {
            let current = match &row.value {
                Some(Value::Text(text)) => text.as_str(),
                _ => "",
            };
            pairs
                .iter()
                .map(|(value, label)| Choice {
                    label: label.clone(),
                    on: value == current,
                    value: Value::Text(value.clone()),
                })
                .collect()
        }
        Edit::Text | Edit::Number | Edit::Color => Vec::new(),
    }
}

/// Apply what the panel collected this frame, saying what happened.
pub fn apply(shell: &mut Shell, applied: Vec<(Prop, Value)>) {
    for (prop, value) in applied {
        let outcome = shell.set_property(prop, value);
        shell.report(outcome);
    }
}
