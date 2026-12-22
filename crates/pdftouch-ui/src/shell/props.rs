//! The property list: what the panel shows about the document, the page and the selection,
//! and what happens when a row is edited.
//!
//! The panel is a tree of groups of rows. A row is data — a label, the text shown, and, when it
//! can be changed, how (`Edit`) and which property (`Prop`) it is. The panel draws that and
//! hands the new value back to [`Shell::set_property`]; it never edits the document itself.

use pdftouch_core::editor::{PageModel, PathStyle, Rgb, TextEdit};
use pdftouch_core::interpreter::{PageObject, Paint, Resources};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::{Decomposed, Matrix};
use pdftouch_core::objinfo::{base_size, image_info};
use pdftouch_core::pagerange::InfoField;
use pdftouch_pdf::pages::PageSetup;

use super::{Outcome, Shell, said, transform_out_of_clips};
use crate::colour::parse_color;

/// Millimetres in a point.
const MM: f64 = 25.4 / 72.0;

/// The text render modes of the `Tr` operator, in order.
pub const TEXT_MODES: [&str; 8] = [
    "Fill",
    "Stroke",
    "Fill + stroke",
    "Invisible",
    "Fill + clip",
    "Stroke + clip",
    "Fill + stroke + clip",
    "Clip only",
];

/// A row that can be edited: which property of what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prop {
    /// The page's width, in millimetres.
    PageWidth,
    /// The page's height, in millimetres.
    PageHeight,
    /// The page's rotation, a multiple of 90 degrees.
    PageRotation,
    /// A field of the document information.
    Info(InfoField),
    /// Where the box around several objects starts, from the left edge.
    GroupX,
    /// Where the box around several objects starts, from the bottom edge.
    GroupY,
    /// Turn several objects together, in degrees (counterclockwise) about their centre.
    GroupRotate,
    /// The width of an image or form, in points.
    Width,
    /// The height of an image or form, in points.
    Height,
    /// Horizontal position, in points.
    X,
    /// Vertical position, in points.
    Y,
    /// Rotation, in degrees.
    Rotate,
    /// Skew, in degrees.
    Shear,
    /// Horizontal scale, in percent.
    ScaleX,
    /// Vertical scale, in percent.
    ScaleY,
    /// The text of a text object.
    Text,
    /// The font of a text object: a resource name of the page.
    Font,
    /// The font size, in points.
    FontSize,
    /// Character spacing.
    CharSpace,
    /// Word spacing.
    WordSpace,
    /// Horizontal scale of the glyphs, in percent.
    HScale,
    /// Line spacing.
    Leading,
    /// Rise of the text above the baseline.
    Rise,
    /// How the text is painted (`Tr`), 0 to 7.
    RenderMode,
    /// Opacity, in percent.
    Opacity,
    /// The fill colour; edited in the colour window.
    Fill,
    /// The stroke colour; edited in the colour window.
    Stroke,
    /// The line width of a path.
    LineWidth,
}

/// How a row is edited.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// A line of text.
    Text,
    /// A number.
    Number,
    /// One of 0, 90, 180 and 270 degrees.
    Rotation,
    /// One of the text modes.
    Mode,
    /// One of these (value, label) pairs.
    Choice(Vec<(String, String)>),
    /// A colour, picked in the colour window.
    Color,
}

/// What a row holds, and what an edit hands back.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Text: a title, the text of an object, a font's resource name.
    Text(String),
    /// A number: millimetres, points, percent, degrees, or the index of a mode.
    Number(f64),
}

/// One line of the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The property, when the row can be edited.
    pub prop: Option<Prop>,
    /// The left column.
    pub label: String,
    /// The right column.
    pub shown: String,
    /// What an editor starts from; `None` for a row that cannot be edited.
    pub value: Option<Value>,
    /// How the row is edited.
    pub edit: Option<Edit>,
    /// A colour to draw beside the text.
    pub swatch: Option<Rgb>,
    /// The hover text.
    pub tip: String,
}

impl Row {
    /// A row that only informs.
    fn info(label: &str, shown: impl Into<String>) -> Self {
        Self {
            prop: None,
            label: label.to_owned(),
            shown: shown.into(),
            value: None,
            edit: None,
            swatch: None,
            tip: String::new(),
        }
    }

    /// A row that can be edited, or, when `edit` is `None`, shows what it would hold.
    fn editable(prop: Prop, label: &str, value: Value, shown: String, edit: Option<Edit>) -> Self {
        Self {
            prop: Some(prop),
            label: label.to_owned(),
            shown,
            value: edit.is_some().then_some(value),
            edit,
            swatch: None,
            tip: String::new(),
        }
    }

    /// A number row, edited as a number unless `editable` is false.
    fn number(prop: Prop, label: &str, value: f64, editable: bool) -> Self {
        let edit = editable.then_some(Edit::Number);
        Self::editable(
            prop,
            label,
            Value::Number(value),
            format_number(value),
            edit,
        )
    }

    /// The same row with a hover text.
    fn tip(mut self, text: impl Into<String>) -> Self {
        self.tip = text.into();
        self
    }

    /// Whether the row can be edited.
    pub fn editable_row(&self) -> bool {
        self.edit.is_some()
    }
}

/// The groups of the property list, so that one can be folded and stay folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupId {
    /// "Image file".
    ImageFile,
    /// "Document".
    Document,
    /// "Page".
    Page,
    /// "Selection".
    Selection,
    /// "Object".
    Object,
    /// "Position and transform".
    Transform,
    /// "Image".
    Image,
    /// "Text".
    Text,
    /// "Appearance".
    Appearance,
}

/// A titled run of rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// Which group it is.
    pub id: GroupId,
    /// The heading.
    pub title: &'static str,
    /// The rows under it.
    pub rows: Vec<Row>,
}

/// A number the way the panel shows it: three decimals at most, none that are zero.
pub fn format_number(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A colour as the panel words it.
pub fn color_text(color: Rgb) -> String {
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "R:{}  G:{}  B:{}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    )
}

/// How a path is painted, in words.
pub fn paint_name(paint: Paint) -> &'static str {
    match paint {
        Paint::Stroke => "Stroke",
        Paint::CloseStroke => "Close + stroke",
        Paint::Fill | Paint::FillCompat => "Fill",
        Paint::FillEvenOdd => "Fill (even-odd)",
        Paint::FillStroke => "Fill + stroke",
        Paint::FillStrokeEvenOdd => "Fill + stroke (even-odd)",
        Paint::CloseFillStroke => "Close, fill + stroke",
        Paint::CloseFillStrokeEvenOdd => "Close, fill + stroke (even-odd)",
        Paint::NoOp => "None",
    }
}

/// The lower left corner of the box around several objects, in page points.
pub fn group_origin(bounds: &[[f64; 4]], indices: &[usize]) -> Option<(f64, f64)> {
    let boxes: Vec<&[f64; 4]> = indices.iter().filter_map(|&i| bounds.get(i)).collect();
    if boxes.is_empty() {
        return None;
    }
    let left = boxes.iter().map(|b| b[0]).fold(f64::INFINITY, f64::min);
    let bottom = boxes.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    Some((left, bottom))
}

/// What a geometry row shows of a matrix.
fn geometry_value(parts: &Decomposed, prop: Prop) -> f64 {
    match prop {
        Prop::X => parts.x,
        Prop::Y => parts.y,
        Prop::Rotate => parts.rotate,
        Prop::Shear => parts.shear,
        Prop::ScaleX => parts.scale_x,
        _ => parts.scale_y,
    }
}

/// The matrix with one part replaced.
fn with_geometry(mut parts: Decomposed, prop: Prop, value: f64) -> Decomposed {
    match prop {
        Prop::X => parts.x = value,
        Prop::Y => parts.y = value,
        Prop::Rotate => parts.rotate = value,
        Prop::Shear => parts.shear = value,
        Prop::ScaleX => parts.scale_x = value,
        _ => parts.scale_y = value,
    }
    parts
}

/// The matrix that carries an object's placement `from` to the one with one part changed.
///
/// `Err` says why it cannot be done: a scale of zero or a skew of 90 degrees has no matrix.
pub fn geometry_change(from: Matrix, prop: Prop, value: f64) -> Result<Option<Matrix>, String> {
    let parts = from.decompose();
    if !value.is_finite() {
        return Err("The value must be a number.".to_owned());
    }
    if (geometry_value(&parts, prop) - value).abs() < 1e-9 {
        return Ok(None);
    }
    if matches!(prop, Prop::X | Prop::Y) {
        let (dx, dy) = match prop {
            Prop::X => (value - parts.x, 0.0),
            _ => (0.0, value - parts.y),
        };
        return Ok(Some(Matrix::translate(dx, dy)));
    }
    if matches!(prop, Prop::ScaleX | Prop::ScaleY) && value.abs() < 1e-6 {
        return Err("The scale cannot be zero.".to_owned());
    }
    if prop == Prop::Shear && ((value.abs() % 180.0) - 90.0).abs() < 1e-3 {
        return Err("The skew angle cannot be 90°.".to_owned());
    }
    let inverse = from
        .inverse()
        .ok_or("The object matrix is singular (its scale is zero).")?;
    Ok(Some(
        inverse.then(Matrix::compose(with_geometry(parts, prop, value))),
    ))
}

impl Shell {
    // ------------------------------------------------------------------ what the panel shows

    /// The groups of rows for the current document, page and selection.
    ///
    /// Nothing selected: the document and the page. One object: its type, position, text,
    /// image data and look. Several: what they have in common.
    pub fn properties(&mut self) -> Vec<Group> {
        let Some(page) = self.current().map(|open| open.page) else {
            return Vec::new();
        };
        let selection = self.selection().to_vec();
        match selection[..] {
            [] => {
                let mut groups = if self.current().is_some_and(|open| open.image.is_some()) {
                    Vec::new()
                } else {
                    self.document_group()
                };
                groups.push(self.page_group(page));
                groups.extend(self.image_file_group());
                groups
            }
            [index] => self.object_groups(page, index),
            _ => self.selection_groups(&selection),
        }
    }

    /// What the picture file a document was made from says; `None` for a PDF.
    fn image_file_group(&self) -> Option<Group> {
        let image = self.current()?.image.as_ref()?;
        let rows = vec![
            Row::info("Format", image.format.label()),
            Row::info("Pixel size", format!("{} × {}", image.width, image.height)),
            Row::info(
                "Resolution (dpi)",
                format_number((image.dpi.0 * 10.0).round() / 10.0),
            )
            .tip("As stored in the file"),
            Row::info("File", image.name()).tip(image.path.display().to_string()),
        ];
        Some(Group {
            id: GroupId::ImageFile,
            title: "Image file",
            rows,
        })
    }

    /// The document's name, place and information fields.
    fn document_group(&mut self) -> Vec<Group> {
        let Some(open) = self.current() else {
            return Vec::new();
        };
        let document = &open.document;
        let info = document.info();
        let field = |field: InfoField| info.get(&field).cloned().unwrap_or_default();
        let mut rows = vec![
            Row::info("File", document.name()),
            Row::info(
                "Location",
                document
                    .path()
                    .map_or_else(|| "(not saved)".to_owned(), |p| p.display().to_string()),
            ),
            Row::info("Pages", document.page_count().to_string()),
            Row::info("PDF version", document.file().version()),
            Row::info(
                "Encrypted",
                if document.file().was_encrypted() {
                    "Yes"
                } else {
                    "No"
                },
            ),
        ];
        for (info_field, label) in [
            (InfoField::Producer, "Producer"),
            (InfoField::Creator, "Creator"),
        ] {
            let value = field(info_field);
            if !value.is_empty() {
                rows.push(Row::info(label, value));
            }
        }
        for (info_field, label) in [
            (InfoField::Title, "Title"),
            (InfoField::Author, "Author"),
            (InfoField::Subject, "Subject"),
            (InfoField::Keywords, "Keywords"),
        ] {
            let value = field(info_field);
            rows.push(Row::editable(
                Prop::Info(info_field),
                label,
                Value::Text(value.clone()),
                value,
                Some(Edit::Text),
            ));
        }
        vec![Group {
            id: GroupId::Document,
            title: "Document",
            rows,
        }]
    }

    /// The current page's size, boxes and rotation.
    fn page_group(&mut self, page: usize) -> Group {
        let facts = self.facts();
        let picture = self.current().is_some_and(|open| open.image.is_some());
        let mut rows = vec![Row::info(
            "Page",
            format!("{} / {}", page + 1, self.page_count()),
        )];
        if let Some(facts) = &facts {
            let (width, height) = facts.size;
            let size = |prop, label: &str, points: f64| {
                let mm = (points * MM * 10.0).round() / 10.0;
                Row::editable(
                    prop,
                    label,
                    Value::Number(mm),
                    format_number(mm),
                    Some(Edit::Number),
                )
                .tip(format!("{points:.2} pt"))
            };
            if picture {
                // a picture keeps its size
                for (label, points) in [("Width (mm)", width), ("Height (mm)", height)] {
                    let mm = (points * MM * 10.0).round() / 10.0;
                    rows.push(Row::info(label, format_number(mm)).tip(format!("{points:.2} pt")));
                }
            } else {
                rows.push(size(Prop::PageWidth, "Width (mm)", width));
                rows.push(size(Prop::PageHeight, "Height (mm)", height));
            }
        }
        if let Some(open) = self.current()
            && let Ok(boxes) = open.document.file().page_boxes_effective(page)
        {
            let words = |b: [f64; 4]| b.map(format_number).join(" ");
            if let Some(media) = boxes.media {
                rows.push(Row::info("MediaBox", words(media)));
            }
            if let Some(crop) = boxes.crop {
                rows.push(Row::info("CropBox", words(crop)));
            }
        }
        if let Some(facts) = &facts {
            let rotation = facts.rotation.rem_euclid(360);
            rows.push(Row::editable(
                Prop::PageRotation,
                "Rotation",
                Value::Number(rotation as f64),
                format!("{rotation}°"),
                Some(Edit::Rotation),
            ));
            rows.push(Row::info("Objects", facts.objects.to_string()));
            if !facts.editable {
                rows.push(
                    Row::info("Editing", "Off").tip(
                        "The object list does not match PDFium; this page can only be viewed.",
                    ),
                );
            }
        }
        Group {
            id: GroupId::Page,
            title: "Page",
            rows,
        }
    }

    /// Several objects selected: how many, of what kind, and where.
    fn selection_groups(&mut self, selection: &[usize]) -> Vec<Group> {
        // read first: the objects below are borrowed from the editor, not copied
        let origin = self
            .with_layout(|layout| group_origin(&layout.bounds, selection))
            .flatten();
        let Some(open) = self.current_mut() else {
            return Vec::new();
        };
        let page = open.page;
        let Ok(editor) = open.document.editor(page) else {
            return Vec::new();
        };
        let objects: Vec<&PageObject> = selection
            .iter()
            .filter_map(|&index| editor.object(index).ok())
            .collect();
        let mut kinds: Vec<Kind> = objects.iter().map(|o| o.kind()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let kind_text = match kinds[..] {
            [one] => one.label().to_owned(),
            _ => "Mixed".to_owned(),
        };
        let counts = kinds
            .iter()
            .map(|&kind| {
                let n = objects.iter().filter(|o| o.kind() == kind).count();
                format!("{}: {n}", kind.label())
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut rows = vec![
            Row::info("Objects selected", objects.len().to_string()),
            Row::info("Objects type", kind_text).tip(counts),
        ];
        if let Some((x, y)) = origin {
            let tip = "Lower left corner of the box around the objects";
            rows.push(Row::number(Prop::GroupX, "X (pt)", round3(x), true).tip(tip));
            rows.push(Row::number(Prop::GroupY, "Y (pt)", round3(y), true).tip(tip));
            rows.push(
                Row::number(Prop::GroupRotate, "Rotate by (°)", 0.0, true)
                    .tip("Turns the objects together about their centre; 90 turns them a quarter counterclockwise"),
            );
        }
        for (label, fill) in [("Fill color", true), ("Stroke color", false)] {
            let colours: Vec<Option<Rgb>> = objects.iter().map(|o| colour_of(o, fill)).collect();
            let same = colours.windows(2).all(|pair| pair.first() == pair.get(1));
            let mut row = match colours.first() {
                Some(Some(colour)) if same => Row::info(label, color_text(*colour)),
                _ => Row::info(label, "Mixed"),
            };
            if let (true, Some(Some(colour))) = (same, colours.first()) {
                row.swatch = Some(*colour);
            }
            rows.push(row);
        }
        let clipped: Vec<bool> = objects.iter().map(|o| !o.state.clips.is_empty()).collect();
        let clipping = if clipped.windows(2).any(|pair| pair.first() != pair.get(1)) {
            "Mixed"
        } else if clipped.first() == Some(&true) {
            "Yes"
        } else {
            "None"
        };
        rows.push(Row::info("Clipping", clipping));
        vec![Group {
            id: GroupId::Selection,
            title: "Selection",
            rows,
        }]
    }

    /// One object selected: type, position, text, image and look.
    fn object_groups(&mut self, page: usize, index: usize) -> Vec<Group> {
        let Some(open) = self.current_mut() else {
            return Vec::new();
        };
        let Ok(editor) = open.document.editor(page) else {
            return Vec::new();
        };
        let Ok(object) = editor.object(index).cloned() else {
            return Vec::new();
        };
        let model = editor.model();
        let parts = object.page_matrix().decompose();
        let state = &object.state;
        let kind = object.kind();
        let clip_locked = kind == Kind::Path && object.has_clip();
        let base = base_size(model, &object);
        let image = image_info(model, &object);

        let mut groups = vec![Group {
            id: GroupId::Object,
            title: "Object",
            rows: vec![
                Row::info("Type", kind.label()),
                Row::info("Index", object.index.to_string()),
            ],
        }];

        // position and transform
        let geometry = !clip_locked;
        let tip = if clip_locked {
            "Cannot be moved: it is a clipping path"
        } else {
            ""
        };
        let (sx, sy) = (round3(parts.scale_x), round3(parts.scale_y));
        let mut rows = Vec::new();
        if let Some((bw, bh)) = base {
            for (prop, label, extent) in [
                (Prop::Width, "Width (pt)", sx.abs() * bw),
                (Prop::Height, "Height (pt)", sy.abs() * bh),
            ] {
                rows.push(
                    Row::number(prop, label, extent, true).tip(format!("{:.1} mm", extent * MM)),
                );
            }
        }
        for (prop, label, value) in [
            (Prop::X, "X (pt)", parts.x),
            (Prop::Y, "Y (pt)", parts.y),
            (Prop::Rotate, "Rotation (°)", parts.rotate),
            (Prop::Shear, "Skew (°)", parts.shear),
        ] {
            rows.push(Row::number(prop, label, round3(value), geometry).tip(tip));
        }
        for (prop, label, value) in [
            (Prop::ScaleX, "Scale X (%)", sx * 100.0),
            (Prop::ScaleY, "Scale Y (%)", sy * 100.0),
        ] {
            if base.is_some() {
                // as Foxit shows it: relative to the current size, so always 100
                rows.push(
                    Row::number(prop, label, 100.0, true).tip("E.g. 50 makes it half as big"),
                );
            } else {
                rows.push(Row::number(prop, label, round3(value), geometry).tip(tip));
            }
        }
        groups.push(Group {
            id: GroupId::Transform,
            title: "Position and transform",
            rows,
        });

        if let Some(image) = &image {
            let width = sx.abs().max(f64::MIN_POSITIVE);
            let height = sy.abs().max(f64::MIN_POSITIVE);
            let dpi = [
                image.width as f64 / width * 72.0,
                image.height as f64 / height * 72.0,
            ]
            .map(|v| {
                if v >= 10.0 {
                    format!("{v:.0}")
                } else {
                    format!("{v:.2}")
                }
            })
            .join(" × ");
            groups.push(Group {
                id: GroupId::Image,
                title: "Image",
                rows: vec![
                    Row::info("Pixel size", format!("{} × {}", image.width, image.height)),
                    Row::info("Resolution (dpi)", dpi)
                        .tip("Pixels per inch at its size on the page"),
                    Row::info("Color space", image.colorspace.clone()),
                    Row::info("Bits / component", image.bpc.to_string()),
                    Row::info("Compression", image.filter.clone()),
                ],
            });
        }

        if let Some(text) = object.text() {
            let font = state.font.as_deref().and_then(|name| model.font(name));
            let chars = font.map(|f| f.available_chars()).unwrap_or_default();
            let can_write = font.is_some();
            let mut rows = Vec::new();
            let mut text_row = Row::editable(
                Prop::Text,
                "Text",
                Value::Text(text.text.clone()),
                text.text.clone(),
                can_write.then_some(Edit::Text),
            );
            if !chars.is_empty() {
                text_row = text_row.tip(format!("Characters in the font:\n{chars}"));
            }
            rows.push(text_row);

            let choices: Vec<(String, String)> = model
                .fonts()
                .loaded()
                .filter(|(_, f)| !f.vertical)
                .map(|(name, f)| (name.to_owned(), format!("{}  ({name})", f.base_font)))
                .collect();
            let name = state.font.clone().unwrap_or_default();
            let label = font.map_or_else(|| name.clone(), |f| f.label());
            let edit = (can_write && choices.len() > 1).then_some(Edit::Choice(choices));
            rows.push(
                Row::editable(Prop::Font, "Font", Value::Text(name), label, edit).tip(format!(
                    "You can pick another font of this page. Available characters ({}):\n{chars}",
                    chars.chars().count()
                )),
            );
            rows.push(Row::number(
                Prop::FontSize,
                "Font size",
                state.font_size,
                true,
            ));
            rows.push(Row::number(
                Prop::CharSpace,
                "Character spacing",
                state.char_space,
                true,
            ));
            rows.push(Row::number(
                Prop::WordSpace,
                "Word spacing",
                state.word_space,
                true,
            ));
            rows.push(Row::number(
                Prop::HScale,
                "Horizontal scale (%)",
                state.hscale,
                true,
            ));
            rows.push(
                Row::number(Prop::Leading, "Line spacing", state.leading, can_write)
                    .tip("Only moves text that starts a new line with ' or \""),
            );
            rows.push(
                Row::number(Prop::Rise, "Rise", state.rise, can_write)
                    .tip("Moves the text up (+) / down (−) from the baseline"),
            );
            let mode = state.render_mode;
            let words = usize::try_from(mode)
                .ok()
                .and_then(|at| TEXT_MODES.get(at))
                .copied()
                .unwrap_or("?");
            rows.push(Row::editable(
                Prop::RenderMode,
                "Text mode",
                Value::Number(mode as f64),
                format!("{mode} - {words}"),
                Some(Edit::Mode),
            ));
            groups.push(Group {
                id: GroupId::Text,
                title: "Text",
                rows,
            });
        }

        // appearance
        let (alpha, _) = model.opacity(&object);
        let mut rows = vec![
            Row::number(
                Prop::Opacity,
                "Opacity (%)",
                round3(alpha * 100.0),
                !clip_locked,
            )
            .tip(if clip_locked {
                "Cannot be changed: it is a clipping path"
            } else {
                "100 = fully visible, 0 = invisible"
            }),
        ];
        let colored = kind == Kind::Text || (kind == Kind::Path && !clip_locked);
        let stencil = image.as_ref().is_some_and(|i| i.mask);
        let colours: &[(Prop, &str, bool)] = match kind {
            Kind::Image | Kind::Form | Kind::Shading if stencil => {
                &[(Prop::Fill, "Fill color", true)]
            }
            Kind::Image | Kind::Form | Kind::Shading => &[],
            _ => &[
                (Prop::Fill, "Fill color", true),
                (Prop::Stroke, "Stroke color", false),
            ],
        };
        for &(prop, label, fill) in colours {
            let colour = colour_of(&object, fill);
            let shown = colour.map_or_else(
                || String::from_utf8_lossy(&object_colour(&object, fill)).into_owned(),
                color_text,
            );
            let mut row = Row::editable(
                prop,
                label,
                Value::Text(String::new()),
                shown,
                colored.then_some(Edit::Color),
            );
            row.swatch = colour;
            rows.push(row);
        }
        let clips = state.clips.len();
        rows.push(
            Row::info(
                "Clipping",
                if clips > 0 {
                    format!("Yes ({clips} paths)")
                } else {
                    "None".to_owned()
                },
            )
            .tip("Paths that clip the object (show only part of it); kept when copying"),
        );
        if let Some(path) = object.path() {
            rows.push(Row::number(
                Prop::LineWidth,
                "Line width",
                state.line_width,
                !clip_locked,
            ));
            rows.push(Row::info("Painting", paint_name(path.paint)));
            rows.push(Row::info("Clipping path", yes_no(path.has_clip)));
        }
        groups.push(Group {
            id: GroupId::Appearance,
            title: "Appearance",
            rows,
        });
        groups
    }

    // ------------------------------------------------------------------ editing a row

    /// Carry out an edit of a row. A value that changes nothing changes nothing, and is not
    /// an undo step.
    pub fn set_property(&mut self, prop: Prop, value: Value) -> Outcome {
        let page = self.require()?;
        match prop {
            Prop::PageWidth | Prop::PageHeight => self.set_page_size(prop, &value),
            Prop::PageRotation => {
                let turn = number(&value)? as i64;
                let current = self
                    .current()
                    .and_then(|open| open.document.file().page_rotation(page).ok())
                    .unwrap_or(0)
                    .rem_euclid(360);
                if turn.rem_euclid(360) == current {
                    return Ok("Nothing changed.".to_owned());
                }
                self.page_setup(
                    page,
                    PageSetup {
                        rotation: Some(turn.rem_euclid(360)),
                        ..PageSetup::default()
                    },
                    "Page rotated",
                )
            }
            Prop::Info(field) => {
                let text = text(&value)?;
                let open = self.current_mut().ok_or("No document is open.")?;
                let changed = open.document.set_info(&[(field, text)]).map_err(said)?;
                Ok(if changed {
                    "Document properties updated (Ctrl+Z undoes it).".to_owned()
                } else {
                    "Nothing changed.".to_owned()
                })
            }
            Prop::GroupX | Prop::GroupY => self.move_group_to(prop, number(&value)?),
            Prop::GroupRotate => {
                let degrees = number(&value)?;
                if degrees.rem_euclid(360.0).abs() < 1e-9 {
                    return Ok("Nothing changed.".to_owned());
                }
                self.rotate_selection(degrees)
            }
            _ => self.set_object_property(page, prop, &value),
        }
    }

    /// Change the page's width or height, in millimetres.
    fn set_page_size(&mut self, prop: Prop, value: &Value) -> Outcome {
        let mm = number(value)?;
        if mm < 1.0 {
            return Err("The page must be at least 1 mm.".to_owned());
        }
        let page = self.require()?;
        let (width, height) = self
            .facts()
            .map(|facts| facts.size)
            .ok_or("No document is open.")?;
        let size = if prop == Prop::PageWidth {
            (mm / MM, height)
        } else {
            (width, mm / MM)
        };
        if (size.0 - width).abs() < 0.01 && (size.1 - height).abs() < 0.01 {
            return Ok("Nothing changed.".to_owned());
        }
        self.page_setup(
            page,
            PageSetup {
                size: Some(size),
                ..PageSetup::default()
            },
            "Page size changed",
        )
    }

    /// Run a page setup on one page; nothing stays selected.
    fn page_setup(&mut self, page: usize, setup: PageSetup, said_what: &str) -> Outcome {
        let open = self.current_mut().ok_or("No document is open.")?;
        let focus = open.document.set_page_setup(&[page], setup).map_err(said)?;
        self.land_on(focus);
        Ok(format!("{said_what} (Ctrl+Z undoes it)."))
    }

    /// Move the box around the selected objects so its lower left corner is at the value.
    fn move_group_to(&mut self, prop: Prop, value: f64) -> Outcome {
        if !value.is_finite() {
            return Err("The value must be a number.".to_owned());
        }
        let selection = self.selection().to_vec();
        let (x, y) = self
            .layout()
            .and_then(|layout| group_origin(&layout.bounds, &selection))
            .ok_or("Nothing is selected.")?;
        let (dx, dy) = if prop == Prop::GroupX {
            (value - x, 0.0)
        } else {
            (0.0, value - y)
        };
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            return Ok("Nothing changed.".to_owned());
        }
        self.move_selection(dx, dy)
    }

    /// Edit a property of the one selected object.
    fn set_object_property(&mut self, page: usize, prop: Prop, value: &Value) -> Outcome {
        let bounds = self
            .layout()
            .map(|layout| layout.bounds)
            .unwrap_or_default();
        let open = self.current_mut().ok_or("No document is open.")?;
        let [index] = open.selection[..] else {
            return Err("Select one object first.".to_owned());
        };
        let editor = open.document.editor(page).map_err(said)?;
        let object = editor.object(index).map_err(|e| e.to_string())?.clone();
        let state = object.state.clone();
        let model = editor.model();
        let alpha = model.opacity(&object).0 * 100.0;
        let base = base_size(model, &object);

        let mut text_edit = TextEdit::new();
        let mut path_style = PathStyle::default();
        let mut move_by: Option<Matrix> = None;
        let mut opacity: Option<f64> = None;
        let differs = |new: f64, old: f64| (new - old).abs() > 1e-9;
        match prop {
            Prop::Text => {
                let new = text(value)?;
                if object.text().is_none_or(|t| t.text == new) {
                    return Ok("Nothing changed.".to_owned());
                }
                text_edit.text = Some(new);
            }
            Prop::Font => {
                let new = text(value)?;
                if new.is_empty() || state.font.as_deref() == Some(new.as_str()) {
                    return Ok("Nothing changed.".to_owned());
                }
                text_edit.font = Some(new);
            }
            Prop::FontSize | Prop::HScale => {
                let new = number(value)?;
                let old = if prop == Prop::FontSize {
                    state.font_size
                } else {
                    state.hscale
                };
                if new <= 0.0 {
                    return Err("The value must be greater than zero.".to_owned());
                }
                if !differs(new, old) {
                    return Ok("Nothing changed.".to_owned());
                }
                if prop == Prop::FontSize {
                    text_edit.font_size = Some(new);
                } else {
                    text_edit.hscale = Some(new);
                }
            }
            Prop::CharSpace | Prop::WordSpace | Prop::Leading | Prop::Rise => {
                let new = number(value)?;
                let old = match prop {
                    Prop::CharSpace => state.char_space,
                    Prop::WordSpace => state.word_space,
                    Prop::Leading => state.leading,
                    _ => state.rise,
                };
                if !differs(new, old) {
                    return Ok("Nothing changed.".to_owned());
                }
                match prop {
                    Prop::CharSpace => text_edit.char_space = Some(new),
                    Prop::WordSpace => text_edit.word_space = Some(new),
                    Prop::Leading => text_edit.leading = Some(new),
                    _ => text_edit.rise = Some(new),
                }
            }
            Prop::RenderMode => {
                let new = number(value)? as i64;
                if new == state.render_mode || !(0..8).contains(&new) {
                    return Ok("Nothing changed.".to_owned());
                }
                text_edit.render_mode = Some(new);
            }
            Prop::LineWidth => {
                let new = number(value)?.max(0.0);
                if !differs(new, state.line_width) {
                    return Ok("Nothing changed.".to_owned());
                }
                path_style.line_width = Some(new);
            }
            Prop::Opacity => {
                let new = number(value)?;
                if (new - alpha).abs() < 1e-6 {
                    return Ok("Nothing changed.".to_owned());
                }
                opacity = Some((new / 100.0).clamp(0.0, 1.0));
            }
            Prop::Width | Prop::Height | Prop::ScaleX | Prop::ScaleY => {
                let new = number(value)?;
                if new <= 0.0 {
                    return Err("The value must be greater than zero.".to_owned());
                }
                let across = matches!(prop, Prop::Width | Prop::ScaleX);
                let axis = if across { Prop::ScaleX } else { Prop::ScaleY };
                let matrix = object.page_matrix();
                let parts = matrix.decompose();
                let current = geometry_value(&parts, axis);
                let target = match (prop, base) {
                    (Prop::Width | Prop::Height, Some((bw, bh))) => {
                        let unit = if across { bw } else { bh };
                        // a mirrored image stays mirrored
                        (new / unit).copysign(if current == 0.0 { 1.0 } else { current })
                    }
                    (_, Some(_)) => {
                        if (new - 100.0).abs() < 1e-9 {
                            return Ok("Nothing changed.".to_owned());
                        }
                        current * new / 100.0
                    }
                    _ => (new / 100.0).copysign(if current == 0.0 { 1.0 } else { current }),
                };
                move_by = geometry_change(matrix, axis, target)?;
                if move_by.is_none() {
                    return Ok("Nothing changed.".to_owned());
                }
            }
            Prop::X | Prop::Y | Prop::Rotate | Prop::Shear => {
                move_by = geometry_change(object.page_matrix(), prop, number(value)?)?;
                if move_by.is_none() {
                    return Ok("Nothing changed.".to_owned());
                }
            }
            Prop::Fill | Prop::Stroke => {
                return Err("Colours are chosen in the colour window.".to_owned());
            }
            Prop::PageWidth
            | Prop::PageHeight
            | Prop::PageRotation
            | Prop::Info(_)
            | Prop::GroupX
            | Prop::GroupY
            | Prop::GroupRotate => return Err("That row is not about an object.".to_owned()),
        }

        let (selection, changed) = open
            .document
            .edit(page, |editor| {
                if text_edit != TextEdit::new() {
                    editor.edit_text(index, &text_edit)?;
                }
                if path_style != PathStyle::default() {
                    editor.set_path_style(index, &path_style)?;
                }
                if let Some(alpha) = opacity {
                    editor.set_opacity(index, alpha)?;
                }
                match move_by {
                    Some(matrix) => transform_out_of_clips(editor, &[index], &bounds, matrix),
                    None => Ok(vec![index]),
                }
            })
            .map_err(said)?;
        open.selection = selection;
        Ok(if changed {
            "Object changed (Ctrl+Z undoes it).".to_owned()
        } else {
            "Nothing changed.".to_owned()
        })
    }
}

/// A value that has to be text.
fn text(value: &Value) -> Result<String, String> {
    match value {
        Value::Text(text) => Ok(text.clone()),
        Value::Number(_) => Err("The value must be text.".to_owned()),
    }
}

/// A value that has to be a finite number.
fn number(value: &Value) -> Result<f64, String> {
    match value {
        Value::Number(number) if number.is_finite() => Ok(*number),
        _ => Err("The value must be a number.".to_owned()),
    }
}

/// A value rounded to the three decimals the panel shows.
fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// "Yes" or "No".
fn yes_no(on: bool) -> &'static str {
    if on { "Yes" } else { "No" }
}

/// The raw colour instruction of an object, for a colour that is not plain RGB, grey or CMYK.
fn object_colour(object: &PageObject, fill: bool) -> Vec<u8> {
    if fill {
        object.state.fill_restore()
    } else {
        object.state.stroke_restore()
    }
}

/// The fill or stroke colour in effect for an object, when it is a plain device colour.
fn colour_of(object: &PageObject, fill: bool) -> Option<Rgb> {
    parse_color(&object_colour(object, fill))
}
