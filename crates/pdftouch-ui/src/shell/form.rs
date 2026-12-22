//! View mode's own work on the page: filling in a form and selecting text to copy.
//!
//! A fillable form is noticed once per document version (the field list is cached and read
//! again only after a change). A click on a check box or radio button fills it at once and
//! leaves it with the keyboard (Space fills it again); a click on a text box or a list opens it
//! for typing or choosing ([`FieldEdit`]), and the answer is written when it is committed
//! (Enter, or Ctrl+Enter in a box of several lines, Tab, a click elsewhere). Every write goes
//! through `Document::fill_form`, so it is one undo step.
//!
//! Text selection reads the page's characters from PDFium (cached per page and version) and
//! keeps two character indices; the boxes and the text are worked out from them.

use pdftouch_pdf::{FormField, FormFieldKind, FormValue};
use pdftouch_pdfium::PageChar;

use super::{Mode, OpenDoc, Outcome, Shell};

/// The fields of a document, as last read, and the document version they were read at.
#[derive(Debug, Default)]
pub(super) struct FormCache {
    version: Option<u64>,
    fields: Vec<FormField>,
}

/// The field that has the keyboard: a text box or list open for typing or choosing, or a check
/// box or radio button that Space fills.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldEdit {
    /// The field's index in the document's field list.
    pub field: usize,
    /// Which of its boxes.
    pub widget: usize,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: FormFieldKind,
    /// The page of the widget being edited.
    pub page: usize,
    /// The widget's box `[left, bottom, right, top]` in page points.
    pub rect: [f64; 4],
    /// What has been typed or chosen so far.
    pub draft: String,
    /// The choices of a list.
    pub options: Vec<String>,
    /// The most characters a text box takes.
    pub max_len: Option<usize>,
    /// A text box of several lines.
    pub multiline: bool,
}

impl FieldEdit {
    /// Whether it is a text box (otherwise a list to choose from).
    pub fn is_text(&self) -> bool {
        self.kind == FormFieldKind::Text
    }

    /// Whether it is a check box or radio button: nothing is typed or chosen in it.
    pub fn is_button(&self) -> bool {
        is_button(self.kind)
    }
}

fn is_button(kind: FormFieldKind) -> bool {
    matches!(kind, FormFieldKind::CheckBox | FormFieldKind::RadioButton)
}

/// Line ends as `\n` alone; a file may hold `\r` or `\r\n`.
fn plain_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A widget to paint: where it is, and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FormSpot {
    /// Its box `[left, bottom, right, top]` in page points.
    pub rect: [f64; 4],
    /// The field must be filled in and is still empty.
    pub required: bool,
    /// It is the one open for typing.
    pub focused: bool,
}

/// Selected text: the page and two character indices (the anchor and the moving end).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelection {
    /// The page.
    pub page: usize,
    /// Where the drag started.
    pub anchor: usize,
    /// Where it is now.
    pub end: usize,
}

/// A page's characters, as last read.
#[derive(Debug, Default)]
pub(super) struct CharCache {
    key: Option<(usize, u64)>,
    chars: Vec<PageChar>,
}

/// The kinds a person can fill in.
fn fillable_kind(kind: FormFieldKind) -> bool {
    !matches!(kind, FormFieldKind::PushButton | FormFieldKind::Signature)
}

/// Whether a page point lies in a box (with a little slack for thin check boxes).
fn inside(rect: [f64; 4], x: f64, y: f64) -> bool {
    let [left, bottom, right, top] = rect;
    x >= left - 1.0 && x <= right + 1.0 && y >= bottom - 1.0 && y <= top + 1.0
}

impl OpenDoc {
    /// The field list, read again when the document changed since.
    fn fields(&mut self) -> &[FormField] {
        let version = self.document.version();
        if self.form.version != Some(version) {
            self.form.fields = self.document.form_fields();
            self.form.version = Some(version);
        }
        &self.form.fields
    }

    /// The characters of a page, read again when the document changed since.
    fn chars(&mut self, page: usize) -> &[PageChar] {
        let key = (page, self.document.version());
        if self.chars.key != Some(key) {
            let (viewer, _) = self.document.viewer_and_file();
            self.chars.chars = viewer
                .pdfium()
                .map(|viewer| viewer.page_chars(page))
                .unwrap_or_default();
            self.chars.key = Some(key);
        }
        &self.chars.chars
    }
}

impl Shell {
    // ------------------------------------------------------------------ the form

    /// Whether the current document has fields a person can fill in.
    pub fn fillable(&mut self) -> bool {
        self.current_mut().is_some_and(|open| {
            open.fields()
                .iter()
                .any(|field| fillable_kind(field.kind) && !field.read_only)
        })
    }

    /// Whether the fields are painted pale blue (View > Highlight Fields).
    pub fn highlight_fields(&self) -> bool {
        self.highlight
    }

    /// Switch the pale blue of the fields on or off.
    pub fn toggle_highlight_fields(&mut self) {
        self.highlight = !self.highlight;
        self.say(if self.highlight {
            "Form fields are highlighted."
        } else {
            "Form fields are not highlighted."
        });
    }

    /// The field widgets of a page to paint: all of them while highlighting, otherwise only
    /// the one open for typing. Nothing outside View mode.
    pub fn form_spots(&mut self, page: usize) -> Vec<FormSpot> {
        let highlight = self.highlight;
        let Some(open) = self.current_mut() else {
            return Vec::new();
        };
        if open.mode != Mode::View {
            return Vec::new();
        }
        let editing = open
            .editing
            .as_ref()
            .map(|edit| (edit.field, edit.page, edit.rect));
        let mut spots = Vec::new();
        for (index, field) in open.fields().iter().enumerate() {
            if !fillable_kind(field.kind) {
                continue;
            }
            for widget in &field.widgets {
                let (Some(rect), Some(on)) = (widget.rect, widget.page) else {
                    continue;
                };
                if on != page {
                    continue;
                }
                let focused = editing == Some((index, page, rect));
                if highlight || focused {
                    spots.push(FormSpot {
                        rect,
                        required: field.required && field.value.is_empty(),
                        focused,
                    });
                }
            }
        }
        spots
    }

    /// Page space to device space of any page of the current document (fields are painted
    /// on every page in view, not only the current one).
    pub fn page_to_device(&mut self, page: usize) -> Option<pdftouch_core::matrix::Matrix> {
        let open = self.current_mut()?;
        let (viewer, file) = open.document.viewer_and_file();
        Some(match viewer.pdfium() {
            Some(viewer) => viewer.layout(page, file).to_device,
            None => pdftouch_pdfium::fallback_layout(file, page).to_device,
        })
    }

    /// The field and widget under a page point of the current page, if any.
    fn widget_at(&mut self, x: f64, y: f64) -> Option<(usize, usize)> {
        let open = self.current_mut()?;
        let page = open.page;
        // the last one drawn is on top
        open.fields()
            .iter()
            .enumerate()
            .filter(|(_, field)| fillable_kind(field.kind))
            .flat_map(|(index, field)| {
                field
                    .widgets
                    .iter()
                    .enumerate()
                    .map(move |(at, widget)| (index, at, widget))
            })
            .filter(|(_, _, widget)| {
                widget.page == Some(page) && widget.rect.is_some_and(|rect| inside(rect, x, y))
            })
            .map(|(index, at, _)| (index, at))
            .next_back()
    }

    /// Whether a page point of the current page is on a field (the pointer becomes a hand).
    pub fn form_field_at(&mut self, x: f64, y: f64) -> bool {
        self.mode() == Mode::View && self.fillable() && self.widget_at(x, y).is_some()
    }

    /// A click at a page point of the current page in View mode. Returns whether a field
    /// took it: a check box or radio button is filled at once, a text box or list opens.
    pub fn form_click(&mut self, x: f64, y: f64) -> bool {
        if self.mode() != Mode::View {
            return false;
        }
        let Some((index, at)) = self.widget_at(x, y) else {
            // a click beside the open field writes it
            self.form_commit();
            return false;
        };
        let already = self
            .current()
            .and_then(|open| open.editing.as_ref())
            .is_some_and(|edit| edit.field == index && !edit.is_button());
        if already {
            return true;
        }
        self.form_commit();
        self.open_field(index, at);
        // a button is filled by the click itself
        self.form_toggle();
        true
    }

    /// Give one box of a field the keyboard: a text box or list opens for typing, a button
    /// waits for Space ([`Self::form_toggle`]).
    fn open_field(&mut self, index: usize, at: usize) {
        let Some(open) = self.current_mut() else {
            return;
        };
        let current_page = open.page;
        let Some(field) = open.fields().get(index).cloned() else {
            return;
        };
        if field.read_only {
            self.say(format!("{} is read-only.", field.name));
            return;
        }
        if !fillable_kind(field.kind) {
            return;
        }
        let Some((page, rect)) = field.widgets.get(at).and_then(|w| w.page.zip(w.rect)) else {
            return;
        };
        if page != current_page {
            self.go_page(page);
        }
        if let Some(open) = self.current_mut() {
            open.editing = Some(FieldEdit {
                field: index,
                widget: at,
                name: field.name.clone(),
                kind: field.kind,
                page,
                rect,
                draft: plain_lines(&field.value),
                options: field.options.clone(),
                max_len: field.max_len,
                multiline: field.multiline,
            });
        }
        self.say(if is_button(field.kind) {
            format!("{}: Space ticks it.", field.name)
        } else if field.multiline {
            format!("Filling in {}: Ctrl+Enter or Tab writes it.", field.name)
        } else {
            format!("Filling in {}.", field.name)
        });
    }

    /// Space (or a click): fill the check box or radio button that has the keyboard, which it
    /// keeps. Returns whether there is one.
    pub fn form_toggle(&mut self) -> bool {
        let Some(open) = self.current_mut() else {
            return false;
        };
        let Some((index, at)) = open
            .editing
            .as_ref()
            .filter(|edit| edit.is_button())
            .map(|edit| (edit.field, edit.widget))
        else {
            return false;
        };
        let Some(field) = open.fields().get(index).cloned() else {
            return false;
        };
        let state = field.widgets.get(at).and_then(|w| w.on_state.clone());
        let value = match (field.kind, state) {
            // a radio button stays on when clicked again
            (FormFieldKind::RadioButton, Some(state)) => FormValue::Text(state),
            (_, Some(state)) if field.value == state => FormValue::Text(String::new()),
            (_, Some(state)) => FormValue::Text(state),
            (_, None) => FormValue::Checked(field.value.is_empty()),
        };
        let outcome = self.fill(&field.name, value);
        self.report(outcome);
        true
    }

    /// The field that has the keyboard, if any.
    pub fn form_edit(&self) -> Option<&FieldEdit> {
        self.current().and_then(|open| open.editing.as_ref())
    }

    /// What is typed into the open text box (cut to its most characters; line ends as `\n`).
    pub fn form_type(&mut self, text: String) {
        let text = plain_lines(&text);
        if let Some(edit) = self.current_mut().and_then(|open| open.editing.as_mut()) {
            edit.draft = match edit.max_len {
                Some(max) => text.chars().take(max).collect(),
                None => text,
            };
        }
    }

    /// A choice of the open list: written at once.
    pub fn form_choose(&mut self, choice: String) {
        if let Some(edit) = self.current_mut().and_then(|open| open.editing.as_mut()) {
            edit.draft = choice;
        }
        self.form_commit();
    }

    /// Write the open field's answer and close it. Nothing happens when nothing is open or
    /// the answer did not change.
    pub fn form_commit(&mut self) {
        let Some(edit) = self.current_mut().and_then(|open| open.editing.take()) else {
            return;
        };
        if edit.is_button() {
            return;
        }
        let unchanged = self
            .current_mut()
            .and_then(|open| {
                open.fields()
                    .get(edit.field)
                    .map(|f| plain_lines(&f.value) == edit.draft)
            })
            .unwrap_or(false);
        if unchanged {
            return;
        }
        let outcome = self.fill(&edit.name, FormValue::Text(edit.draft));
        self.report(outcome);
    }

    /// Close the open field without writing it (Escape).
    pub fn form_cancel(&mut self) -> bool {
        self.current_mut()
            .and_then(|open| open.editing.take())
            .is_some()
    }

    /// Tab: write the open field and go to the next one (Shift+Tab: the one before), round
    /// and round. Every box of a check box or radio button is a stop of its own, as each may
    /// be the answer.
    pub fn form_step(&mut self, back: bool) {
        let from = self.form_edit().map(|edit| (edit.field, edit.widget));
        self.form_commit();
        let Some(open) = self.current_mut() else {
            return;
        };
        let mut stops: Vec<(usize, usize)> = Vec::new();
        for (index, field) in open.fields().iter().enumerate() {
            if field.read_only || !fillable_kind(field.kind) {
                continue;
            }
            let shown = field
                .widgets
                .iter()
                .enumerate()
                .filter(|(_, widget)| widget.page.is_some() && widget.rect.is_some())
                .map(|(at, _)| (index, at));
            let most = if is_button(field.kind) { usize::MAX } else { 1 };
            stops.extend(shown.take(most));
        }
        // a text box may be open at another of its boxes than the first
        let here = from.and_then(|(field, widget)| {
            stops
                .iter()
                .position(|stop| *stop == (field, widget))
                .or_else(|| stops.iter().position(|stop| stop.0 == field))
        });
        let next = match here {
            Some(at) if back => at
                .checked_sub(1)
                .and_then(|at| stops.get(at))
                .or(stops.last()),
            Some(at) => stops.get(at + 1).or(stops.first()),
            None if back => stops.last(),
            None => stops.first(),
        };
        if let Some((field, widget)) = next.copied() {
            self.open_field(field, widget);
        }
    }

    /// Give every field its default value back (`/DV`, or empty), as one undo step.
    pub fn reset_form(&mut self) -> Outcome {
        self.form_cancel();
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let values: Vec<(String, FormValue)> = open
            .fields()
            .iter()
            .filter(|field| fillable_kind(field.kind) && !field.read_only)
            .filter(|field| field.value != field.default)
            .map(|field| {
                let value = if field.kind == FormFieldKind::ListBox {
                    FormValue::List(if field.default.is_empty() {
                        Vec::new()
                    } else if field.multi_select {
                        field.default.split(", ").map(str::to_owned).collect()
                    } else {
                        vec![field.default.clone()]
                    })
                } else {
                    FormValue::Text(field.default.clone())
                };
                (field.name.clone(), value)
            })
            .collect();
        if values.is_empty() {
            return Ok("The form is already as it started.".to_owned());
        }
        let count = values.len();
        match open.document.fill_form(&values) {
            Ok(changed) => {
                // the fields are all over the document: undo stays where the user is
                if changed {
                    open.document.set_last_step_page(None);
                }
                Ok(format!("Reset {count} form field(s)."))
            }
            Err(error) => Err(super::said(error)),
        }
    }

    /// Write one field's answer, as one undo step.
    fn fill(&mut self, name: &str, value: FormValue) -> Outcome {
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        // a field may be repeated on several pages: undo shows the one being looked at
        let page = open.page;
        let here = open
            .fields()
            .iter()
            .any(|field| field.name == name && field.widgets.iter().any(|w| w.page == Some(page)));
        match open.document.fill_form(&[(name.to_owned(), value)]) {
            Ok(changed) => {
                if changed && here {
                    open.document.set_last_step_page(Some(page));
                }
                Ok(format!("{name} filled in."))
            }
            Err(error) => Err(super::said(error)),
        }
    }

    // ------------------------------------------------------------------ text selection

    /// The character of the current page nearest to a page point.
    fn char_at(&mut self, x: f64, y: f64) -> Option<usize> {
        let open = self.current_mut()?;
        let page = open.page;
        let mut best: Option<(f64, usize)> = None;
        for (index, char) in open.chars(page).iter().enumerate() {
            let Some([left, bottom, right, top]) = char.rect else {
                continue;
            };
            let dx = if x < left {
                left - x
            } else if x > right {
                x - right
            } else {
                0.0
            };
            let dy = if y < bottom {
                bottom - y
            } else if y > top {
                y - top
            } else {
                0.0
            };
            // being on the line counts more than being near in x
            let distance = dx + 4.0 * dy;
            if best.is_none_or(|(sofar, _)| distance < sofar) {
                best = Some((distance, index));
            }
        }
        best.map(|(_, index)| index)
    }

    /// Start selecting text at a page point of the current page.
    pub fn text_press(&mut self, x: f64, y: f64) {
        let at = self.char_at(x, y);
        if let Some(open) = self.current_mut() {
            let page = open.page;
            open.text_selection = at.map(|at| TextSelection {
                page,
                anchor: at,
                end: at,
            });
        }
    }

    /// Move the end of the selection to a page point.
    pub fn text_drag(&mut self, x: f64, y: f64) {
        let Some(at) = self.char_at(x, y) else {
            return;
        };
        if let Some(selection) = self
            .current_mut()
            .and_then(|open| open.text_selection.as_mut())
        {
            selection.end = at;
        }
    }

    /// A double click: select the word under the point.
    pub fn text_word(&mut self, x: f64, y: f64) {
        let Some(at) = self.char_at(x, y) else {
            return;
        };
        let Some(open) = self.current_mut() else {
            return;
        };
        let page = open.page;
        let chars = open.chars(page);
        let word = |index: usize| {
            chars
                .get(index)
                .is_some_and(|c| c.ch.is_alphanumeric() || c.ch == '-' || c.ch == '_')
        };
        let (mut first, mut last) = (at, at);
        while first > 0 && word(first - 1) && word(first) {
            first -= 1;
        }
        while word(last + 1) && word(last) {
            last += 1;
        }
        open.text_selection = Some(TextSelection {
            page,
            anchor: first,
            end: last,
        });
    }

    /// Ctrl+A in View mode: all the text of the current page.
    pub fn text_select_all(&mut self) {
        let Some(open) = self.current_mut() else {
            return;
        };
        let page = open.page;
        let count = open.chars(page).len();
        open.text_selection = (count > 0).then(|| TextSelection {
            page,
            anchor: 0,
            end: count - 1,
        });
    }

    /// Forget the selected text.
    pub fn text_clear(&mut self) -> bool {
        self.current_mut()
            .and_then(|open| open.text_selection.take())
            .is_some()
    }

    /// The selected text's range of characters, first to last, if it is on the current page.
    fn text_range(&mut self) -> Option<(usize, usize)> {
        let open = self.current_mut()?;
        let selection = open.text_selection.filter(|s| s.page == open.page)?;
        Some((
            selection.anchor.min(selection.end),
            selection.anchor.max(selection.end),
        ))
    }

    /// The selected text, line ends as `\r\n` (what Windows programs paste).
    pub fn selected_text(&mut self) -> Option<String> {
        let (first, last) = self.text_range()?;
        let open = self.current_mut()?;
        let page = open.page;
        let text: String = open
            .chars(page)
            .get(first..=last)?
            .iter()
            .map(|c| c.ch)
            .collect();
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.trim_matches('\0').to_owned();
        (!text.trim().is_empty()).then(|| text.replace('\n', "\r\n"))
    }

    /// The boxes of the selected text on a page, one per line piece, in page points.
    pub fn text_boxes(&mut self, page: usize) -> Vec<[f64; 4]> {
        let Some((first, last)) = self.text_range() else {
            return Vec::new();
        };
        let Some(open) = self.current_mut() else {
            return Vec::new();
        };
        if open.page != page {
            return Vec::new();
        }
        let mut boxes: Vec<[f64; 4]> = Vec::new();
        for rect in open
            .chars(page)
            .get(first..=last)
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c.rect)
        {
            match boxes.last_mut() {
                // the same line: the boxes overlap vertically and follow on
                Some(open)
                    if rect[1] < open[3] && rect[3] > open[1] && rect[0] >= open[0] - 1.0 =>
                {
                    open[0] = open[0].min(rect[0]);
                    open[1] = open[1].min(rect[1]);
                    open[2] = open[2].max(rect[2]);
                    open[3] = open[3].max(rect[3]);
                }
                _ => boxes.push(rect),
            }
        }
        boxes
    }

    /// Whether there is selected text to copy.
    pub fn has_text_selection(&mut self) -> bool {
        self.text_range().is_some()
    }

    /// Copy the selected text to the clipboard.
    pub fn copy_text(&mut self) -> Outcome {
        let Some(text) = self.selected_text() else {
            return Err("No text is selected.".to_owned());
        };
        let count = text.chars().filter(|c| !c.is_whitespace()).count();
        self.clipboard.put_text(&text)?;
        self.held = None;
        Ok(format!("Copied {count} character(s)."))
    }
}
