//! Interactive form fields (`/AcroForm`): listing them and filling them in.
//!
//! A field's value lives in the field (`/V`), not on the page; the widget annotation
//! only draws it. So filling a form is two writes: the value, and an appearance stream
//! (`/AP`) for the widget, so a viewer that does not rebuild appearances still shows the
//! answer. `/NeedAppearances` is set only when that appearance falls short (see
//! `viewer_should_redraw`): it draws Latin-1 plus the Turkish letters, in Helvetica.
//!
//! The file is hostile input: the field tree is walked with a depth limit, a visited set
//! and a count limit, and every lookup goes through `get()` and `Option`.

use std::collections::{BTreeMap, BTreeSet};

use crate::convert::{number, resolved};
use crate::file::{FileError, PdfFile, Result};
use crate::pages::{text_of, text_string};

/// How deep the field tree is followed.
const MAX_DEPTH: usize = 32;

/// How many fields are read; more are ignored.
const MAX_FIELDS: usize = 10_000;

/// How many characters one text value may have.
const MAX_VALUE: usize = 32_768;

/// `/Ff` bit 1: the user cannot change the field.
const FF_READ_ONLY: i64 = 1;
/// `/Ff` bit 2: the field must have a value before the form is sent.
const FF_REQUIRED: i64 = 1 << 1;
/// `/Ff` bit 13 (text): several lines.
const FF_MULTILINE: i64 = 1 << 12;
/// `/Ff` bit 16 (button): radio button.
const FF_RADIO: i64 = 1 << 15;
/// `/Ff` bit 17 (button): push button.
const FF_PUSH: i64 = 1 << 16;
/// `/Ff` bit 18 (choice): drop-down list, not a list box.
const FF_COMBO: i64 = 1 << 17;
/// `/Ff` bit 19 (choice): the user may type a value that is not in the list.
const FF_EDIT: i64 = 1 << 18;
/// `/Ff` bit 22 (choice): several options of a list box may be chosen.
const FF_MULTI_SELECT: i64 = 1 << 21;

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFieldKind {
    /// A text box.
    Text,
    /// A check box: on or off.
    CheckBox,
    /// One choice among several widgets of a field.
    RadioButton,
    /// A drop-down list.
    ComboBox,
    /// A list box.
    ListBox,
    /// A button that does something; it holds no value.
    PushButton,
    /// A signature field; it cannot be filled in here.
    Signature,
}

/// One widget (the box drawn on a page) of a field.
#[derive(Debug, Clone, PartialEq)]
pub struct FormWidget {
    /// The page it is on, counted from 0.
    pub page: Option<usize>,
    /// Where it is on that page, as (left, bottom, right, top) in points.
    pub rect: Option<[f64; 4]>,
    /// For a check box or radio button: the state this widget shows when it is on.
    pub on_state: Option<String>,
}

/// One field of the form, as a reader sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    /// The fully qualified name: the partial names (`/T`) from the top, joined by dots.
    pub name: String,
    /// What the field holds.
    pub kind: FormFieldKind,
    /// The value: the text, the chosen option, the on-state of a button that is on, or
    /// empty (a button that is off).
    pub value: String,
    /// The choices: the options of a list, the on-states of a button.
    pub options: Vec<String>,
    /// The user cannot change it.
    pub read_only: bool,
    /// `/MaxLen` of a text box.
    pub max_len: Option<usize>,
    /// A text box of several lines.
    pub multiline: bool,
    /// A list box that takes several choices (`value` then holds them joined by ", ").
    pub multi_select: bool,
    /// The first page the field is on, counted from 0.
    pub page: Option<usize>,
    /// Where the first widget is on that page, as (left, bottom, right, top) in points.
    pub rect: Option<[f64; 4]>,
    /// Every widget of the field, in file order.
    pub widgets: Vec<FormWidget>,
    /// The field must be filled in (`/Ff` bit 2).
    pub required: bool,
    /// The value Reset Form gives back (`/DV`); empty or `Off` when there is none.
    pub default: String,
    /// A drop-down list the user may also type into.
    pub editable: bool,
}

/// An answer for a field.
#[derive(Debug, Clone, PartialEq)]
pub enum FormValue {
    /// Text for a text box or a list, the on-state for a radio button.
    Text(String),
    /// On or off for a check box.
    Checked(bool),
    /// Several choices of a multi-select list box (one is fine too).
    List(Vec<String>),
}

/// Why a form could not be filled in.
#[derive(Debug, Clone, PartialEq)]
pub enum FormError {
    /// The form has no field with this name.
    NoSuchField(String),
    /// The field is read-only.
    ReadOnly(String),
    /// A push button or a signature holds no value.
    NotFillable(String),
    /// A check box wants `true`/`false`, the others want text.
    WrongType {
        /// The field.
        field: String,
        /// What it wants.
        wants: &'static str,
    },
    /// The text is not one of the field's options; the options are named.
    NotAnOption {
        /// The field.
        field: String,
        /// What it accepts.
        options: Vec<String>,
    },
    /// The text is longer than the field takes.
    TooLong {
        /// The field.
        field: String,
        /// The most characters it takes.
        max: usize,
    },
}

impl std::fmt::Display for FormError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchField(name) => write!(f, "the form has no field named {name:?}"),
            Self::ReadOnly(name) => write!(f, "the field {name:?} is read-only"),
            Self::NotFillable(name) => {
                write!(
                    f,
                    "the field {name:?} is a button or signature; it holds no value"
                )
            }
            Self::WrongType { field, wants } => {
                write!(f, "the field {field:?} takes {wants}")
            }
            Self::NotAnOption { field, options } => {
                write!(f, "the field {field:?} accepts only one of {options:?}")
            }
            Self::TooLong { field, max } => {
                write!(f, "the field {field:?} takes at most {max} characters")
            }
        }
    }
}

/// A terminal field: the object that holds the value, and the widgets that draw it.
struct Terminal {
    id: lopdf::ObjectId,
    name: String,
    widgets: Vec<lopdf::ObjectId>,
}

impl PdfFile {
    /// Every field of the form, in file order. A file without a form has none.
    pub fn form_fields(&self) -> Vec<FormField> {
        let file = self.shared();
        let file = file.borrow();
        let pages = widget_pages(&file, &self.page_ids());
        terminals(&file)
            .iter()
            .map(|terminal| describe(&file, terminal, &pages))
            .collect()
    }

    /// The file as it goes on paper: every drop-down list is a text box with the chosen text.
    /// PDFium draws an arrow button into a list whose looks it makes itself, which belongs on
    /// the screen only. `None` when there is no such list; the file itself is not changed.
    pub fn paper_bytes(&self) -> Option<Vec<u8>> {
        let file = self.shared();
        let file = file.borrow();
        let lists: Vec<Terminal> = terminals(&file)
            .into_iter()
            .filter(|terminal| kind_of(&file, terminal.id) == FormFieldKind::ComboBox)
            .collect();
        if lists.is_empty() {
            return None;
        }
        let mut copy = file.clone();
        for list in &lists {
            let shown = shown_choice(&file, list.id);
            let kept = flags(&file, list.id) & (FF_READ_ONLY | FF_REQUIRED);
            let dict = copy.get_dictionary_mut(list.id).ok()?;
            dict.set("FT", lopdf::Object::Name(b"Tx".to_vec()));
            dict.set("Ff", lopdf::Object::Integer(kept));
            dict.set("V", text_string(&shown));
        }
        let mut out = Vec::new();
        copy.save_to(&mut out).ok()?;
        Some(out)
    }

    /// Fill in fields by name. Nothing is written for a name that fails; the caller
    /// (the document layer) puts the file back when this returns an error.
    pub fn fill_form(&self, values: &[(String, FormValue)]) -> Result<()> {
        let file = self.shared();
        let mut file = file.borrow_mut();
        let all = terminals(&file);
        let mut redraw = false;
        for (name, value) in values {
            let terminal = all
                .iter()
                .find(|terminal| terminal.name == *name)
                .ok_or_else(|| form_error(FormError::NoSuchField(name.clone())))?;
            fill_one(&mut file, terminal, value)?;
            redraw |= viewer_should_redraw(&file, terminal, value);
        }
        if redraw {
            need_appearances(&mut file);
        }
        Ok(())
    }
}

fn form_error(error: FormError) -> FileError {
    FileError::Form(error)
}

// ---------------------------------------------------------------------- reading

fn terminals(file: &lopdf::Document) -> Vec<Terminal> {
    let mut out = Vec::new();
    let Some(roots) = acro_form(file)
        .and_then(|form| form.get(b"Fields").ok())
        .and_then(|fields| resolved(file, fields))
        .and_then(|fields| fields.as_array().ok())
    else {
        return out;
    };
    let mut seen = BTreeSet::new();
    for root in roots {
        if let lopdf::Object::Reference(id) = root {
            walk(file, *id, "", 0, &mut out, &mut seen);
        }
    }
    out
}

fn acro_form(file: &lopdf::Document) -> Option<&lopdf::Dictionary> {
    let root = file.trailer.get(b"Root").ok()?;
    let catalog = resolved(file, root)?.as_dict().ok()?;
    let form = resolved(file, catalog.get(b"AcroForm").ok()?)?;
    form.as_dict().ok()
}

fn walk(
    file: &lopdf::Document,
    id: lopdf::ObjectId,
    prefix: &str,
    depth: usize,
    out: &mut Vec<Terminal>,
    seen: &mut BTreeSet<lopdf::ObjectId>,
) {
    if depth > MAX_DEPTH || out.len() >= MAX_FIELDS || !seen.insert(id) {
        return;
    }
    let Ok(dict) = file.get_dictionary(id) else {
        return;
    };
    let partial = dict
        .get(b"T")
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_str().ok())
        .map(text_of);
    let name = match (prefix.is_empty(), partial) {
        (_, None) => prefix.to_owned(),
        (true, Some(partial)) => partial,
        (false, Some(partial)) => format!("{prefix}.{partial}"),
    };
    let kids: Vec<lopdf::ObjectId> = dict
        .get(b"Kids")
        .ok()
        .and_then(|kids| resolved(file, kids))
        .and_then(|kids| kids.as_array().ok())
        .map(|kids| {
            kids.iter()
                .filter_map(|kid| match kid {
                    lopdf::Object::Reference(id) => Some(*id),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let named_kids: Vec<lopdf::ObjectId> = kids
        .iter()
        .copied()
        .filter(|kid| {
            file.get_dictionary(*kid)
                .is_ok_and(|kid| kid.get(b"T").is_ok())
        })
        .collect();
    if !named_kids.is_empty() {
        for kid in named_kids {
            walk(file, kid, &name, depth + 1, out, seen);
        }
        return;
    }
    if name.is_empty() {
        return;
    }
    let widgets = if kids.is_empty() { vec![id] } else { kids };
    out.push(Terminal { id, name, widgets });
}

/// A field attribute, from the field or the nearest parent that has it.
fn inherited<'a>(
    file: &'a lopdf::Document,
    id: lopdf::ObjectId,
    key: &[u8],
) -> Option<&'a lopdf::Object> {
    let mut at = id;
    for _ in 0..MAX_DEPTH {
        let dict = file.get_dictionary(at).ok()?;
        if let Ok(value) = dict.get(key) {
            return resolved(file, value);
        }
        at = match dict.get(b"Parent").ok()? {
            lopdf::Object::Reference(parent) => *parent,
            _ => return None,
        };
    }
    None
}

/// What a list shows for its value: an option may be a pair of what is stored and what is read.
fn shown_choice(file: &lopdf::Document, id: lopdf::ObjectId) -> String {
    let value = current_value(file, id);
    let options = inherited(file, id, b"Opt").and_then(|options| options.as_array().ok());
    options
        .into_iter()
        .flatten()
        .filter_map(|option| resolved(file, option)?.as_array().ok())
        .find_map(|pair| {
            let stored = text_value(file, pair.first()?)?;
            (stored == value).then(|| text_value(file, pair.get(1)?))?
        })
        .unwrap_or(value)
}

fn flags(file: &lopdf::Document, id: lopdf::ObjectId) -> i64 {
    inherited(file, id, b"Ff")
        .and_then(|object| object.as_i64().ok())
        .unwrap_or(0)
}

fn kind_of(file: &lopdf::Document, id: lopdf::ObjectId) -> FormFieldKind {
    let ff = flags(file, id);
    let field_type = inherited(file, id, b"FT").and_then(|object| object.as_name().ok());
    match field_type {
        Some(b"Btn") if ff & FF_PUSH != 0 => FormFieldKind::PushButton,
        Some(b"Btn") if ff & FF_RADIO != 0 => FormFieldKind::RadioButton,
        Some(b"Btn") => FormFieldKind::CheckBox,
        Some(b"Ch") if ff & FF_COMBO != 0 => FormFieldKind::ComboBox,
        Some(b"Ch") => FormFieldKind::ListBox,
        Some(b"Sig") => FormFieldKind::Signature,
        _ => FormFieldKind::Text,
    }
}

/// A name or text object as text.
fn text_value(file: &lopdf::Document, object: &lopdf::Object) -> Option<String> {
    match resolved(file, object)? {
        lopdf::Object::Name(name) => Some(text_of(name)),
        lopdf::Object::String(bytes, _) => Some(text_of(bytes)),
        _ => None,
    }
}

fn current_value(file: &lopdf::Document, id: lopdf::ObjectId) -> String {
    match inherited(file, id, b"V") {
        Some(lopdf::Object::Array(items)) => items
            .iter()
            .filter_map(|item| text_value(file, item))
            .collect::<Vec<_>>()
            .join(", "),
        Some(object) => text_value(file, object).unwrap_or_default(),
        None => String::new(),
    }
}

/// The on-states a widget can show: the names in `/AP /N` other than `Off`.
fn on_states(file: &lopdf::Document, widget: lopdf::ObjectId) -> Vec<String> {
    let normal = file
        .get_dictionary(widget)
        .ok()
        .and_then(|dict| dict.get(b"AP").ok())
        .and_then(|ap| resolved(file, ap))
        .and_then(|ap| ap.as_dict().ok())
        .and_then(|ap| ap.get(b"N").ok())
        .and_then(|normal| resolved(file, normal))
        .and_then(|normal| normal.as_dict().ok());
    normal
        .map(|normal| {
            normal
                .iter()
                .map(|(key, _)| text_of(key))
                .filter(|key| key != "Off")
                .collect()
        })
        .unwrap_or_default()
}

fn choices(file: &lopdf::Document, id: lopdf::ObjectId) -> Vec<String> {
    let Some(items) = inherited(file, id, b"Opt").and_then(|opt| opt.as_array().ok()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match resolved(file, item)? {
            lopdf::Object::Array(pair) => text_value(file, pair.first()?),
            other => text_value(file, other),
        })
        .collect()
}

fn rect_of(file: &lopdf::Document, widget: lopdf::ObjectId) -> Option<[f64; 4]> {
    let rect = file
        .get_dictionary(widget)
        .ok()?
        .get(b"Rect")
        .ok()
        .and_then(|rect| resolved(file, rect))?
        .as_array()
        .ok()?;
    let mut values = [0.0; 4];
    for (slot, item) in values.iter_mut().zip(rect) {
        *slot = match resolved(file, item)? {
            lopdf::Object::Integer(n) => *n as f64,
            lopdf::Object::Real(r) => f64::from(*r),
            _ => return None,
        };
    }
    if rect.len() != 4 || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some([
        values[0].min(values[2]),
        values[1].min(values[3]),
        values[0].max(values[2]),
        values[1].max(values[3]),
    ])
}

/// Which page each widget annotation is on.
fn widget_pages(
    file: &lopdf::Document,
    pages: &[lopdf::ObjectId],
) -> BTreeMap<lopdf::ObjectId, usize> {
    let mut map = BTreeMap::new();
    for (index, page) in pages.iter().enumerate() {
        let annots = file
            .get_dictionary(*page)
            .ok()
            .and_then(|dict| dict.get(b"Annots").ok())
            .and_then(|annots| resolved(file, annots))
            .and_then(|annots| annots.as_array().ok());
        for annot in annots.into_iter().flatten() {
            if let lopdf::Object::Reference(id) = annot {
                map.entry(*id).or_insert(index);
            }
        }
    }
    map
}

fn describe(
    file: &lopdf::Document,
    terminal: &Terminal,
    pages: &BTreeMap<lopdf::ObjectId, usize>,
) -> FormField {
    let kind = kind_of(file, terminal.id);
    let ff = flags(file, terminal.id);
    let first = terminal.widgets.first().copied();
    let is_button = matches!(kind, FormFieldKind::CheckBox | FormFieldKind::RadioButton);
    let value = current_value(file, terminal.id);
    let options = if is_button {
        let mut states = Vec::new();
        for widget in &terminal.widgets {
            for state in on_states(file, *widget) {
                if !states.contains(&state) {
                    states.push(state);
                }
            }
        }
        states
    } else {
        choices(file, terminal.id)
    };
    FormField {
        name: terminal.name.clone(),
        kind,
        value: if value == "Off" { String::new() } else { value },
        options,
        read_only: ff & FF_READ_ONLY != 0,
        max_len: inherited(file, terminal.id, b"MaxLen")
            .and_then(|len| len.as_i64().ok())
            .and_then(|len| usize::try_from(len).ok())
            .filter(|len| *len > 0),
        multiline: kind == FormFieldKind::Text && ff & FF_MULTILINE != 0,
        multi_select: kind == FormFieldKind::ListBox && ff & FF_MULTI_SELECT != 0,
        page: terminal
            .widgets
            .iter()
            .find_map(|widget| pages.get(widget).copied()),
        rect: first.and_then(|widget| rect_of(file, widget)),
        widgets: terminal
            .widgets
            .iter()
            .map(|widget| FormWidget {
                page: pages.get(widget).copied(),
                rect: rect_of(file, *widget),
                on_state: if is_button {
                    on_states(file, *widget).into_iter().next()
                } else {
                    None
                },
            })
            .collect(),
        required: ff & FF_REQUIRED != 0,
        default: default_value(file, terminal.id),
        editable: kind == FormFieldKind::ComboBox && ff & FF_EDIT != 0,
    }
}

/// `/DV`, read like `/V`.
fn default_value(file: &lopdf::Document, id: lopdf::ObjectId) -> String {
    let value = match inherited(file, id, b"DV") {
        Some(lopdf::Object::Array(items)) => items
            .iter()
            .filter_map(|item| text_value(file, item))
            .collect::<Vec<_>>()
            .join(", "),
        Some(object) => text_value(file, object).unwrap_or_default(),
        None => String::new(),
    };
    if value == "Off" { String::new() } else { value }
}

// ---------------------------------------------------------------------- writing

fn fill_one(file: &mut lopdf::Document, terminal: &Terminal, value: &FormValue) -> Result<()> {
    let name = &terminal.name;
    let kind = kind_of(file, terminal.id);
    if flags(file, terminal.id) & FF_READ_ONLY != 0 {
        return Err(form_error(FormError::ReadOnly(name.clone())));
    }
    match (kind, value) {
        (FormFieldKind::PushButton | FormFieldKind::Signature, _) => {
            Err(form_error(FormError::NotFillable(name.clone())))
        }
        (FormFieldKind::CheckBox, FormValue::Checked(on)) => {
            let state = terminal
                .widgets
                .iter()
                .find_map(|widget| on_states(file, *widget).into_iter().next())
                .unwrap_or_else(|| String::from("Yes"));
            let chosen = if *on { state } else { String::from("Off") };
            set_button(file, terminal, &chosen);
            Ok(())
        }
        // a check box of several widgets ("nein" / "ja"): the on-state names the widget
        (FormFieldKind::CheckBox, FormValue::Text(text)) => {
            let mut states = Vec::new();
            for widget in &terminal.widgets {
                for state in on_states(file, *widget) {
                    if !states.contains(&state) {
                        states.push(state);
                    }
                }
            }
            let chosen = if text.is_empty() {
                "Off"
            } else {
                text.as_str()
            };
            if chosen != "Off" && !states.iter().any(|state| state == chosen) {
                return Err(form_error(FormError::NotAnOption {
                    field: name.clone(),
                    options: states,
                }));
            }
            set_button(file, terminal, chosen);
            Ok(())
        }
        (FormFieldKind::ListBox, FormValue::List(items)) => {
            let options = choices(file, terminal.id);
            let multi = flags(file, terminal.id) & FF_MULTI_SELECT != 0;
            if items.len() > 1 && !multi {
                return Err(form_error(FormError::WrongType {
                    field: name.clone(),
                    wants: "one choice (it is not a multi-select list)",
                }));
            }
            if items.iter().any(|item| !options.contains(item)) {
                return Err(form_error(FormError::NotAnOption {
                    field: name.clone(),
                    options,
                }));
            }
            set_list(file, terminal, items, &options, multi);
            Ok(())
        }
        (FormFieldKind::ComboBox, FormValue::List(items)) if items.len() <= 1 => {
            let text = items.first().cloned().unwrap_or_default();
            fill_one(file, terminal, &FormValue::Text(text))
        }
        (_, FormValue::List(_)) => Err(form_error(FormError::WrongType {
            field: name.clone(),
            wants: "text",
        })),
        (_, FormValue::Checked(_)) => Err(form_error(FormError::WrongType {
            field: name.clone(),
            wants: "text",
        })),
        (FormFieldKind::RadioButton, FormValue::Text(text)) => {
            let mut states = Vec::new();
            for widget in &terminal.widgets {
                states.extend(on_states(file, *widget));
            }
            if !text.is_empty() && text != "Off" && !states.contains(text) {
                return Err(form_error(FormError::NotAnOption {
                    field: name.clone(),
                    options: states,
                }));
            }
            let chosen = if text.is_empty() {
                "Off"
            } else {
                text.as_str()
            };
            set_button(file, terminal, chosen);
            Ok(())
        }
        (FormFieldKind::ComboBox | FormFieldKind::ListBox, FormValue::Text(text)) => {
            let options = choices(file, terminal.id);
            let editable = flags(file, terminal.id) & FF_EDIT != 0;
            if !text.is_empty() && !editable && !options.contains(text) {
                return Err(form_error(FormError::NotAnOption {
                    field: name.clone(),
                    options,
                }));
            }
            if kind == FormFieldKind::ListBox {
                let multi = flags(file, terminal.id) & FF_MULTI_SELECT != 0;
                let items: Vec<String> = if text.is_empty() {
                    Vec::new()
                } else {
                    vec![text.clone()]
                };
                set_list(file, terminal, &items, &options, multi);
            } else {
                set_text(file, terminal, text, kind);
            }
            Ok(())
        }
        (FormFieldKind::Text, FormValue::Text(text)) => {
            let max = inherited(file, terminal.id, b"MaxLen")
                .and_then(|len| len.as_i64().ok())
                .and_then(|len| usize::try_from(len).ok())
                .filter(|len| *len > 0)
                .unwrap_or(MAX_VALUE)
                .min(MAX_VALUE);
            if text.chars().count() > max {
                return Err(form_error(FormError::TooLong {
                    field: name.clone(),
                    max,
                }));
            }
            set_text(file, terminal, text, kind);
            Ok(())
        }
    }
}

/// Whether our simple appearance is worse than what a viewer would build: a character it
/// cannot draw, a multi-line box, or a frame or background (`/MK`) it does not paint.
/// Buttons keep their own appearances. Asking for a redraw is not free: PDFium then drops
/// every appearance in the file, so boxes without `/MK` lose their frames.
fn viewer_should_redraw(file: &lopdf::Document, terminal: &Terminal, value: &FormValue) -> bool {
    let texts: &[String] = match value {
        FormValue::Checked(_) => return false,
        FormValue::Text(text) => std::slice::from_ref(text),
        FormValue::List(items) => items,
    };
    let kind = kind_of(file, terminal.id);
    if !matches!(
        kind,
        FormFieldKind::Text | FormFieldKind::ComboBox | FormFieldKind::ListBox
    ) {
        return false;
    }
    let undrawable = |ch: char| {
        ch != '?' && winansi_code(ch) == b'?' && !EXTRA_GLYPHS.iter().any(|glyph| glyph.0 == ch)
    };
    let multiline = kind == FormFieldKind::Text && flags(file, terminal.id) & FF_MULTILINE != 0;
    let framed = terminal.widgets.iter().any(|widget| {
        file.get_dictionary(*widget)
            .ok()
            .and_then(|dict| dict.get(b"MK").ok())
            .and_then(|mk| resolved(file, mk))
            .and_then(|mk| mk.as_dict().ok())
            .is_some_and(|mk| mk.has(b"BC") || mk.has(b"BG"))
    });
    multiline || framed || texts.iter().any(|text| text.chars().any(undrawable))
}

fn set_button(file: &mut lopdf::Document, terminal: &Terminal, state: &str) {
    if let Ok(dict) = file.get_dictionary_mut(terminal.id) {
        dict.set("V", lopdf::Object::Name(state.as_bytes().to_vec()));
    }
    for widget in &terminal.widgets {
        let mine = on_states(file, *widget);
        let shown = if mine.iter().any(|own| own == state) {
            state
        } else {
            "Off"
        };
        let missing = mine.is_empty() && shown == state && state != "Off";
        if missing {
            give_check_appearance(file, *widget, state);
        }
        if let Ok(dict) = file.get_dictionary_mut(*widget) {
            dict.set("AS", lopdf::Object::Name(shown.as_bytes().to_vec()));
        }
    }
}

fn set_text(file: &mut lopdf::Document, terminal: &Terminal, text: &str, _kind: FormFieldKind) {
    if let Ok(dict) = file.get_dictionary_mut(terminal.id) {
        if text.is_empty() {
            dict.remove(b"V");
        } else {
            dict.set("V", text_string(text));
        }
        dict.remove(b"I");
    }
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    install_appearance(file, terminal, |width, height, da, quadding| {
        text_appearance(&lines, width, height, &da, quadding)
    });
}

/// Choose options of a list box: `/V` (a string for one, an array for several), `/I` (the
/// indices, ascending) and an appearance that highlights them.
fn set_list(
    file: &mut lopdf::Document,
    terminal: &Terminal,
    items: &[String],
    options: &[String],
    multi: bool,
) {
    let mut indices: Vec<usize> = items
        .iter()
        .filter_map(|item| options.iter().position(|option| option == item))
        .collect();
    indices.sort_unstable();
    indices.dedup();
    if let Ok(dict) = file.get_dictionary_mut(terminal.id) {
        match items {
            [] => {
                dict.remove(b"V");
                dict.remove(b"I");
            }
            [one] if !multi => {
                dict.set("V", text_string(one));
                dict.set("I", index_array(&indices));
            }
            _ => {
                let values = indices
                    .iter()
                    .filter_map(|at| options.get(*at))
                    .map(|item| text_string(item))
                    .collect();
                dict.set("V", lopdf::Object::Array(values));
                dict.set("I", index_array(&indices));
            }
        }
    }
    let options = options.to_vec();
    let da = inherited(file, terminal.id, b"DA")
        .and_then(|da| da.as_str().ok())
        .map(parse_da)
        .unwrap_or_default();
    let first_height = terminal
        .widgets
        .iter()
        .find_map(|widget| rect_of(file, *widget))
        .map_or(0.0, |[_, bottom, _, top]| top - bottom);
    let top = list_top(&indices, first_height, list_size(&da));
    if let Ok(dict) = file.get_dictionary_mut(terminal.id) {
        if top > 0 {
            dict.set(
                "TI",
                lopdf::Object::Integer(i64::try_from(top).unwrap_or(0)),
            );
        } else {
            dict.remove(b"TI");
        }
    }
    install_appearance(file, terminal, |width, height, da, quadding| {
        list_appearance(&options, &indices, width, height, &da, quadding)
    });
}

fn index_array(indices: &[usize]) -> lopdf::Object {
    lopdf::Object::Array(
        indices
            .iter()
            .map(|at| lopdf::Object::Integer(i64::try_from(*at).unwrap_or(0)))
            .collect(),
    )
}

/// Give every widget of the field a new normal appearance made by `make`.
fn install_appearance(
    file: &mut lopdf::Document,
    terminal: &Terminal,
    make: impl Fn(f64, f64, DefaultAppearance, i64) -> lopdf::Stream,
) {
    let quadding = inherited(file, terminal.id, b"Q")
        .and_then(|q| q.as_i64().ok())
        .unwrap_or(0);
    let da = inherited(file, terminal.id, b"DA")
        .and_then(|da| da.as_str().ok())
        .map(parse_da)
        .unwrap_or_default();
    for widget in terminal.widgets.clone() {
        let Some([left, bottom, right, top]) = rect_of(file, widget) else {
            continue;
        };
        let (width, height) = (right - left, top - bottom);
        let stream = make(width, height, da, quadding);
        let id = file.add_object(lopdf::Object::Stream(stream));
        if let Ok(dict) = file.get_dictionary_mut(widget) {
            let mut ap = lopdf::Dictionary::new();
            ap.set("N", lopdf::Object::Reference(id));
            dict.set("AP", lopdf::Object::Dictionary(ap));
        }
    }
}

/// The colour of a `/DA` string.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DaColor {
    Gray(f64),
    Rgb([f64; 3]),
    Cmyk([f64; 4]),
}

impl DaColor {
    /// The operator line that sets it as the fill colour.
    fn operator(self) -> String {
        match self {
            Self::Gray(g) => format!("{} g", fmt(g)),
            Self::Rgb([r, g, b]) => format!("{} {} {} rg", fmt(r), fmt(g), fmt(b)),
            Self::Cmyk([c, m, y, k]) => format!("{} {} {} {} k", fmt(c), fmt(m), fmt(y), fmt(k)),
        }
    }
}

/// What a `/DA` string says that the appearance uses: size (0 = fit the box) and colour.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DefaultAppearance {
    size: f64,
    color: DaColor,
}

impl Default for DefaultAppearance {
    fn default() -> Self {
        Self {
            size: 0.0,
            color: DaColor::Gray(0.0),
        }
    }
}

/// Read `/Helv 12 Tf 1 0 0 rg`. The last colour operator wins; a malformed number
/// leaves the default.
fn parse_da(da: &[u8]) -> DefaultAppearance {
    let text = String::from_utf8_lossy(da);
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = DefaultAppearance::default();
    let numbers = |end: usize, count: usize| -> Option<Vec<f64>> {
        let start = end.checked_sub(count)?;
        words
            .get(start..end)?
            .iter()
            .map(|word| {
                word.parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .map(|value| value.clamp(0.0, 1.0))
            })
            .collect()
    };
    for (at, word) in words.iter().enumerate() {
        match *word {
            "Tf" => {
                if let Some(size) = at
                    .checked_sub(1)
                    .and_then(|before| words.get(before))
                    .and_then(|size| size.parse::<f64>().ok())
                    .filter(|size| size.is_finite() && *size >= 0.0)
                {
                    out.size = size.min(MAX_FONT_SIZE);
                }
            }
            "g" => {
                if let Some([g]) = numbers(at, 1).as_deref() {
                    out.color = DaColor::Gray(*g);
                }
            }
            "rg" => {
                if let Some([r, g, b]) = numbers(at, 3).as_deref() {
                    out.color = DaColor::Rgb([*r, *g, *b]);
                }
            }
            "k" => {
                if let Some([c, m, y, k]) = numbers(at, 4).as_deref() {
                    out.color = DaColor::Cmyk([*c, *m, *y, *k]);
                }
            }
            _ => {}
        }
    }
    out
}

/// The largest font size an appearance uses.
const MAX_FONT_SIZE: f64 = 200.0;

/// Helvetica advance widths of ASCII 32..=126, in 1/1000 em.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Turkish letters Helvetica has glyphs for but WinAnsi has no code for: (character, code in
/// the appearance font, glyph name, advance width in 1/1000 em). The codes are WinAnsi control
/// codes nobody uses; the font's `/Differences` binds them to the glyphs.
const EXTRA_GLYPHS: [(char, u8, &str, u16); 6] = [
    ('\u{11F}', 1, "gbreve", 556),
    ('\u{11E}', 2, "Gbreve", 778),
    ('\u{15F}', 3, "scedilla", 500),
    ('\u{15E}', 4, "Scedilla", 667),
    ('\u{131}', 5, "dotlessi", 278),
    ('\u{130}', 6, "Idotaccent", 278),
];

/// WinAnsi codes 128..=159 that Unicode spells with other code points: (character, code, advance
/// width in 1/1000 em).
const WINANSI_HIGH: [(char, u8, u16); 27] = [
    ('\u{20AC}', 0x80, 556),
    ('\u{201A}', 0x82, 222),
    ('\u{192}', 0x83, 556),
    ('\u{201E}', 0x84, 333),
    ('\u{2026}', 0x85, 1000),
    ('\u{2020}', 0x86, 556),
    ('\u{2021}', 0x87, 556),
    ('\u{2C6}', 0x88, 333),
    ('\u{2030}', 0x89, 1000),
    ('\u{160}', 0x8A, 667),
    ('\u{2039}', 0x8B, 333),
    ('\u{152}', 0x8C, 1000),
    ('\u{17D}', 0x8E, 611),
    ('\u{2018}', 0x91, 222),
    ('\u{2019}', 0x92, 222),
    ('\u{201C}', 0x93, 333),
    ('\u{201D}', 0x94, 333),
    ('\u{2022}', 0x95, 350),
    ('\u{2013}', 0x96, 556),
    ('\u{2014}', 0x97, 1000),
    ('\u{2DC}', 0x98, 333),
    ('\u{2122}', 0x99, 1000),
    ('\u{161}', 0x9A, 500),
    ('\u{203A}', 0x9B, 333),
    ('\u{153}', 0x9C, 944),
    ('\u{17E}', 0x9E, 500),
    ('\u{178}', 0x9F, 667),
];

/// The width of a line in Helvetica at `size`, in points. Other characters count as 556
/// (an average lower-case letter).
fn text_width(line: &str, size: f64) -> f64 {
    let thousandths: u64 = line
        .chars()
        .take(MAX_VALUE)
        .map(|ch| {
            if let Some((_, _, _, width)) = EXTRA_GLYPHS.iter().find(|glyph| glyph.0 == ch) {
                return u64::from(*width);
            }
            if let Some((_, _, width)) = WINANSI_HIGH.iter().find(|entry| entry.0 == ch) {
                return u64::from(*width);
            }
            u32::from(ch)
                .checked_sub(32)
                .and_then(|at| HELVETICA.get(usize::try_from(at).ok()?))
                .map_or(556, |width| u64::from(*width))
        })
        .sum();
    thousandths as f64 * size / 1000.0
}

/// A text string as a PDF hex string in the appearance font's encoding (WinAnsi plus
/// [`EXTRA_GLYPHS`]; `?` for what it cannot hold).
fn hex_string(line: &str) -> String {
    let mut out = String::from("<");
    for ch in line.chars() {
        let byte = match EXTRA_GLYPHS.iter().find(|glyph| glyph.0 == ch) {
            Some(glyph) => glyph.1,
            None => winansi_code(ch),
        };
        out.push_str(&format!("{byte:02X}"));
    }
    out.push('>');
    out
}

/// The WinAnsi code of a character, `?` when the encoding has none.
fn winansi_code(ch: char) -> u8 {
    if let Some(entry) = WINANSI_HIGH.iter().find(|entry| entry.0 == ch) {
        return entry.1;
    }
    match u8::try_from(u32::from(ch)) {
        Ok(code) if !(0x80..0xA0).contains(&code) => code,
        _ => b'?',
    }
}

fn helvetica_resources() -> lopdf::Dictionary {
    let mut encoding = lopdf::Dictionary::new();
    encoding.set("Type", lopdf::Object::Name(b"Encoding".to_vec()));
    encoding.set(
        "BaseEncoding",
        lopdf::Object::Name(b"WinAnsiEncoding".to_vec()),
    );
    let mut differences = Vec::new();
    for (_, code, glyph, _) in EXTRA_GLYPHS {
        differences.push(lopdf::Object::Integer(i64::from(code)));
        differences.push(lopdf::Object::Name(glyph.as_bytes().to_vec()));
    }
    encoding.set("Differences", lopdf::Object::Array(differences));
    let mut font = lopdf::Dictionary::new();
    font.set("Type", lopdf::Object::Name(b"Font".to_vec()));
    font.set("Subtype", lopdf::Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", lopdf::Object::Name(b"Helvetica".to_vec()));
    font.set("Encoding", lopdf::Object::Dictionary(encoding));
    let mut fonts = lopdf::Dictionary::new();
    fonts.set("Helv", lopdf::Object::Dictionary(font));
    let mut resources = lopdf::Dictionary::new();
    resources.set("Font", lopdf::Object::Dictionary(fonts));
    resources
}

fn text_appearance(
    lines: &[String],
    width: f64,
    height: f64,
    da: &DefaultAppearance,
    quadding: i64,
) -> lopdf::Stream {
    let single = lines.len() <= 1;
    let size = if da.size > 0.0 {
        da.size
    } else if single {
        // Fit the box: by height, then shrink until the line fits the width.
        let by_height = (height - 4.0).clamp(4.0, 12.0);
        let wide = lines.first().map_or(0.0, |line| text_width(line, 1.0));
        if wide > 0.0 {
            by_height.min(((width - 4.0) / wide).max(4.0))
        } else {
            by_height
        }
    } else {
        12.0
    };
    let mut body = format!(
        "/Tx BMC q 1 1 {} {} re W n BT /Helv {} Tf {}\n",
        fmt(width - 2.0),
        fmt(height - 2.0),
        fmt(size),
        da.color.operator()
    );
    let mut y = if single {
        (height - size) / 2.0 + 0.2 * size
    } else {
        height - 2.0 - size
    };
    let mut previous = (0.0, 0.0);
    for line in lines.iter().take(200) {
        let free = (width - 4.0) - text_width(line, size);
        let shift = match quadding {
            1 => free / 2.0,
            2 => free,
            _ => 0.0,
        }
        .max(0.0);
        let x = 2.0 + shift;
        body.push_str(&format!(
            "{} {} Td {} Tj\n",
            fmt(x - previous.0),
            fmt(y - previous.1),
            hex_string(line)
        ));
        previous = (x, y);
        y -= size * 1.15;
    }
    body.push_str("ET Q EMC");
    form_xobject(width, height, helvetica_resources(), body)
}

/// How many option lines of a list box are drawn.
const MAX_LIST_LINES: usize = 500;

/// The font size of a list box line.
fn list_size(da: &DefaultAppearance) -> f64 {
    if da.size > 0.0 { da.size } else { 12.0 }
}

/// The first option shown: 0 while the first chosen one fits in the box, else the chosen
/// one itself (at the top), so a selection is always visible.
fn list_top(chosen: &[usize], height: f64, size: f64) -> usize {
    let visible = ((height - 4.0) / (size * 1.15)).floor().max(1.0) as usize;
    match chosen.first() {
        Some(first) if *first >= visible => *first,
        _ => 0,
    }
}

/// A list box: the options from `/TI` on, each on its own line (aligned by `/Q`), the chosen
/// ones on a highlight.
fn list_appearance(
    options: &[String],
    chosen: &[usize],
    width: f64,
    height: f64,
    da: &DefaultAppearance,
    quadding: i64,
) -> lopdf::Stream {
    let size = list_size(da);
    let step = size * 1.15;
    let top_index = list_top(chosen, height, size);
    let mut body = format!(
        "/Tx BMC q 1 1 {} {} re W n\n",
        fmt(width - 2.0),
        fmt(height - 2.0)
    );
    for at in chosen
        .iter()
        .filter(|at| **at >= top_index)
        .take(MAX_LIST_LINES)
    {
        let top = height - 2.0 - step * (*at - top_index) as f64;
        body.push_str(&format!(
            "0.6 0.75 0.85 rg 2 {} {} {} re f\n",
            fmt(top - step),
            fmt(width - 4.0),
            fmt(step)
        ));
    }
    body.push_str(&format!(
        "BT /Helv {} Tf {}\n",
        fmt(size),
        da.color.operator()
    ));
    let mut previous = (0.0, 0.0);
    for (at, option) in options
        .iter()
        .enumerate()
        .skip(top_index)
        .take(MAX_LIST_LINES)
    {
        let y = height - 2.0 - step * (at - top_index) as f64 - size;
        if y < -step {
            break;
        }
        let free = (width - 8.0) - text_width(option, size);
        let shift = match quadding {
            1 => free / 2.0,
            2 => free,
            _ => 0.0,
        }
        .max(0.0);
        let x = 4.0 + shift;
        body.push_str(&format!(
            "{} {} Td {} Tj\n",
            fmt(x - previous.0),
            fmt(y - previous.1),
            hex_string(option)
        ));
        previous = (x, y);
    }
    body.push_str("ET Q EMC");
    form_xobject(width, height, helvetica_resources(), body)
}

/// A check mark for a box that has no appearance of its own.
fn give_check_appearance(file: &mut lopdf::Document, widget: lopdf::ObjectId, state: &str) {
    let Some([left, bottom, right, top]) = rect_of(file, widget) else {
        return;
    };
    let (width, height) = (right - left, top - bottom);
    let margin = (width.min(height) * 0.2).max(1.0);
    let on = format!(
        "q 0 G 1.5 w {m} {m} m {w} {h} l S {m} {h} m {w} {m} l S Q",
        m = fmt(margin),
        w = fmt(width - margin),
        h = fmt(height - margin)
    );
    let on = file.add_object(lopdf::Object::Stream(form_xobject(
        width,
        height,
        lopdf::Dictionary::new(),
        on,
    )));
    let off = file.add_object(lopdf::Object::Stream(form_xobject(
        width,
        height,
        lopdf::Dictionary::new(),
        String::new(),
    )));
    if let Ok(dict) = file.get_dictionary_mut(widget) {
        let mut states = lopdf::Dictionary::new();
        states.set(state.as_bytes().to_vec(), lopdf::Object::Reference(on));
        states.set("Off", lopdf::Object::Reference(off));
        let mut ap = lopdf::Dictionary::new();
        ap.set("N", lopdf::Object::Dictionary(states));
        dict.set("AP", lopdf::Object::Dictionary(ap));
    }
}

fn form_xobject(
    width: f64,
    height: f64,
    resources: lopdf::Dictionary,
    body: String,
) -> lopdf::Stream {
    let mut dict = lopdf::Dictionary::new();
    dict.set("Type", lopdf::Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", lopdf::Object::Name(b"Form".to_vec()));
    dict.set(
        "BBox",
        lopdf::Object::Array(vec![
            number(0.0),
            number(0.0),
            number(width.max(0.0)),
            number(height.max(0.0)),
        ]),
    );
    dict.set("Resources", lopdf::Object::Dictionary(resources));
    lopdf::Stream::new(dict, body.into_bytes())
}

/// A number for a content stream: short, never in exponent form.
fn fmt(value: f64) -> String {
    if !value.is_finite() {
        return String::from("0");
    }
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Tell viewers to rebuild appearances (see [`viewer_should_redraw`]).
fn need_appearances(file: &mut lopdf::Document) {
    let Ok(lopdf::Object::Reference(root)) = file.trailer.get(b"Root").cloned() else {
        return;
    };
    let target = match file
        .get_dictionary(root)
        .ok()
        .and_then(|catalog| catalog.get(b"AcroForm").ok())
    {
        Some(lopdf::Object::Reference(id)) => Some(*id),
        _ => None,
    };
    match target {
        Some(id) => {
            if let Ok(form) = file.get_dictionary_mut(id) {
                form.set("NeedAppearances", lopdf::Object::Boolean(true));
            }
        }
        None => {
            if let Ok(catalog) = file.get_dictionary_mut(root)
                && let Ok(lopdf::Object::Dictionary(form)) = catalog.get_mut(b"AcroForm")
            {
                form.set("NeedAppearances", lopdf::Object::Boolean(true));
            }
        }
    }
}
