//! The question windows as data, for an interface that draws every one of them the same way.
//!
//! [`form_of`] says what the window that is waiting shows — a title, fields, the buttons — and
//! [`handle`] carries out what the person did in it. Neither knows a window library: the state
//! stays in [`Dialog`], where the commands left it, and the answers go through the same
//! `answer_*` functions of [`Controller`] as in any other interface.

use std::collections::HashMap;
use std::rc::Rc;

use crate::colour;
use crate::controller::{
    AddText, AddTextAnswer, Controller, Dialog, EditObjectState, ICON_LICENSE, SHORTCUT_ROWS,
    WINDOW_TITLE,
};
use crate::newdialog::{self, NewDocument, NewKind};
use crate::pagedialog::{BoxFields, Choice, PageDialog, PageKind, degrees_text};
use crate::password::Step;
use crate::printjob::Raster;
use crate::shell::{Position, TEXT_SIZES, format_number};
use crate::shellreg;
use crate::tabs::TabsLayout;
use crate::theme::ThemeKind;
use pdftouch_core::editor::Rgb;

/// What a field of a form stands for. A form holds each of these at most once, except the box
/// fields, which carry their place in the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Id {
    /// A password.
    Password,
    /// Settings: the Explorer entry.
    Explorer,
    /// Settings: listing the program as a PDF viewer.
    Viewer,
    /// Settings: the button that opens Windows' Default apps.
    DefaultApps,
    /// Settings: where the tabs sit.
    Tabs,
    /// Settings: the window's look.
    Theme,
    /// The colour of Add Text and of the colour window.
    Color,
    /// An object's fill colour.
    Fill,
    /// An object's stroke colour.
    Stroke,
    /// The text of Add Text or of an object.
    Text,
    /// The font of Add Text.
    Font,
    /// The button that adds a font file.
    FontFile,
    /// A font size.
    Size,
    /// A line width.
    LineWidth,
    /// An opacity in percent.
    Opacity,
    /// Which pages: current, all or a range.
    Scope,
    /// The range typed.
    Range,
    /// Rotate: the turn.
    Turn,
    /// Move: the new place.
    Target,
    /// Before or after the current page.
    Position,
    /// Import: the page of the file shown.
    PreviewPage,
    /// Import: the picture of that page.
    Preview,
    /// One number of the page box.
    MediaBox(usize),
    /// One number of the content box.
    ContentBox(usize),
    /// The button that makes the content box the page box.
    ContentIsPage,
    /// Layout: the page rotation.
    Rotation,
    /// Print: the printer.
    Printer,
    /// Print: the button for the driver's own window.
    PrinterProperties,
    /// Print: all pages, the current one or a range.
    RangeMode,
    /// Print: the first page of the range.
    First,
    /// Print: the last page of the range.
    Last,
    /// Print: all, odd or even pages.
    Subset,
    /// Print: last page first.
    Reverse,
    /// Print: how many copies.
    Copies,
    /// Print: whole copies one after the other.
    Collate,
    /// Print: how pages are scaled.
    Scaling,
    /// Print: the percentage of a custom scaling.
    Percent,
    /// Print: the resolution of a picture.
    Resolution,
    /// Print: pages to a sheet.
    Arrange,
    /// Print: the extra turn.
    RotatePages,
    /// Print: turn pages to suit the paper.
    AutoRotate,
    /// Print: centre pages on the paper.
    AutoCenter,
    /// Print: where the page goes, from the paper's left edge.
    PositionX,
    /// Print: where the page goes, from the paper's top edge.
    PositionY,
    /// Print: the document alone or with its markups.
    PrintWhat,
    /// Print: the picture of the sheet, and the buttons that step through the sheets.
    Sheet,
    /// Print: how much the preview is magnified.
    PreviewZoom,
    /// A progress bar.
    Progress,
    /// New: the dot before "PDF document".
    NewPdf,
    /// New: the dot before "Image".
    NewImage,
    /// New: the list of page sizes.
    Paper,
    /// New: the page's width in mm.
    PaperWidth,
    /// New: the page's height in mm.
    PaperHeight,
    /// New: portrait or landscape.
    Orientation,
    /// New: the clipboard's picture or an empty one.
    Source,
    /// New: the empty picture's pixels across.
    PixelsWide,
    /// New: the empty picture's pixels down.
    PixelsHigh,
}

/// What a field is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A line of plain text.
    Note,
    /// A line of text in the colour of refusals.
    Error,
    /// The title of a group of fields.
    Group,
    /// A thin line between two groups.
    Rule,
    /// One line to type in.
    Text,
    /// One line to type in, shown as dots.
    Password,
    /// Several lines to type in.
    Multiline,
    /// A drop-down list.
    Choice,
    /// A list of options, one on.
    Radio,
    /// A box that is ticked or not.
    Check,
    /// A colour: its swatch, its hex number and some usual colours.
    Color,
    /// A button inside the form.
    Button,
    /// A picture.
    Picture,
    /// The four buttons that step through something (first, back, on, last) with the place
    /// between them; the entry pressed is chosen.
    Steps,
    /// A line of text with a bar under it.
    Progress,
    /// Two columns: the label in bold and the text beside it (Help > Shortcuts).
    Pair,
}

/// A picture and what it was made for; two pictures with the same key are the same.
#[derive(Debug, Clone)]
pub struct Picture {
    /// What the picture was made for.
    pub key: (u64, usize),
    /// The pixels, or `None` when it could not be drawn.
    pub raster: Option<Rc<Raster>>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

/// Where a field stands in the box drawn around a group of fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// Not in a box.
    None,
    /// The first field of the box.
    Top,
    /// Between the first and the last.
    Middle,
    /// The last field of the box.
    Bottom,
    /// The only field of the box.
    Whole,
}

/// Puts the fields under each group title in a box, as a Windows dialog's group boxes.
pub fn frame_groups(fields: &mut [Field]) {
    // what comes before the first title stands outside any box
    let mut start = fields
        .iter()
        .position(|field| field.kind == Kind::Group)
        .map_or(fields.len(), |at| at + 1);
    while start < fields.len() {
        // a title without words ends the box before it and opens none
        let open = start
            .checked_sub(1)
            .and_then(|at| fields.get(at))
            .is_none_or(|title| !title.label.is_empty());
        let end = fields
            .iter()
            .skip(start)
            .position(|field| field.kind == Kind::Group)
            .map_or(fields.len(), |at| start + at);
        if let Some(group) = fields.get_mut(start..end).filter(|_| open) {
            // a field beside another shares its line, so lines are counted, not fields
            let last = group
                .iter()
                .filter(|field| !field.beside)
                .count()
                .saturating_sub(1);
            let (mut row, mut lines) = (0, 0);
            for field in group.iter_mut() {
                if !field.beside {
                    row = lines;
                    lines += 1;
                }
                field.frame = match (row == 0, row == last) {
                    (true, true) => Frame::Whole,
                    (true, false) => Frame::Top,
                    (false, true) => Frame::Bottom,
                    (false, false) => Frame::Middle,
                };
            }
        }
        start = end + 1;
    }
}

/// A word written over a picture, centred on a point of it (in the picture's pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// The centre of the text.
    pub at: (f32, f32),
    /// What is written.
    pub text: String,
}

/// The range and step of a number box's arrows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spin {
    /// The lowest value.
    pub min: f64,
    /// The highest value.
    pub max: f64,
    /// How much one press adds or takes.
    pub step: f64,
}

impl Spin {
    /// The text a box holds after an arrow press: `delta` steps from what it says (or from
    /// the lowest value when it says no number), kept between the limits.
    pub fn stepped(self, text: &str, delta: i32) -> String {
        let (low, high) = if self.min <= self.max {
            (self.min, self.max)
        } else {
            (self.max, self.min)
        };
        let now = number_of(text).unwrap_or(low);
        let next = (now + f64::from(delta) * self.step).clamp(low, high);
        format_number(next)
    }
}

/// One field of a form.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// What it stands for.
    pub id: Id,
    /// What it is.
    pub kind: Kind,
    /// The text at its left (a group's title, a button's name, a box's text).
    pub label: String,
    /// What is typed, or the note's text.
    pub text: String,
    /// The grey text of an empty box.
    pub hint: String,
    /// The text after a box: its unit.
    pub suffix: String,
    /// The entries of a list.
    pub options: Vec<String>,
    /// The entry that is on.
    pub selected: usize,
    /// A box that is ticked.
    pub checked: bool,
    /// The colour of a colour field.
    pub color: [u8; 3],
    /// The field takes input.
    pub enabled: bool,
    /// The field takes the keyboard when the window opens.
    pub focus: bool,
    /// A short box, for a number.
    pub narrow: bool,
    /// A number box with the little up and down arrows (like Python's spin boxes).
    pub spin: Option<Spin>,
    /// The field stands on the same line as the one before it (two to a line at most).
    pub beside: bool,
    /// A radio dot before the label (on or off); pressing it selects the field.
    pub pick: Option<bool>,
    /// A picture.
    pub picture: Option<Picture>,
    /// A picture that can be dragged.
    pub drag: bool,
    /// A picture the wheel magnifies.
    pub zoom: bool,
    /// Words written over the picture.
    pub marks: Vec<Mark>,
    /// Its place in the box around its group.
    pub frame: Frame,
    /// Which entries of a row of step buttons can be pressed.
    pub flags: Vec<bool>,
    /// How far a progress bar is, from 0 to 1.
    pub fraction: f32,
    /// The blue information sign at its left (a message box's icon).
    pub info: bool,
}

impl Field {
    pub(crate) fn new(id: Id, kind: Kind) -> Self {
        Self {
            id,
            kind,
            label: String::new(),
            text: String::new(),
            hint: String::new(),
            suffix: String::new(),
            options: Vec::new(),
            selected: 0,
            checked: false,
            color: [0; 3],
            enabled: true,
            focus: false,
            narrow: false,
            spin: None,
            beside: false,
            pick: None,
            picture: None,
            drag: false,
            zoom: false,
            marks: Vec::new(),
            frame: Frame::None,
            flags: Vec::new(),
            fraction: 0.0,
            info: false,
        }
    }

    /// A line of plain text.
    pub fn note(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::new(Id::Text, Kind::Note)
        }
    }

    pub(crate) fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::new(Id::Text, Kind::Error)
        }
    }

    /// The title of a group of fields.
    pub fn group(title: impl Into<String>) -> Self {
        Self {
            label: title.into(),
            ..Self::new(Id::Text, Kind::Group)
        }
    }

    pub(crate) fn text(id: Id, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            text: value.into(),
            ..Self::new(id, Kind::Text)
        }
    }

    pub(crate) fn number(id: Id, label: impl Into<String>, value: f64, suffix: &str) -> Self {
        Self {
            suffix: suffix.to_owned(),
            narrow: true,
            ..Self::text(id, label, format_number(value))
        }
    }

    pub(crate) fn rule() -> Self {
        Self::new(Id::Text, Kind::Rule)
    }

    pub(crate) fn choice(
        id: Id,
        label: impl Into<String>,
        options: Vec<String>,
        selected: usize,
    ) -> Self {
        Self {
            label: label.into(),
            options,
            selected,
            ..Self::new(id, Kind::Choice)
        }
    }

    pub(crate) fn radio(
        id: Id,
        title: impl Into<String>,
        options: Vec<String>,
        selected: usize,
    ) -> Self {
        Self {
            label: title.into(),
            options,
            selected,
            ..Self::new(id, Kind::Radio)
        }
    }

    pub(crate) fn check(id: Id, label: impl Into<String>, checked: bool) -> Self {
        Self {
            label: label.into(),
            checked,
            ..Self::new(id, Kind::Check)
        }
    }

    pub(crate) fn color(id: Id, label: impl Into<String>, color: [u8; 3]) -> Self {
        Self {
            label: label.into(),
            text: hex_of(color),
            color,
            ..Self::new(id, Kind::Color)
        }
    }

    pub(crate) fn button(id: Id, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::new(id, Kind::Button)
        }
    }

    /// The field on the same line as the one before it.
    pub(crate) fn pick(mut self, on: bool) -> Self {
        self.pick = Some(on);
        self
    }

    /// The number box gets arrows that step it by `step` between `min` and `max`.
    pub(crate) fn spin(mut self, min: f64, max: f64, step: f64) -> Self {
        self.spin = Some(Spin { min, max, step });
        self
    }

    pub(crate) fn beside(mut self) -> Self {
        self.beside = true;
        self
    }

    pub(crate) fn focused(mut self) -> Self {
        self.focus = true;
        self
    }
}

/// A window's contents.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    /// The window's title.
    pub title: String,
    /// What is in it, top to bottom.
    pub fields: Vec<Field>,
    /// A second column beside them; empty for most windows.
    pub side: Vec<Field>,
    /// The text of the button that answers, which is also what Enter does.
    pub ok: String,
    /// Whether that button can be pressed.
    pub ok_enabled: bool,
    /// The window only shows things: its one button closes it (and says so) instead of
    /// cancelling.
    pub close: bool,
    /// How wide the window is, in pixels.
    pub width: f32,
}

impl Form {
    /// The field at a place in the list of the fields and then the side fields.
    pub fn field_at(&self, index: usize) -> Option<&Field> {
        self.fields
            .get(index)
            .or_else(|| self.side.get(index.checked_sub(self.fields.len())?))
    }
}

/// What the person did in a form.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A box was typed in.
    Text(Id, String),
    /// An entry of a list was chosen.
    Select(Id, usize),
    /// A box was ticked or cleared.
    Check(Id, bool),
    /// A colour was picked.
    Color(Id, [u8; 3]),
    /// A button inside the form was pressed.
    Press(Id),
    /// The answering button was pressed.
    Ok,
    /// A picture was dragged by this much, in its own pixels.
    Drag(Id, f32, f32),
    /// The wheel was turned over a picture that can be magnified.
    Zoom(Id, f32),
    /// A picture that can be magnified was clicked at this place, in its own pixels.
    Click(Id, f32, f32),
    /// The window was cancelled.
    Cancel,
}

impl Event {
    /// Whether the window is to be made again from what the state says: what was typed in a box
    /// is already there, but a button or a colour changes what the boxes show.
    pub fn remakes(&self) -> bool {
        !matches!(
            self,
            Self::Text(..)
                | Self::Select(..)
                | Self::Check(..)
                | Self::Drag(..)
                | Self::Zoom(..)
                | Self::Click(..)
        )
    }
}

/// The usual colours a colour field offers.
pub const PRESETS: [[u8; 3]; 10] = [
    [0, 0, 0],
    [255, 255, 255],
    [128, 128, 128],
    [255, 0, 0],
    [255, 128, 0],
    [255, 221, 0],
    [0, 160, 0],
    [0, 160, 220],
    [0, 0, 255],
    [160, 0, 200],
];

/// The pictures of Import's pages, kept while the window is open. Another window's pictures are
/// let go of.
#[derive(Debug, Default)]
pub struct Previews {
    kept: HashMap<(u64, usize), Option<Rc<Raster>>>,
    /// The pages of the Print window's preview.
    pub print: crate::printform::Pictures,
}

/// How many pictures are kept before they start again.
const KEPT: usize = 20;

impl Previews {
    /// No pictures.
    pub fn new() -> Self {
        Self::default()
    }

    fn get(
        &mut self,
        key: (u64, usize),
        make: impl FnOnce() -> Option<Raster>,
    ) -> Option<Rc<Raster>> {
        if let Some(kept) = self.kept.get(&key) {
            return kept.clone();
        }
        if self.kept.len() >= KEPT {
            self.kept.clear();
        }
        let made = make().map(Rc::new);
        self.kept.insert(key, made.clone());
        made
    }
}

// ---------------------------------------------------------------------- colours and numbers

/// `#rrggbb`.
pub fn hex_of(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// The colour a hex number names (`#rrggbb` or `rrggbb`), if it is one.
pub fn color_of_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// A typed number. A comma is a decimal point; nothing else but digits, a sign and a point.
pub fn number_of(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

fn bytes_of(color: [f32; 3]) -> [u8; 3] {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    [byte(color[0]), byte(color[1]), byte(color[2])]
}

fn floats_of(color: [u8; 3]) -> [f32; 3] {
    [
        f32::from(color[0]) / 255.0,
        f32::from(color[1]) / 255.0,
        f32::from(color[2]) / 255.0,
    ]
}

/// The text broken into lines of at most `chars` letters, at spaces. A window library that
/// cannot size a wrapped text inside a list gets lines it need not wrap.
pub fn wrap_text(text: &str, chars: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > chars {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines.join("\n")
}

impl Form {
    /// The notes and refusals broken into lines that fit the window.
    /// With a side column: how wide the fields and the side column may grow. Import gives its
    /// preview the room, as Python does (fields about 300 px, the page about 385 x 500).
    pub fn column_widths(&self) -> (f32, f32) {
        if self.side.iter().any(|field| field.id == Id::PreviewZoom) {
            (414.0, 318.0)
        } else if self.side.iter().any(|field| field.id == Id::Preview) {
            (296.0, 404.0)
        } else {
            (410.0, 290.0)
        }
    }

    fn wrapped(mut self) -> Self {
        // with a second column the fields keep to their own width
        let room = if self.side.is_empty() {
            self.width - 70.0
        } else {
            self.column_widths().0 - 10.0
        };
        let chars = (room / 5.9).max(20.0) as usize;
        for field in self.fields.iter_mut().chain(&mut self.side) {
            if matches!(field.kind, Kind::Note | Kind::Error) {
                field.text = wrap_text(&field.text, chars);
            } else if field.kind == Kind::Pair {
                field.text = wrap_text(&field.text, PAIR_CHARS);
            }
        }
        self
    }
}

// ---------------------------------------------------------------------- what is shown

/// What the window that is waiting shows; `None` when the waiting window is not a form (or none
/// is waiting).
pub fn form_of(ctl: &mut Controller, previews: &mut Previews) -> Option<Form> {
    unwrapped_form(ctl, previews).map(Form::wrapped)
}

fn unwrapped_form(ctl: &mut Controller, previews: &mut Previews) -> Option<Form> {
    if let Some((_, done, total)) = &ctl.printing {
        return Some(crate::printform::progress(*done, *total));
    }
    match ctl.dialog.take()? {
        Dialog::Password(dialog) => {
            let form = Form {
                title: "Password".to_owned(),
                fields: [
                    Some(Field::note(format!(
                        "\"{}\" is password protected. Password:",
                        dialog.file_name()
                    ))),
                    dialog.again.then(|| Field::error("Wrong password.")),
                    Some(
                        Field {
                            kind: Kind::Password,
                            ..Field::text(Id::Password, "", dialog.password.clone())
                        }
                        .focused(),
                    ),
                ]
                .into_iter()
                .flatten()
                .collect(),
                ok: "OK".to_owned(),
                ok_enabled: true,
                close: false,
                width: 260.0,
                side: Vec::new(),
            };
            ctl.dialog = Some(Dialog::Password(dialog));
            Some(form)
        }
        Dialog::About => {
            ctl.dialog = Some(Dialog::About);
            Some(about_form())
        }
        Dialog::Approve(approval) => {
            let form = Form {
                title: "Assistant".to_owned(),
                fields: vec![Field::note(approval.question.clone())],
                side: Vec::new(),
                ok: "Allow".to_owned(),
                ok_enabled: true,
                close: false,
                width: 380.0,
            };
            ctl.dialog = Some(Dialog::Approve(approval));
            Some(form)
        }
        Dialog::Shortcuts => {
            ctl.dialog = Some(Dialog::Shortcuts);
            Some(shortcuts_form())
        }
        Dialog::Settings(state) => {
            let mut fields = vec![
                Field::group("Windows"),
                Field::check(
                    Id::Explorer,
                    format!(
                        "Add \"{}\" to the right-click menu for PDF files",
                        shellreg::LABEL
                    ),
                    state.explorer,
                ),
                Field::rule(),
                Field::group("PDF viewer"),
                Field::check(
                    Id::Viewer,
                    "List PDF Touch+ among the programs that can open PDF files",
                    state.viewer,
                ),
                Field::note(
                    "Windows lets only you choose the default program. After OK, pick \
                     PDF Touch+ for .pdf in Default apps:",
                ),
                Field::button(Id::DefaultApps, "Open Windows Default apps"),
                Field::rule(),
                Field::group("Open documents"),
                Field::choice(
                    Id::Tabs,
                    "Tabs:",
                    TabsLayout::ALL
                        .iter()
                        .map(|layout| layout.label().to_owned())
                        .collect(),
                    TabsLayout::ALL
                        .iter()
                        .position(|layout| *layout == state.tabs)
                        .unwrap_or(0),
                ),
                Field::rule(),
                Field::group("Appearance"),
                Field::choice(
                    Id::Theme,
                    "Theme:",
                    ThemeKind::ALL
                        .iter()
                        .map(|kind| kind.label().to_owned())
                        .collect(),
                    ThemeKind::ALL
                        .iter()
                        .position(|kind| *kind == state.theme)
                        .unwrap_or(0),
                ),
            ];
            if let Some(error) = &state.error {
                fields.push(Field::error(error.clone()));
            }
            ctl.dialog = Some(Dialog::Settings(state));
            Some(Form {
                title: "Settings".to_owned(),
                fields,
                ok: "OK".to_owned(),
                ok_enabled: true,
                close: false,
                width: 480.0,
                side: Vec::new(),
            })
        }
        Dialog::Color(state) => {
            let rgb = Rgb::new(
                f64::from(state.color[0]) / 255.0,
                f64::from(state.color[1]) / 255.0,
                f64::from(state.color[2]) / 255.0,
            );
            let form = Form {
                title: if state.fill {
                    "Fill color".to_owned()
                } else {
                    "Stroke color".to_owned()
                },
                fields: vec![
                    Field::color(Id::Color, "Color:", state.color).focused(),
                    Field::note(colour::describe(rgb)),
                ],
                ok: "OK".to_owned(),
                ok_enabled: true,
                close: false,
                width: 400.0,
                side: Vec::new(),
            };
            ctl.dialog = Some(Dialog::Color(state));
            Some(form)
        }
        Dialog::AddText(state) => {
            let problem = ctl.add_text_problem(&state);
            let form = add_text_form(&state, problem);
            ctl.dialog = Some(Dialog::AddText(state));
            Some(form)
        }
        Dialog::EditObject(state) => {
            let mut fields = Vec::new();
            if state.info.text.is_some() {
                fields.push(
                    Field {
                        kind: Kind::Multiline,
                        ..Field::text(Id::Text, "", state.text.clone())
                    }
                    .focused(),
                );
            }
            if state.info.font_size.is_some() {
                fields.push(Field::number(Id::Size, "Size:", state.size, "pt"));
            }
            if let Some(fill) = state.fill {
                fields.push(Field::color(Id::Fill, "Fill color:", bytes_of(fill)));
            }
            if let Some(stroke) = state.stroke {
                fields.push(Field::color(Id::Stroke, "Stroke color:", bytes_of(stroke)));
            }
            if state.info.line_width.is_some() {
                fields.push(Field::number(
                    Id::LineWidth,
                    "Line width:",
                    state.width,
                    "pt",
                ));
            }
            fields.push(Field::number(Id::Opacity, "Opacity:", state.opacity, "%"));
            let form = Form {
                title: format!("Edit {}", state.info.kind.label()),
                fields,
                ok: "OK".to_owned(),
                ok_enabled: true,
                close: false,
                width: 380.0,
                side: Vec::new(),
            };
            ctl.dialog = Some(Dialog::EditObject(state));
            Some(form)
        }
        Dialog::New(window) => {
            let form = new_form(&window);
            ctl.dialog = Some(Dialog::New(window));
            Some(form)
        }
        Dialog::Page(dialog) => {
            let form = page_form(&dialog, ctl, previews);
            ctl.dialog = Some(Dialog::Page(dialog));
            Some(form)
        }
        Dialog::Print(mut dialog) => {
            let form = crate::printform::form(&mut dialog, &mut ctl.shell, &mut previews.print);
            ctl.dialog = Some(Dialog::Print(dialog));
            Some(form)
        }
        other => {
            ctl.dialog = Some(other);
            None
        }
    }
}

/// File > New, as Python's window: PDF document with its page size, Image with its source.
fn new_form(window: &NewDocument) -> Form {
    let pdf = window.kind == NewKind::Pdf;
    let image = !pdf;
    let dot = |id: Id, label: &str, on: bool| {
        Field::radio(id, "", vec![label.to_owned()], usize::from(!on))
    };
    let mut sizes: Vec<String> = newdialog::SIZES
        .iter()
        .map(|size| size.label().to_owned())
        .collect();
    sizes.push(newdialog::CUSTOM.to_owned());
    let side = |id: Id, label: &str, value: f64| Field {
        enabled: pdf && window.custom(),
        ..Field::number(id, label, value, "mm").spin(
            newdialog::MM_RANGE.0,
            newdialog::MM_RANGE.1,
            0.1,
        )
    };
    let mut fields = vec![
        dot(Id::NewPdf, "PDF document", pdf),
        Field::group("Page Size"),
        Field {
            enabled: pdf,
            narrow: true,
            ..Field::choice(Id::Paper, "Size:", sizes, window.size)
        },
        side(Id::PaperWidth, "Width:", window.width_mm),
        side(Id::PaperHeight, "Height:", window.height_mm),
        Field {
            enabled: pdf,
            ..Field::radio(
                Id::Orientation,
                "",
                vec!["Portrait".to_owned(), "Landscape".to_owned()],
                usize::from(window.landscape),
            )
        },
        Field::group(""),
        dot(Id::NewImage, "Image", image),
        Field::group("Source"),
    ];
    let empty = !(window.clip.is_some() && window.from_clip);
    let mut sources = Vec::new();
    match &window.clip {
        Some(_) => {
            let (w, h) = window.pixels();
            let (w, h) = if window.from_clip {
                (w, h)
            } else {
                clip_pixels(window)
            };
            sources.push(format!("From the clipboard: {w} × {h} pixels"));
        }
        None => fields.push(Field::note("From the clipboard (no image copied)")),
    }
    sources.push("Empty (white)".to_owned());
    fields.push(Field {
        enabled: image,
        ..Field::radio(
            Id::Source,
            "",
            sources,
            usize::from(window.clip.is_some() && empty),
        )
    });
    let pixels = |id: Id, label: &str, value: u32, suffix: &str| Field {
        enabled: image && empty,
        ..Field::number(id, label, f64::from(value), suffix).spin(
            f64::from(newdialog::PIXEL_RANGE.0),
            f64::from(newdialog::PIXEL_RANGE.1),
            1.0,
        )
    };
    fields.push(pixels(Id::PixelsWide, "Pixels:", window.pixels_w, "×"));
    fields.push(pixels(Id::PixelsHigh, "", window.pixels_h, "").beside());
    fields.push(Field {
        enabled: image,
        ..Field::number(Id::Resolution, "Resolution:", window.dpi, "dpi").spin(
            newdialog::DPI_RANGE.0,
            newdialog::DPI_RANGE.1,
            1.0,
        )
    });
    let (w, h) = window.paper_mm();
    fields.push(Field::note(format!("= {w:.1} × {h:.1} mm")));
    if let Some(problem) = &window.error {
        fields.push(Field::error(problem.clone()));
    }
    Form {
        title: "New".to_owned(),
        fields,
        side: Vec::new(),
        ok: "Create".to_owned(),
        ok_enabled: true,
        close: false,
        width: 400.0,
    }
}

/// The pixels of the clipboard's picture, whichever source is chosen.
fn clip_pixels(window: &NewDocument) -> (u32, u32) {
    NewDocument {
        from_clip: true,
        ..window.clone()
    }
    .pixels()
}

/// What the New window does with what was done in its form.
fn new_event(window: &mut NewDocument, event: Event) {
    let number = |text: &str| number_of(text);
    match event {
        Event::Select(Id::NewPdf, _) => window.kind = NewKind::Pdf,
        Event::Select(Id::NewImage, _) => window.kind = NewKind::Image,
        Event::Select(Id::Paper, at) => {
            window.size = at.min(newdialog::SIZES.len());
            window.size_chosen();
        }
        Event::Select(Id::Orientation, at) => {
            window.landscape = at == 1;
            window.size_chosen();
        }
        Event::Select(Id::Source, at) => {
            window.from_clip = window.clip.is_some() && at == 0;
            window.kind = NewKind::Image;
        }
        Event::Text(id @ (Id::PaperWidth | Id::PaperHeight), text) => {
            if let Some(value) = number(&text) {
                let value = value.clamp(newdialog::MM_RANGE.0, newdialog::MM_RANGE.1);
                if id == Id::PaperWidth {
                    window.width_mm = value;
                } else {
                    window.height_mm = value;
                }
            }
        }
        Event::Text(id @ (Id::PixelsWide | Id::PixelsHigh), text) => {
            if let Some(value) = number(&text) {
                let (low, high) = newdialog::PIXEL_RANGE;
                let value = value.round().clamp(f64::from(low), f64::from(high)) as u32;
                if id == Id::PixelsWide {
                    window.pixels_w = value;
                } else {
                    window.pixels_h = value;
                }
            }
        }
        Event::Text(Id::Resolution, text) => {
            if let Some(value) = number(&text) {
                window.dpi = value
                    .round()
                    .clamp(newdialog::DPI_RANGE.0, newdialog::DPI_RANGE.1);
            }
        }
        _ => {}
    }
}

/// Help > About: the program, its version and whose work it carries (the icons' licence asks
/// for the attribution).
fn about_form() -> Form {
    let mut fields = vec![
        Field::note(format!(
            "PDF object editor.\nVersion {}",
            env!("CARGO_PKG_VERSION")
        )),
        Field::note(format!(
            "Toolbar icons: {}",
            paragraphs(ICON_LICENSE)
                .split(
                    "

"
                )
                .nth(1)
                .unwrap_or_default()
        )),
        Field::note("Pages are drawn with PDFium (pdfium.dll, BSD-3-Clause)."),
    ];
    if let Some(trouble) = crate::render::library_error() {
        fields.push(Field::error(trouble));
    }
    Form {
        title: WINDOW_TITLE.to_owned(),
        fields,
        side: Vec::new(),
        ok: String::new(),
        ok_enabled: false,
        close: true,
        width: 340.0,
    }
}

/// A text file's paragraphs, each on one line: the window breaks them where they fit.
fn paragraphs(text: &str) -> String {
    text.replace("\r\n", "\n")
        .trim()
        .split("\n\n")
        .map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// How many letters a line of a [`Kind::Pair`]'s text holds (Python breaks at about this).
const PAIR_CHARS: usize = 54;

/// Help > Shortcuts: Python's message box, row for row: the information sign, the keys in
/// bold and what they do beside them.
fn shortcuts_form() -> Form {
    let fields = SHORTCUT_ROWS
        .iter()
        .enumerate()
        .map(|(row, (keys, what))| Field {
            label: (*keys).to_owned(),
            text: (*what).to_owned(),
            info: row == 0,
            ..Field::new(Id::Text, Kind::Pair)
        })
        .collect();
    Form {
        title: "Shortcuts".to_owned(),
        fields,
        side: Vec::new(),
        ok: String::new(),
        ok_enabled: false,
        close: true,
        width: 620.0,
    }
}

fn add_text_form(state: &AddText, problem: Option<String>) -> Form {
    let names: Vec<String> = state.faces.iter().map(|(_, name)| name.clone()).collect();
    let selected = state
        .faces
        .iter()
        .position(|(id, _)| Some(id) == state.face.as_ref())
        .unwrap_or(0);
    let mut fields = vec![
        Field {
            kind: Kind::Multiline,
            hint: "Text to add (Enter for a new line)".to_owned(),
            ..Field::text(Id::Text, "", state.text.clone())
        }
        .focused(),
        Field::choice(
            Id::Font,
            "Font:",
            if names.is_empty() {
                vec!["(none)".to_owned()]
            } else {
                names
            },
            selected,
        ),
        Field::button(Id::FontFile, "From file…").beside(),
        Field::number(Id::Size, "Size:", state.size, "pt"),
        Field::color(Id::Color, "Color:", bytes_of(state.color)),
    ];
    let ready = !state.text.trim().is_empty() && problem.is_none();
    if let Some(problem) = problem {
        fields.push(Field::error(problem));
    }
    Form {
        title: "Add Text".to_owned(),
        fields,
        ok: "Insert".to_owned(),
        ok_enabled: ready,
        close: false,
        width: 480.0,
        side: Vec::new(),
    }
}

/// The page choices a window offers: which pages, in the order of its list.
fn scope_choices(allow_all: bool) -> Vec<Choice> {
    if allow_all {
        vec![Choice::Current, Choice::All, Choice::Range]
    } else {
        vec![Choice::Current, Choice::Range]
    }
}

fn scope_fields(dialog: &PageDialog, title: &str, allow_all: bool) -> Vec<Field> {
    let choices = scope_choices(allow_all);
    // the last choice (the range) is the radio dot before the box that takes the range
    let options = choices
        .iter()
        .filter_map(|choice| match choice {
            Choice::Current => Some(format!("Current page ({})", dialog.page + 1)),
            Choice::All => Some(format!("All pages ({})", dialog.count)),
            Choice::Range => None,
        })
        .collect();
    let selected = choices
        .iter()
        .position(|choice| *choice == dialog.choice)
        .filter(|_| dialog.choice != Choice::Range)
        .unwrap_or(usize::MAX);
    vec![
        Field::group(title),
        Field::radio(Id::Scope, "", options, selected),
        Field {
            hint: "e.g. 1-3, 5, 8-".to_owned(),
            ..Field::text(Id::Range, "Pages:", dialog.range.clone())
        }
        .pick(dialog.choice == Choice::Range),
    ]
}

fn position_field(dialog: &PageDialog, title: &str) -> Vec<Field> {
    vec![
        Field::group(title),
        Field::radio(
            Id::Position,
            "",
            vec![
                "Before current page".to_owned(),
                "After current page".to_owned(),
            ],
            usize::from(dialog.position == Position::After),
        ),
    ]
}

/// The four numbers of a box, two to a line as Python has them: left margin beside width,
/// bottom margin beside height.
fn box_fields(ids: fn(usize) -> Id, fields: BoxFields) -> Vec<Field> {
    let field = |row: usize| {
        let label = BoxFields::LABELS.get(row).copied().unwrap_or_default();
        let value = fields.0.get(row).copied().unwrap_or_default();
        Field::number(ids(row), label, value, "points")
    };
    vec![field(0), field(2).beside(), field(1), field(3).beside()]
}

fn content_fields(dialog: &PageDialog) -> Vec<Field> {
    let mut fields = vec![
        Field::group("Content Size"),
        Field::button(Id::ContentIsPage, "Page size is content size"),
    ];
    fields.extend(box_fields(Id::ContentBox, dialog.content));
    fields
}

fn page_form(dialog: &PageDialog, ctl: &mut Controller, previews: &mut Previews) -> Form {
    let mut fields = Vec::new();
    let mut side = Vec::new();
    match &dialog.kind {
        PageKind::Delete => fields.extend(scope_fields(dialog, "Pages", false)),
        PageKind::Export => {
            fields.extend(scope_fields(dialog, "Pages", true));
            fields.push(Field::group(""));
            fields.push(Field::note(
                "The chosen pages are saved to a new PDF file; the open document does not change.",
            ));
        }
        PageKind::Rotate => {
            let turns = [90, -90, 180];
            fields.push(Field {
                narrow: true,
                ..Field::choice(
                    Id::Turn,
                    "Orientation:",
                    turns
                        .iter()
                        .map(|degrees| degrees_text(*degrees).to_owned())
                        .collect(),
                    turns
                        .iter()
                        .position(|degrees| *degrees == dialog.degrees)
                        .unwrap_or(0),
                )
            });
            fields.extend(scope_fields(dialog, "Pages", true));
        }
        PageKind::Move => {
            fields.push(Field::number(
                Id::Target,
                format!("New position of page {}:", dialog.page + 1),
                dialog.target as f64,
                "",
            ));
            fields.push(Field::note(
                "The page moves to this number; the other pages shift.",
            ));
        }
        PageKind::Insert => {
            fields.extend(position_field(dialog, "Insert Page"));
            fields.push(Field::group("Page Size"));
            fields.extend(box_fields(Id::MediaBox, dialog.media));
            fields.extend(content_fields(dialog));
        }
        PageKind::Layout => {
            fields.push(Field::group("Page Size"));
            fields.extend(box_fields(Id::MediaBox, dialog.media));
            fields.extend(content_fields(dialog));
            let turns = [0, 90, 180, 270];
            fields.push(Field::group(""));
            fields.push(Field {
                narrow: true,
                ..Field::choice(
                    Id::Rotation,
                    "Page Rotate:",
                    turns.iter().map(|degrees| degrees.to_string()).collect(),
                    turns
                        .iter()
                        .position(|degrees| *degrees == dialog.rotation)
                        .unwrap_or(0),
                )
            });
            fields.extend(scope_fields(dialog, "Apply to", true));
        }
        PageKind::Import(path, source) => {
            // as Python lays it out: position, file and range on the left, the source's
            // preview on the right
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            fields.extend(position_field(dialog, "Position"));
            fields.push(Field::group("File"));
            fields.push(Field::note(name));
            fields.push(Field::note(format!("Total Page(s): {}", source.pages)));
            let last = source.pages.max(1);
            let page = dialog.preview_page.clamp(1, last);
            let key = (dialog.serial, page);
            let raster = previews.get(key, || dialog.preview(&ctl.shell, path, source, page));
            let all = dialog.choice != Choice::Range;
            fields.push(Field::group("Page Range"));
            fields.push(Field::radio(
                Id::Scope,
                "",
                vec!["All".to_owned()],
                if all { 0 } else { usize::MAX },
            ));
            fields.push(
                Field {
                    hint: "e.g. 1-3, 5, 8-".to_owned(),
                    ..Field::text(Id::Range, "Pages:", dialog.range.clone())
                }
                .pick(!all),
            );
            fields.push(Field::note(
                "Enter page numbers and/or page ranges separated by commas. For example, 1,3,5-12",
            ));
            side.push(Field::group("Source Document Preview"));
            side.push(Field {
                picture: Some(Picture { key, raster }),
                ..Field::new(Id::Preview, Kind::Picture)
            });
            side.push(Field::number(
                Id::PreviewPage,
                "Preview page:",
                page as f64,
                "",
            ));
        }
    }
    if let Some(error) = &dialog.error {
        fields.push(Field::error(error.clone()));
    }
    frame_groups(&mut fields);
    frame_groups(&mut side);
    let width = match dialog.kind {
        // near Python's own widths (its pictures are taken at 125 %: these are them over 1.25, a
        // little wider where our label column needs it)
        PageKind::Insert | PageKind::Layout => 480.0,
        PageKind::Delete | PageKind::Rotate => 300.0,
        PageKind::Export => 320.0,
        PageKind::Import(..) => 744.0,
        _ => 340.0,
    };
    Form {
        title: dialog.title().to_owned(),
        fields,
        ok: dialog.ok_text().to_owned(),
        ok_enabled: true,
        close: false,
        width,
        side,
    }
}

// ---------------------------------------------------------------------- what is done

/// The text of the form's second button when it is neither Cancel nor Close (empty: the usual).
pub fn cancel_text(ctl: &Controller) -> &'static str {
    match ctl.dialog {
        Some(Dialog::Approve(_)) => "Deny",
        _ => "",
    }
}

/// Carry out what the person did in the form of the window that is waiting.
pub fn handle(ctl: &mut Controller, event: Event) {
    if ctl.printing.is_some() {
        if event == Event::Cancel {
            ctl.cancel_print();
        }
        return;
    }
    let Some(dialog) = ctl.dialog.take() else {
        return;
    };
    match dialog {
        Dialog::Approve(approval) => match event {
            Event::Ok => ctl.approval_answer = Some((approval.job, true)),
            Event::Cancel => ctl.approval_answer = Some((approval.job, false)),
            _ => ctl.dialog = Some(Dialog::Approve(approval)),
        },
        Dialog::About | Dialog::Shortcuts => match event {
            Event::Ok | Event::Cancel => {}
            _ => ctl.dialog = Some(dialog),
        },
        Dialog::Print(dialog) => crate::printform::handle(ctl, dialog, event),
        Dialog::Password(mut dialog) => match event {
            Event::Text(Id::Password, text) => {
                dialog.password = text;
                ctl.dialog = Some(Dialog::Password(dialog));
            }
            Event::Ok => match dialog.try_password(&mut ctl.shell) {
                Step::Asking => ctl.dialog = Some(Dialog::Password(dialog)),
                Step::Done => {}
                Step::Unlocked(path, source) => {
                    ctl.open_page_dialog(PageKind::Import(path, source));
                }
            },
            Event::Cancel => {}
            _ => ctl.dialog = Some(Dialog::Password(dialog)),
        },
        Dialog::Settings(mut state) => match event {
            Event::Check(Id::Explorer, on) => {
                state.explorer = on;
                ctl.dialog = Some(Dialog::Settings(state));
            }
            Event::Check(Id::Viewer, on) => {
                state.viewer = on;
                ctl.dialog = Some(Dialog::Settings(state));
            }
            Event::Select(Id::Tabs, at) => {
                if let Some(layout) = TabsLayout::ALL.get(at) {
                    state.tabs = *layout;
                }
                ctl.dialog = Some(Dialog::Settings(state));
            }
            Event::Select(Id::Theme, at) => {
                if let Some(kind) = ThemeKind::ALL.get(at) {
                    state.theme = *kind;
                }
                ctl.dialog = Some(Dialog::Settings(state));
            }
            Event::Press(Id::DefaultApps) => {
                let _ = shellreg::quiet("cmd")
                    .args(["/c", "start", "", shellreg::DEFAULT_APPS_PAGE])
                    .spawn();
                ctl.dialog = Some(Dialog::Settings(state));
            }
            Event::Ok => ctl.answer_settings(state, true, false),
            Event::Cancel => ctl.answer_settings(state, false, true),
            _ => ctl.dialog = Some(Dialog::Settings(state)),
        },
        Dialog::Color(mut state) => match event {
            Event::Color(Id::Color, color) => {
                state.color = color;
                ctl.dialog = Some(Dialog::Color(state));
            }
            Event::Text(Id::Color, text) => {
                if let Some(color) = color_of_hex(&text) {
                    state.color = color;
                }
                ctl.dialog = Some(Dialog::Color(state));
            }
            Event::Ok => ctl.answer_color(state, Some(true)),
            Event::Cancel => ctl.answer_color(state, Some(false)),
            _ => ctl.dialog = Some(Dialog::Color(state)),
        },
        Dialog::AddText(mut state) => match event {
            Event::Text(Id::Text, text) => {
                state.text = text;
                ctl.dialog = Some(Dialog::AddText(state));
            }
            Event::Text(Id::Size, text) => {
                if let Some(size) = number_of(&text) {
                    state.size = size.clamp(TEXT_SIZES.0, TEXT_SIZES.1);
                }
                ctl.dialog = Some(Dialog::AddText(state));
            }
            Event::Select(Id::Font, at) => {
                if let Some((id, _)) = state.faces.get(at) {
                    state.face = Some(id.clone());
                }
                ctl.dialog = Some(Dialog::AddText(state));
            }
            Event::Color(Id::Color, color) => {
                state.color = floats_of(color);
                ctl.dialog = Some(Dialog::AddText(state));
            }
            Event::Text(Id::Color, text) => {
                if let Some(color) = color_of_hex(&text) {
                    state.color = floats_of(color);
                }
                ctl.dialog = Some(Dialog::AddText(state));
            }
            Event::Press(Id::FontFile) => ctl.answer_add_text(state, Some(AddTextAnswer::FontFile)),
            Event::Ok => ctl.answer_add_text(state, Some(AddTextAnswer::Insert)),
            Event::Cancel => ctl.answer_add_text(state, Some(AddTextAnswer::Cancel)),
            _ => ctl.dialog = Some(Dialog::AddText(state)),
        },
        Dialog::EditObject(mut state) => {
            match event {
                Event::Text(Id::Text, text) => state.text = text,
                Event::Text(Id::Size, text) => {
                    if let Some(size) = number_of(&text) {
                        state.size = size.clamp(TEXT_SIZES.0, TEXT_SIZES.1);
                    }
                }
                Event::Text(Id::LineWidth, text) => {
                    if let Some(width) = number_of(&text) {
                        state.width = width.clamp(0.0, 200.0);
                    }
                }
                Event::Text(Id::Opacity, text) => {
                    if let Some(percent) = number_of(&text) {
                        state.opacity = percent.clamp(0.0, 100.0);
                    }
                }
                Event::Color(id @ (Id::Fill | Id::Stroke), color) => {
                    set_object_color(&mut state, id, color);
                }
                Event::Text(id @ (Id::Fill | Id::Stroke), text) => {
                    if let Some(color) = color_of_hex(&text) {
                        set_object_color(&mut state, id, color);
                    }
                }
                Event::Ok => return ctl.answer_edit_object(state, Some(true)),
                Event::Cancel => return ctl.answer_edit_object(state, Some(false)),
                _ => {}
            }
            ctl.dialog = Some(Dialog::EditObject(state));
        }
        Dialog::New(mut window) => match event {
            Event::Ok => {
                if !window.create(&mut ctl.shell) {
                    ctl.dialog = Some(Dialog::New(window));
                }
            }
            Event::Cancel => {}
            other => {
                new_event(&mut window, other);
                ctl.dialog = Some(Dialog::New(window));
            }
        },
        Dialog::Page(mut dialog) => {
            let done = match event {
                Event::Ok => dialog.apply(&mut ctl.shell),
                Event::Cancel => true,
                other => {
                    page_event(&mut dialog, other);
                    false
                }
            };
            if !done {
                ctl.dialog = Some(Dialog::Page(dialog));
            }
        }
        other => ctl.dialog = Some(other),
    }
}

/// The box a box field belongs to, and its place in the box.
fn box_of(dialog: &mut PageDialog, id: Id) -> Option<(&mut BoxFields, usize)> {
    match id {
        Id::MediaBox(row) => Some((&mut dialog.media, row)),
        Id::ContentBox(row) => Some((&mut dialog.content, row)),
        _ => None,
    }
}

/// What a page window does with what was done in its form.
fn page_event(dialog: &mut PageDialog, event: Event) {
    match event {
        Event::Text(Id::Range, text) => {
            dialog.range = text;
            dialog.range_typed();
        }
        Event::Text(Id::Target, text) => {
            if let Some(target) = number_of(&text) {
                dialog.target = (target.round().max(1.0) as usize).clamp(1, dialog.count.max(1));
            }
        }
        Event::Text(Id::PreviewPage, text) => {
            if let Some(page) = number_of(&text) {
                dialog.preview_page = page.round().max(1.0) as usize;
                if let PageKind::Import(_, source) = &dialog.kind {
                    let pages = source.pages;
                    dialog.clamp_preview(pages);
                }
            }
        }
        Event::Text(id @ (Id::MediaBox(_) | Id::ContentBox(_)), text) => {
            if let (Some(value), Some((fields, row))) = (number_of(&text), box_of(dialog, id))
                && let Some(slot) = fields.0.get_mut(row)
            {
                let range = BoxFields::range(row);
                *slot = value.clamp(*range.start(), *range.end());
            }
        }
        // the dot before the box of the range
        Event::Select(Id::Range, _) => dialog.choice = Choice::Range,
        Event::Select(Id::Scope, at) => {
            let importing = matches!(dialog.kind, PageKind::Import(..));
            let allow_all = !matches!(dialog.kind, PageKind::Delete);
            let choice = if importing {
                [Choice::All].get(at).copied()
            } else {
                scope_choices(allow_all).get(at).copied()
            };
            if let Some(choice) = choice {
                dialog.choice = choice;
            }
        }
        Event::Select(Id::Position, at) => {
            dialog.position = if at == 1 {
                Position::After
            } else {
                Position::Before
            };
        }
        Event::Select(Id::Turn, at) => {
            if let Some(degrees) = [90, -90, 180].get(at) {
                dialog.degrees = *degrees;
            }
        }
        Event::Select(Id::Rotation, at) => {
            if let Some(degrees) = [0, 90, 180, 270].get(at) {
                dialog.rotation = *degrees;
            }
        }
        Event::Press(Id::ContentIsPage) => dialog.content_is_page(),
        _ => {}
    }
}

/// Edit Object: a colour was picked for the fill or the stroke, if the object has one.
fn set_object_color(state: &mut EditObjectState, id: Id, color: [u8; 3]) {
    let slot = if id == Id::Fill {
        &mut state.fill
    } else {
        &mut state.stroke
    };
    if slot.is_some() {
        *slot = Some(floats_of(color));
    }
}
