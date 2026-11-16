//! Changing the selected objects: delete, stacking order, colours and the Edit Object window.
//!
//! Every command here is one undo step, however many objects it touches, and a command that
//! cannot be carried out for one of them leaves the page as it was.

use pdftouch_core::clipboard;
use pdftouch_core::editor::{PageModel, PathStyle, Rgb, TextEdit};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::kinds::Kind;

use super::{Outcome, Shell, noun, said};
use crate::colour::parse_color;

/// What the Edit Object window shows about the one selected object.
///
/// A field is `None` when the object has no such property, and the window leaves it out.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectInfo {
    /// The object's index on the page.
    pub index: usize,
    /// What it is.
    pub kind: Kind,
    /// The text, for a text object in a font this program can write with.
    pub text: Option<String>,
    /// The font size of a text object, in points.
    pub font_size: Option<f64>,
    /// The fill colour of a text or path object.
    pub fill: Option<Rgb>,
    /// The stroke colour of a text or path object.
    pub stroke: Option<Rgb>,
    /// The line width of a path, in points.
    pub line_width: Option<f64>,
    /// How opaque it is, 0..1.
    pub opacity: f64,
}

/// What the Edit Object window changed; a field left `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectEdit {
    /// The new text.
    pub text: Option<String>,
    /// The new font size.
    pub font_size: Option<f64>,
    /// The new fill colour.
    pub fill: Option<Rgb>,
    /// The new stroke colour.
    pub stroke: Option<Rgb>,
    /// The new line width.
    pub line_width: Option<f64>,
    /// The new opacity, 0..1.
    pub opacity: Option<f64>,
}

impl ObjectEdit {
    /// Whether nothing is to change.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Shell {
    // ------------------------------------------------------------------ delete, order

    /// Delete the selected objects.
    pub fn delete_selection(&mut self) -> Outcome {
        let page = self.require()?;
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let mut objects = open.selection.clone();
        if objects.is_empty() {
            return Err("Nothing is selected.".to_owned());
        }
        // from the end: the indices of the earlier ones stay valid
        objects.sort_unstable_by(|a, b| b.cmp(a));
        open.document
            .edit(page, |editor| {
                for &index in &objects {
                    editor.delete_object(index)?;
                }
                Ok(())
            })
            .map_err(said)?;
        open.selection.clear();
        Ok(format!(
            "{} deleted (Ctrl+Z undoes it).",
            noun(objects.len())
        ))
    }

    /// Draw the selected object on top of everything else, or behind it.
    pub fn set_order(&mut self, front: bool) -> Outcome {
        let page = self.require()?;
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let mut chosen = open.selection.clone();
        chosen.sort_unstable();
        chosen.dedup();
        if chosen.is_empty() {
            return Err("Select an object first.".to_owned());
        }
        // front: lowest first, each move pulls the later ones down by one;
        // back: highest first, each move pushes the earlier ones up by one.
        // Either way the moved objects keep their order among themselves.
        if !front {
            chosen.reverse();
        }
        let (moved, _) = open
            .document
            .edit(page, |editor| {
                let mut moved = Vec::with_capacity(chosen.len());
                for (done, &index) in chosen.iter().enumerate() {
                    let now = if front {
                        index.checked_sub(done)
                    } else {
                        index.checked_add(done)
                    };
                    let Some(now) = now else {
                        continue;
                    };
                    moved.push(if front {
                        clipboard::to_front(editor, now)?
                    } else {
                        clipboard::to_back(editor, now)?
                    });
                }
                Ok(moved)
            })
            .map_err(said)?;
        // the moved objects end up as one run at the end or at the start
        let count = moved.len();
        let run: Vec<usize> = if front {
            let last = moved.last().copied().unwrap_or(0);
            (last + 1 - count.min(last + 1)..=last).collect()
        } else {
            (0..count).collect()
        };
        self.select(&run);
        let place = if front { "front" } else { "back" };
        Ok(format!("Moved to the {place} (Ctrl+Z undoes it)."))
    }

    // ------------------------------------------------------------------ colours

    /// The fill or stroke colour of the selected object, for the colour window to start from.
    pub fn selected_color(&mut self, fill: bool) -> Option<Rgb> {
        self.object_info()
            .and_then(|info| if fill { info.fill } else { info.stroke })
    }

    /// Set the fill or the stroke colour of every selected object.
    pub fn set_color(&mut self, fill: bool, color: Rgb) -> Outcome {
        self.change_selection(|editor, index| {
            let kind = editor.object(index)?.kind();
            match (kind, fill) {
                (Kind::Text, true) => editor.edit_text(
                    index,
                    &TextEdit {
                        fill_rgb: Some(color),
                        ..TextEdit::new()
                    },
                ),
                (Kind::Text, false) => editor.edit_text(
                    index,
                    &TextEdit {
                        stroke_rgb: Some(color),
                        ..TextEdit::new()
                    },
                ),
                _ => editor.set_path_style(
                    index,
                    &PathStyle {
                        fill_rgb: fill.then_some(color),
                        stroke_rgb: (!fill).then_some(color),
                        line_width: None,
                    },
                ),
            }
        })
        .map(|count| {
            let what = if fill { "Fill" } else { "Stroke" };
            format!("{what} color set on {}.", noun(count))
        })
    }

    // ------------------------------------------------------------------ the Edit Object window

    /// What can be edited about the one selected object; `None` unless exactly one is.
    pub fn object_info(&mut self) -> Option<ObjectInfo> {
        let page = self.require().ok()?;
        let open = self.current_mut()?;
        let [index] = open.selection[..] else {
            return None;
        };
        let editor = open.document.editor(page).ok()?;
        let object = editor.object(index).ok()?.clone();
        let kind = object.kind();
        let state = &object.state;
        let known_font = state
            .font
            .as_deref()
            .is_some_and(|name| editor.model().font(name).is_some());
        let text = match object.text() {
            Some(text) if known_font => Some(text.text.clone()),
            _ => None,
        };
        let colored = matches!(kind, Kind::Text | Kind::Path);
        let (alpha, _) = editor.model().opacity(&object);
        Some(ObjectInfo {
            index,
            kind,
            text,
            font_size: (kind == Kind::Text).then_some(state.font_size),
            fill: colored
                .then(|| parse_color(&state.fill_restore()))
                .flatten(),
            stroke: colored
                .then(|| parse_color(&state.stroke_restore()))
                .flatten(),
            line_width: (kind == Kind::Path).then_some(state.line_width),
            opacity: alpha,
        })
    }

    /// Ask for the Edit Object window (double click, Object > Edit Object).
    pub fn want_object_edit(&mut self) {
        self.edit_wanted = self.object_info().is_some();
        if !self.edit_wanted {
            self.say("Select one object to edit.");
        }
    }

    /// Whether the Edit Object window is asked for.
    pub fn object_edit_wanted(&self) -> bool {
        self.edit_wanted
    }

    /// The window was closed.
    pub fn end_object_edit(&mut self) {
        self.edit_wanted = false;
    }

    /// Apply what the Edit Object window changed to the selected object, as one undo step.
    pub fn edit_object(&mut self, edit: &ObjectEdit) -> Outcome {
        if edit.is_empty() {
            return Ok("Nothing changed.".to_owned());
        }
        let page = self.require()?;
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let [index] = open.selection[..] else {
            return Err("Select one object first.".to_owned());
        };
        let (_, changed) = open
            .document
            .edit(page, |editor| {
                match editor.object(index)?.kind() {
                    Kind::Text => {
                        let text_edit = TextEdit {
                            text: edit.text.clone(),
                            font_size: edit.font_size,
                            fill_rgb: edit.fill,
                            stroke_rgb: edit.stroke,
                            ..TextEdit::new()
                        };
                        if text_edit != TextEdit::new() {
                            editor.edit_text(index, &text_edit)?;
                        }
                    }
                    Kind::Path => {
                        let style = PathStyle {
                            fill_rgb: edit.fill,
                            stroke_rgb: edit.stroke,
                            line_width: edit.line_width,
                        };
                        if style != PathStyle::default() {
                            editor.set_path_style(index, &style)?;
                        }
                    }
                    _ => {}
                }
                if let Some(alpha) = edit.opacity {
                    editor.set_opacity(index, alpha)?;
                }
                Ok(())
            })
            .map_err(said)?;
        Ok(if changed {
            "Object changed (Ctrl+Z undoes it).".to_owned()
        } else {
            "Nothing changed.".to_owned()
        })
    }
}
