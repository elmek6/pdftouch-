//! The dialog windows (step I5): one renderer for every `pdftouch_ui::dialogform::Form`
//! (Settings, New, Page, Password, Print, About, Shortcuts ...) and the unsaved-changes
//! question. The forms are drawn over the window, as the Slint window did; what the person
//! does goes back as `dialogform::Event`s.

use std::collections::HashMap;

use iced::widget::{
    Space, button, checkbox, column, container, image, mouse_area, pick_list, progress_bar, radio,
    row, rule, scrollable, stack, text, text_editor, text_input, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Point, mouse};
use pdftouch_ui::controller::{Answer, Controller};
use pdftouch_ui::dialogform::{self, Event, Field, Form, Frame, Id, Kind, PRESETS, Previews};
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::theme::Palette;

use crate::look;

/// The dialog's window (title bar and body): live mode finds its place in the window by it.
pub const BOX_ID: iced::widget::Id = iced::widget::Id::new("dialog-box");

/// The box that takes the keyboard when a form opens.
pub const FOCUS_ID: iced::widget::Id = iced::widget::Id::new("form-focus");

/// What a dialog can tell the window.
#[derive(Debug, Clone)]
pub enum DialogMessage {
    /// Something was done in the form.
    Form(Event),
    /// The mouse went down (`true`) or up over a picture that can be dragged or clicked.
    Hold(Id, bool),
    /// The mouse left that picture: whatever was held is let go.
    Left,
    /// The mouse moved over a picture that can be dragged.
    Moved(Id, Point),
    /// The unsaved-changes question was answered.
    Unsaved(Answer),
    /// Live mode's `type_text`: the words go to the end of the box that has the keyboard.
    Type(String),
    /// Something was done in a box of several lines.
    Edit(Id, text_editor::Action),
}

/// A mouse button held on a picture: where it was last and how far it has gone.
#[derive(Debug, Clone, Copy)]
struct Held {
    last: Option<Point>,
    travel: f32,
}

/// A press that moves less than this is a click.
const CLICK_TRAVEL: f32 = 4.0;

/// What the fields keep between frames: pictures and the state of the boxes of several lines.
#[derive(Default)]
struct Kept {
    /// Pictures made from the form's rasters, by their key.
    pictures: HashMap<(u64, usize), image::Handle>,
    /// The boxes of several lines, by their field.
    editors: HashMap<Id, text_editor::Content>,
}

impl Kept {
    /// Keep one editor for each box of several lines; one whose text changed elsewhere (or a
    /// new one) starts again from the form's text.
    fn sync_editors(&mut self, form: &Form) {
        let mut editors = HashMap::new();
        let boxes = form
            .fields
            .iter()
            .chain(&form.side)
            .filter(|field| field.kind == Kind::Multiline);
        for field in boxes {
            let content = match self.editors.remove(&field.id) {
                Some(content) if content.text() == field.text => content,
                _ => text_editor::Content::with_text(&field.text),
            };
            editors.insert(field.id, content);
        }
        self.editors = editors;
    }
}

/// The form that is open and what it needs between frames.
#[derive(Default)]
pub struct Dialogs {
    /// The form shown now.
    pub form: Option<Form>,
    /// Where the box that wants the keyboard stands in the form.
    focus_at: Option<usize>,
    /// The second button's text when it is neither Cancel nor Close.
    cancel: &'static str,
    /// The unsaved-changes question, when it waits.
    pub unsaved: Option<String>,
    previews: Option<Previews>,
    /// What the fields keep between frames.
    kept: Kept,
    /// The mouse is down on a picture.
    drag: Option<Held>,
    /// Where the mouse was last seen over a picture.
    seen: Option<Point>,
}

impl Dialogs {
    /// Read the window that is waiting from the controller. `true` when the form's focused box
    /// wants the keyboard: the form has just opened, or a line came or went above the box (the
    /// "Wrong password." line), which makes iced forget what the box was doing.
    pub fn sync(&mut self, ctl: &mut Controller) -> bool {
        let previews = self.previews.get_or_insert_with(Previews::new);
        self.form = dialogform::form_of(ctl, previews);
        self.cancel = dialogform::cancel_text(ctl);
        self.unsaved = None;
        match &self.form {
            Some(form) => {
                let pictures = form
                    .fields
                    .iter()
                    .chain(&form.side)
                    .filter_map(|field| field.picture.as_ref());
                let mut kept = HashMap::new();
                for picture in pictures {
                    let handle = self
                        .kept
                        .pictures
                        .remove(&picture.key)
                        .or_else(|| picture.raster.as_deref().map(handle_of));
                    if let Some(handle) = handle {
                        kept.insert(picture.key, handle);
                    }
                }
                self.kept.pictures = kept;
                self.kept.sync_editors(form);
            }
            None => {
                self.kept = Kept::default();
                self.drag = None;
                if let Some(pdftouch_ui::controller::Dialog::Unsaved(target)) = &ctl.dialog {
                    self.unsaved = Some(ctl.unsaved_question(*target));
                } else if ctl.dialog.take().is_some() {
                    ctl.shell
                        .say("This window is not in the iced interface yet.");
                }
            }
        }
        let focus_at = self
            .form
            .as_ref()
            .and_then(|form| form.fields.iter().position(|field| field.focus));
        std::mem::replace(&mut self.focus_at, focus_at) != focus_at && focus_at.is_some()
    }

    /// Whether a form is open that has a box wanting the keyboard.
    pub fn has_focus_field(&self) -> bool {
        self.form.as_ref().is_some_and(has_focus)
    }

    /// Whether a dialog covers the window (keys go to it, not to the shortcuts).
    pub fn open(&self) -> bool {
        self.form.is_some() || self.unsaved.is_some()
    }

    /// The event a dialog message stands for, if any (drags turn into moves).
    pub fn event(&mut self, message: DialogMessage) -> Option<Event> {
        match message {
            DialogMessage::Form(event) => match event {
                Event::Ok if !self.form.as_ref().is_some_and(|form| form.ok_enabled) => None,
                event => Some(event),
            },
            DialogMessage::Hold(_, true) => {
                self.drag = Some(Held {
                    last: self.seen,
                    travel: 0.0,
                });
                None
            }
            DialogMessage::Hold(id, false) => {
                let held = self.drag.take()?;
                let at = self.seen?;
                (held.travel < CLICK_TRAVEL).then_some(Event::Click(id, at.x, at.y))
            }
            DialogMessage::Left => {
                self.drag = None;
                self.seen = None;
                None
            }
            DialogMessage::Moved(id, at) => {
                self.seen = Some(at);
                let held = self.drag.as_mut()?;
                let from = held.last.replace(at)?;
                held.travel += (at.x - from.x).abs() + (at.y - from.y).abs();
                Some(Event::Drag(id, at.x - from.x, at.y - from.y))
            }
            DialogMessage::Edit(id, action) => {
                let content = self.kept.editors.get_mut(&id)?;
                let edits = action.is_edit();
                content.perform(action);
                edits.then(|| Event::Text(id, content.text()))
            }
            DialogMessage::Type(words) => {
                let form = self.form.as_ref()?;
                // the box that has the keyboard, else the first box to type in
                let all = || form.fields.iter().chain(&form.side);
                let typable = |field: &&Field| {
                    matches!(field.kind, Kind::Text | Kind::Password | Kind::Multiline)
                };
                let field = all()
                    .find(|field| field.focus)
                    .or_else(|| all().find(typable))?;
                let id = field.id;
                let text = format!("{}{words}", field.text);
                if let Some(content) = self.kept.editors.get_mut(&id) {
                    // typed at the end, as keys would (a new content would not be redrawn)
                    content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
                    let words = std::sync::Arc::new(words);
                    content.perform(text_editor::Action::Edit(text_editor::Edit::Paste(words)));
                }
                Some(Event::Text(id, text))
            }
            DialogMessage::Unsaved(_) => None,
        }
    }

    /// The dialog over the window, if one is open.
    pub fn view(&self, p: Palette) -> Option<Element<'_, DialogMessage>> {
        if let Some(question) = &self.unsaved {
            return Some(modal(
                unsaved_view(question, p),
                400.0,
                "Unsaved changes",
                p,
            ));
        }
        let form = self.form.as_ref()?;
        let fields = fields_view(&form.fields, &self.kept, p);
        let body: Element<'_, DialogMessage> = if form.side.is_empty() {
            fields
        } else {
            let (left, right) = form.column_widths();
            row![
                container(fields).width(left),
                container(fields_view(&form.side, &self.kept, p)).width(right)
            ]
            .spacing(16)
            .into()
        };
        let mut buttons = row![Space::new().width(Length::Fill)].spacing(8);
        if !form.close && !form.ok.is_empty() {
            buttons = buttons.push(
                button(text(form.ok.clone()).size(look::TEXT))
                    .style(look::compact(p, true))
                    .on_press_maybe(form.ok_enabled.then_some(DialogMessage::Form(Event::Ok))),
            );
        }
        let second = if form.close {
            "Close"
        } else if self.cancel.is_empty() {
            "Cancel"
        } else {
            self.cancel
        };
        buttons = buttons.push(
            button(text(second).size(look::TEXT))
                .style(look::compact(p, false))
                .on_press(DialogMessage::Form(Event::Cancel)),
        );
        let width = if form.side.is_empty() {
            form.width
        } else {
            let (left, right) = form.column_widths();
            form.width.max(left + right + 56.0)
        };
        let inner = column![scrollable(body).height(Length::Shrink), buttons].spacing(14);
        Some(modal(inner.into(), width, &form.title, p))
    }
}

/// Whether a form has a box that wants the keyboard.
fn has_focus(form: &Form) -> bool {
    form.fields.iter().any(|field| field.focus)
}

/// The pixels of a raster as an iced picture.
fn handle_of(raster: &Raster) -> image::Handle {
    let mut rgba = Vec::with_capacity(raster.rgb.len() / 3 * 4);
    for pixel in raster.rgb.as_chunks::<3>().0 {
        rgba.extend_from_slice(pixel);
        rgba.push(255);
    }
    let width = u32::try_from(raster.width).unwrap_or(1);
    let height = u32::try_from(raster.height).unwrap_or(1);
    image::Handle::from_rgba(width, height, rgba)
}

/// A window drawn over a dimmed main window: its title, then what is inside.
fn modal<'a>(
    inner: Element<'a, DialogMessage>,
    width: f32,
    title: &str,
    p: Palette,
) -> Element<'a, DialogMessage> {
    let title_bar = container(text(title.to_owned()).size(look::TEXT))
        .padding([6, 12])
        .width(Length::Fill)
        .style(look::panel(p, Some(p.menu)));
    let window = container(column![title_bar, container(inner).padding(14)])
        .id(BOX_ID)
        .width(width)
        .max_height(760)
        .style(look::framed(p, p.window));
    // the dimmed ground swallows the mouse, so the window under it cannot be used
    let ground = mouse_area(
        container(window)
            .center(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                ..container::Style::default()
            }),
    )
    .interaction(mouse::Interaction::Idle);
    ground.into()
}

/// The unsaved-changes question with its three answers.
fn unsaved_view(question: &str, p: Palette) -> Element<'_, DialogMessage> {
    let answer = |label: &'static str, answer: Answer| {
        button(text(label).size(look::TEXT))
            .style(look::compact(p, answer == Answer::Save))
            .on_press(DialogMessage::Unsaved(answer))
    };
    column![
        text(question.to_owned())
            .size(look::TEXT)
            .color(look::color(p.text)),
        row![
            Space::new().width(Length::Fill),
            answer("Save", Answer::Save),
            answer("Don't Save", Answer::Discard),
            answer("Cancel", Answer::Cancel)
        ]
        .spacing(8)
    ]
    .spacing(14)
    .into()
}

/// The fields of one column: lines of one or two fields, the group boxes framed.
fn fields_view<'a>(fields: &'a [Field], kept: &'a Kept, p: Palette) -> Element<'a, DialogMessage> {
    let mut out = column![].spacing(6);
    let mut boxed: Option<iced::widget::Column<'a, DialogMessage>> = None;
    for line in lines(fields) {
        let Some(first) = line.first() else { continue };
        let mut shown = row![].spacing(10).align_y(Alignment::Center);
        for field in &line {
            // the Print window's second things stand in one column at the right edge
            if field.beside && right_column(field.id) {
                // a list before it fills the line by itself
                if first.kind != Kind::Choice {
                    shown = shown.push(Space::new().width(Length::Fill));
                }
                shown = shown.push(container(field_view(field, kept, p)).width(RIGHT_COLUMN));
            } else {
                shown = shown.push(field_view(field, kept, p));
            }
        }
        // the line under the boxes keeps to their inner edges
        let shown = container(shown).padding(if first.id == Id::PrintWhat {
            [0, 9]
        } else {
            [0, 0]
        });
        match first.frame {
            Frame::None => out = out.push(shown),
            Frame::Top | Frame::Middle => {
                boxed = Some(
                    boxed
                        .take()
                        .unwrap_or_else(|| column![].spacing(6))
                        .push(shown),
                );
            }
            Frame::Bottom | Frame::Whole => {
                let group = boxed
                    .take()
                    .unwrap_or_else(|| column![].spacing(6))
                    .push(shown);
                out = out.push(
                    container(group)
                        .padding(8)
                        .width(Length::Fill)
                        .style(look::framed(p, p.window)),
                );
            }
        }
    }
    if let Some(group) = boxed {
        out = out.push(group);
    }
    out.into()
}

/// The width of the Print window's column of labels and of its column at the right.
const PRINT_LABEL: f32 = 104.0;
const RIGHT_COLUMN: f32 = 132.0;
/// The room a radio dot before a label takes.
const DOT: f32 = 22.0;

/// The Print window's fields that stand at the right edge of their line.
fn right_column(id: Id) -> bool {
    matches!(id, Id::Last | Id::Collate | Id::Reverse | Id::PositionY)
}

/// The Print window's fields whose labels make its left column.
fn print_label(id: Id) -> bool {
    matches!(
        id,
        Id::Printer
            | Id::First
            | Id::Subset
            | Id::Copies
            | Id::Scaling
            | Id::Percent
            | Id::Resolution
            | Id::Arrange
            | Id::RotatePages
            | Id::PositionX
            | Id::PrintWhat
    )
}

/// The fields as lines: a field `beside` the one before it joins its line.
pub fn lines(fields: &[Field]) -> Vec<Vec<&Field>> {
    let mut lines: Vec<Vec<&Field>> = Vec::new();
    for field in fields {
        match lines.last_mut() {
            Some(line) if field.beside => line.push(field),
            _ => lines.push(vec![field]),
        }
    }
    lines
}

/// The label at the left of a box, if it has one.
fn label_of<'a>(field: &'a Field, p: Palette) -> Option<Element<'a, DialogMessage>> {
    if field.label.is_empty() {
        return None;
    }
    let label = text(field.label.as_str())
        .size(look::TEXT)
        .color(look::color(p.text));
    // a colour's label is shorter: its row (box and ten swatches) has to fit the Edit window
    let room = match field.kind {
        Kind::Color => Some(96),
        _ if field.narrow => Some(112),
        _ => None,
    };
    let room = if print_label(field.id) {
        Some(if field.pick.is_some() {
            PRINT_LABEL - DOT
        } else {
            PRINT_LABEL
        })
    } else {
        room.map(|width| width as f32)
    };
    Some(match room.filter(|_| !field.beside) {
        Some(width) => container(label).width(width).into(),
        None => label.into(),
    })
}

/// One field.
fn field_view<'a>(field: &'a Field, kept: &'a Kept, p: Palette) -> Element<'a, DialogMessage> {
    let id = field.id;
    let plain = |value: &'a str| text(value).size(look::TEXT).color(look::color(p.text));
    match field.kind {
        Kind::Note => {
            let note = plain(&field.text);
            if field.suffix.is_empty() {
                note.into()
            } else {
                row![note, Space::new().width(Length::Fill), plain(&field.suffix)].into()
            }
        }
        Kind::Error => text(field.text.as_str())
            .size(look::TEXT)
            .color(look::color(p.error))
            .into(),
        Kind::Group => container(plain(&field.label)).padding([4, 0]).into(),
        Kind::Rule => rule::horizontal(1).into(),
        Kind::Multiline => match kept.editors.get(&field.id) {
            Some(content) => multiline_box(field, content, p),
            None => text_box(field, p),
        },
        Kind::Text | Kind::Password => text_box(field, p),
        Kind::Choice => {
            let options = field.options.clone();
            let chosen = field.options.get(field.selected).cloned();
            let list = pick_list(field.options.clone(), chosen, move |picked: String| {
                let at = options.iter().position(|o| *o == picked).unwrap_or(0);
                DialogMessage::Form(Event::Select(id, at))
            })
            .text_size(look::TEXT)
            .menu_style(look::list_menu);
            // the Print window's lists are kept short, so that its column stays lean
            // the Print window's lists start in one column and end at the right edge
            let list = if print_label(id) {
                list.width(Length::Fill)
            } else {
                list
            };
            let mut line = row![].spacing(8).align_y(Alignment::Center);
            if let Some(label) = label_of(field, p) {
                line = line.push(label);
            }
            line.push(list).into()
        }
        Kind::Radio => {
            let mut options = column![].spacing(4);
            for (at, option) in field.options.iter().enumerate() {
                options = options.push(
                    radio(option.as_str(), at, Some(field.selected), move |at| {
                        DialogMessage::Form(Event::Select(id, at))
                    })
                    .text_size(look::TEXT)
                    .size(14),
                );
            }
            match label_of(field, p) {
                Some(label) => column![label, options].spacing(4).into(),
                None => options.into(),
            }
        }
        Kind::Check => checkbox(field.checked)
            .label(field.label.as_str())
            .text_size(look::TEXT)
            .size(14)
            .on_toggle_maybe(
                field
                    .enabled
                    .then_some(move |on| DialogMessage::Form(Event::Check(id, on))),
            )
            .into(),
        Kind::Color => color_box(field, p),
        Kind::Button => button(text(field.label.as_str()).size(look::TEXT))
            .on_press_maybe(
                field
                    .enabled
                    .then_some(DialogMessage::Form(Event::Press(id))),
            )
            .into(),
        Kind::Picture => picture_view(field, &kept.pictures, p),
        Kind::Steps => {
            // each step carries its long name (First sheet ...) as a tooltip
            let step = |at: usize| -> Element<'a, DialogMessage> {
                let short = ["|<", "<", ">", ">|"].get(at).copied().unwrap_or("");
                let on = field.flags.get(at).copied().unwrap_or(false);
                let face = button(text(short).size(look::TEXT))
                    .on_press_maybe(on.then_some(DialogMessage::Form(Event::Select(id, at))))
                    .padding([2, 8])
                    .style(look::flat(p, false))
                    .width(Length::Shrink);
                let tip = field.options.get(at).cloned().unwrap_or_default();
                tooltip(face, text(tip).size(12), tooltip::Position::Bottom)
                    .gap(4)
                    .style(look::framed(p, p.menu))
                    .into()
            };
            row![
                Space::new().width(Length::Fill),
                step(0),
                step(1),
                container(plain(&field.text)).width(80).center_x(80),
                step(2),
                step(3),
                Space::new().width(Length::Fill)
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        }
        Kind::Progress => column![
            plain(&field.text),
            progress_bar(0.0..=1.0, field.fraction.clamp(0.0, 1.0)).girth(14),
            plain(&field.hint)
        ]
        .spacing(4)
        .into(),
        Kind::Pair => {
            let sign: Element<'a, DialogMessage> = if field.info {
                container(text("i").size(28).color(Color::WHITE))
                    .center(48)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgb8(0, 0x78, 0xd7))),
                        border: Border {
                            radius: 24.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    })
                    .into()
            } else {
                Space::new().into()
            };
            row![
                container(sign).width(75),
                container(
                    text(field.label.as_str())
                        .size(look::TEXT)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..crate::FONT
                        })
                        .color(look::color(p.text))
                )
                .width(165),
                plain(&field.text)
            ]
            .into()
        }
    }
}

/// A box to type in: its radio dot, label, the box, the spin arrows and the unit.
fn text_box(field: &Field, p: Palette) -> Element<'_, DialogMessage> {
    let id = field.id;
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(on) = field.pick {
        line = line.push(
            radio("", 0usize, on.then_some(0), move |_| {
                DialogMessage::Form(Event::Select(id, 0))
            })
            .size(14)
            .spacing(0),
        );
    }
    if let Some(label) = label_of(field, p) {
        line = line.push(label);
    }
    let mut input = text_input(&field.hint, &field.text)
        .size(look::TEXT)
        .secure(field.kind == Kind::Password)
        .on_input_maybe(
            field
                .enabled
                .then_some(move |typed| DialogMessage::Form(Event::Text(id, typed))),
        )
        .on_submit(DialogMessage::Form(Event::Ok));
    if field.focus {
        input = input.id(FOCUS_ID);
    }
    // page and copy counts and positions are short
    let short = matches!(
        id,
        Id::First | Id::Last | Id::Copies | Id::PositionX | Id::PositionY
    );
    line = line.push(if short {
        input.width(56)
    } else if field.narrow {
        input.width(80)
    } else {
        input.width(Length::Fill)
    });
    if let Some(spin) = field.spin.filter(|_| field.enabled) {
        // the same words as the earlier Slint arrows' accessible labels
        let arrow = |sign: &'static str, tip: &'static str, delta: i32| {
            let face = button(text(sign).size(10))
                .padding([0, 4])
                .on_press(DialogMessage::Form(Event::Text(
                    id,
                    spin.stepped(&field.text, delta),
                )));
            tooltip(face, text(tip).size(12), tooltip::Position::Right)
                .gap(4)
                .style(look::framed(p, p.menu))
        };
        line = line.push(column![
            arrow("\u{25b2}", "Increase", 1),
            arrow("\u{25bc}", "Decrease", -1)
        ]);
    }
    if !field.suffix.is_empty() {
        line = line.push(
            text(field.suffix.as_str())
                .size(look::TEXT)
                .color(look::color(p.text)),
        );
    }
    line.into()
}

/// A box of several lines (Enter starts a new line, as in the earlier Slint window).
fn multiline_box<'a>(
    field: &'a Field,
    content: &'a text_editor::Content,
    p: Palette,
) -> Element<'a, DialogMessage> {
    let id = field.id;
    let mut editor = text_editor(content)
        .placeholder(field.hint.as_str())
        .size(look::TEXT)
        .height(96);
    if field.enabled {
        editor = editor.on_action(move |action| DialogMessage::Edit(id, action));
    }
    if field.focus {
        editor = editor.id(FOCUS_ID);
    }
    let mut line = column![].spacing(4);
    if let Some(label) = label_of(field, p) {
        line = line.push(label);
    }
    line.push(editor).into()
}

/// A swatch filled with one colour.
fn swatch<'a>(rgb: [u8; 3], size: f32) -> iced::widget::Container<'a, DialogMessage> {
    let [r, g, b] = rgb;
    container(Space::new())
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(r, g, b))),
            border: Border {
                color: Color::from_rgb8(0x80, 0x80, 0x80),
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
}

/// A colour: the label, its swatch, its hex number and the usual colours.
fn color_box(field: &Field, p: Palette) -> Element<'_, DialogMessage> {
    let id = field.id;
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(label) = label_of(field, p) {
        line = line.push(label);
    }
    line = line.push(swatch(field.color, 20.0)).push(
        text_input("", &field.text)
            .size(look::TEXT)
            .width(72)
            .on_input_maybe(
                field
                    .enabled
                    .then_some(move |typed| DialogMessage::Form(Event::Text(id, typed))),
            )
            .on_submit(DialogMessage::Form(Event::Ok)),
    );
    let mut presets = row![].spacing(2);
    for preset in PRESETS {
        presets = presets.push(
            button(swatch(preset, 12.0))
                .padding(0)
                .style(look::flat(p, preset == field.color))
                .on_press_maybe(
                    field
                        .enabled
                        .then_some(DialogMessage::Form(Event::Color(id, preset))),
                ),
        );
    }
    line.push(presets).into()
}

/// A picture with its words written over it; one that can be dragged sends its moves.
fn picture_view<'a>(
    field: &'a Field,
    pictures: &'a HashMap<(u64, usize), image::Handle>,
    p: Palette,
) -> Element<'a, DialogMessage> {
    let found = field
        .picture
        .as_ref()
        .and_then(|picture| pictures.get(&picture.key));
    let Some(handle) = found else {
        return text("No preview (pdfium.dll is missing or the page cannot be drawn).")
            .size(look::TEXT)
            .color(look::color(p.text_weak))
            .into();
    };
    let mut layers = stack![image(handle.clone())];
    for mark in &field.marks {
        // centred on its point: the width is guessed from the letters
        let wide = mark.text.chars().count() as f32 * 7.0 + 6.0;
        let left = (mark.at.0 - wide / 2.0).max(0.0);
        let top = (mark.at.1 - 9.0).max(0.0);
        layers = layers.push(
            container(swatch_text(&mark.text, field.color)).padding(Padding {
                top,
                left,
                ..Padding::ZERO
            }),
        );
    }
    if !field.drag && !field.zoom {
        return layers.into();
    }
    let id = field.id;
    let mut area = mouse_area(layers);
    if field.zoom {
        area = area.on_scroll(move |delta| {
            let notches = match delta {
                mouse::ScrollDelta::Lines { y, .. } => y,
                mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
            };
            DialogMessage::Form(Event::Zoom(id, notches))
        });
    }
    if field.drag || field.zoom {
        area = area
            .interaction(if field.drag {
                mouse::Interaction::Move
            } else {
                mouse::Interaction::Pointer
            })
            .on_press(DialogMessage::Hold(id, true))
            .on_release(DialogMessage::Hold(id, false))
            .on_exit(DialogMessage::Left)
            .on_move(move |at| DialogMessage::Moved(id, at));
    }
    area.into()
}

/// A word on a patch of the picture's ground colour.
fn swatch_text(words: &str, ground: [u8; 3]) -> Element<'_, DialogMessage> {
    let [r, g, b] = ground;
    container(text(words).size(12).color(Color::BLACK))
        .padding([0, 3])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(r, g, b))),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(beside: bool) -> Field {
        let mut field = Field::note("x");
        field.beside = beside;
        field
    }

    #[test]
    fn beside_fields_share_a_line() {
        let fields = [
            field(false),
            field(true),
            field(false),
            field(true),
            field(true),
        ];
        let sizes: Vec<usize> = lines(&fields).iter().map(Vec::len).collect();
        assert_eq!(sizes, [2, 3]);
    }

    #[test]
    fn typing_in_a_multiline_box_sends_the_whole_text() {
        let mut dialogs = Dialogs::default();
        let mut field = Field::note("");
        field.id = Id::Text;
        field.kind = Kind::Multiline;
        field.text = "ab".to_owned();
        let form = Form {
            title: String::new(),
            fields: vec![field],
            side: Vec::new(),
            ok: "OK".to_owned(),
            ok_enabled: true,
            close: false,
            width: 300.0,
        };
        dialogs.kept.sync_editors(&form);
        let typed = text_editor::Action::Edit(text_editor::Edit::Insert('c'));
        let event = dialogs.event(DialogMessage::Edit(Id::Text, typed));
        assert!(matches!(event, Some(Event::Text(Id::Text, _))));
        // moving the caret changes nothing in the form
        let moved = text_editor::Action::Move(text_editor::Motion::Left);
        assert_eq!(dialogs.event(DialogMessage::Edit(Id::Text, moved)), None);
    }

    #[test]
    fn a_first_beside_field_opens_a_line() {
        let fields = [field(true)];
        assert_eq!(lines(&fields).len(), 1);
    }

    #[test]
    fn a_drag_sends_moves_only_while_held_and_a_still_press_is_a_click() {
        let mut dialogs = Dialogs::default();
        let at = Point::new(10.0, 10.0);
        let down = DialogMessage::Hold(Id::Sheet, true);
        let up = DialogMessage::Hold(Id::Sheet, false);
        assert_eq!(dialogs.event(DialogMessage::Moved(Id::Sheet, at)), None);
        assert_eq!(dialogs.event(down.clone()), None);
        assert_eq!(
            dialogs.event(up.clone()),
            Some(Event::Click(Id::Sheet, 10.0, 10.0))
        );
        assert_eq!(dialogs.event(down), None);
        assert_eq!(
            dialogs.event(DialogMessage::Moved(Id::Sheet, Point::new(13.0, 8.0))),
            Some(Event::Drag(Id::Sheet, 3.0, -2.0))
        );
        // it has moved: letting go is not a click
        assert_eq!(dialogs.event(up), None);
        assert_eq!(dialogs.event(DialogMessage::Moved(Id::Sheet, at)), None);
    }

    #[test]
    fn ok_is_dropped_when_the_form_refuses_it() {
        let mut dialogs = Dialogs {
            form: Some(Form {
                title: String::new(),
                fields: Vec::new(),
                side: Vec::new(),
                ok: "OK".to_owned(),
                ok_enabled: false,
                close: false,
                width: 300.0,
            }),
            ..Dialogs::default()
        };
        assert_eq!(dialogs.event(DialogMessage::Form(Event::Ok)), None);
        assert_eq!(
            dialogs.event(DialogMessage::Form(Event::Cancel)),
            Some(Event::Cancel)
        );
    }

    #[test]
    fn typed_words_go_to_the_focused_box() {
        let mut dialogs = Dialogs {
            form: Some(Form {
                title: String::new(),
                fields: vec![Field {
                    kind: Kind::Multiline,
                    text: "a".to_owned(),
                    focus: true,
                    id: Id::Text,
                    ..Field::note("")
                }],
                side: Vec::new(),
                ok: "OK".to_owned(),
                ok_enabled: true,
                close: false,
                width: 300.0,
            }),
            ..Dialogs::default()
        };
        assert_eq!(
            dialogs.event(DialogMessage::Type("bc".to_owned())),
            Some(Event::Text(Id::Text, "abc".to_owned()))
        );
    }
}
