//! The two side panels, drawn: the page thumbnails and the property list.
//!
//! What they show is decided without a window — [`crate::thumbs`] for the thumbnails'
//! arithmetic, [`crate::shell`] for the rows of the property list and for what an edit does.
//! This module only draws it and passes what the person did back.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, pos2, vec2,
};
use pdftouch_core::editor::Rgb as DocColor;
use pdftouch_doc::PageVersion;

use crate::shell::{Edit, Group, Prop, Row, Shell, TEXT_MODES, Value};
use crate::theme::{self, Palette};
use crate::thumbs;

/// How many thumbnails are drawn in one frame, so scrolling a long document stays smooth.
const PER_FRAME: usize = 3;

/// The thumbnail of a page, and what it was drawn for.
struct Thumb {
    key: (pdftouch_core::clipboard::DocumentId, PageVersion),
    texture: TextureHandle,
    /// The size it was drawn at, in pixels.
    size: (usize, usize),
}

/// The page thumbnails.
#[derive(Default)]
pub struct Thumbnails {
    drawn: HashMap<usize, Thumb>,
    /// The document the thumbnails belong to.
    document: Option<usize>,
    /// The page last scrolled to.
    shown: Option<usize>,
    /// Where to scroll next frame.
    scroll_to: Option<f32>,
}

impl Thumbnails {
    /// An empty strip.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw the strip; a click on a page goes there.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell, colors: &Palette) {
        let count = shell.page_count();
        let Some(current) = shell.current().map(|open| open.page) else {
            return;
        };
        if self.document != shell.current_index() {
            self.document = shell.current_index();
            self.drawn.clear();
            self.shown = None;
        }
        self.drawn.retain(|&page, _| page < count);
        let row = thumbs::row_height();
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(offset) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(offset);
        }
        let mut budget = PER_FRAME;
        let mut clicked = None;
        let output = area.show_rows(ui, row, count, |ui, rows| {
            for page in rows {
                let width = ui.available_width();
                let (rect, response) = ui.allocate_exact_size(vec2(width, row), Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                self.refresh(ui.ctx(), shell, page, &mut budget);
                self.paint(ui, rect, &response, page, page == current, colors);
                if response.clicked() {
                    clicked = Some(page);
                }
            }
        });
        if let Some(page) = clicked {
            shell.go_page(page);
        }
        if budget == 0 {
            ui.ctx().request_repaint();
        }
        if self.shown != Some(current) {
            self.shown = Some(current);
            let offset = output.state.offset.y;
            let height = output.inner_rect.height();
            self.scroll_to = thumbs::offset_to_show(current, row, offset, height);
            if self.scroll_to.is_some() {
                ui.ctx().request_repaint();
            }
        }
    }

    /// Draw the page again if what it was drawn for is gone.
    fn refresh(&mut self, ctx: &egui::Context, shell: &mut Shell, page: usize, budget: &mut usize) {
        let Some(key) = shell.thumbnail_key(page) else {
            return;
        };
        if self.drawn.get(&page).is_some_and(|thumb| thumb.key == key) || *budget == 0 {
            return;
        }
        let Some(bitmap) = shell.thumbnail(page) else {
            return;
        };
        *budget -= 1;
        let mut rgb = Vec::with_capacity(bitmap.width * bitmap.height * 3);
        for line in 0..bitmap.height {
            let start = line * bitmap.stride;
            if let Some(pixels) = bitmap.data.get(start..start + bitmap.width * 3) {
                rgb.extend_from_slice(pixels);
            }
        }
        if rgb.len() != bitmap.width * bitmap.height * 3 {
            return;
        }
        let image = ColorImage::from_rgb([bitmap.width, bitmap.height], &rgb);
        let texture = ctx.load_texture("thumb", image, TextureOptions::LINEAR);
        self.drawn.insert(
            page,
            Thumb {
                key,
                texture,
                size: (bitmap.width, bitmap.height),
            },
        );
    }

    /// One cell: the page, its frame and its number.
    fn paint(
        &self,
        ui: &egui::Ui,
        rect: egui::Rect,
        response: &egui::Response,
        page: usize,
        current: bool,
        colors: &Palette,
    ) {
        let painter = ui.painter_at(rect);
        let corner = CornerRadius::same(2);
        if current {
            painter.rect_filled(rect.shrink(2.0), corner, theme::paint(colors.selected));
        } else if response.hovered() {
            painter.rect_filled(rect.shrink(2.0), corner, theme::paint(colors.hover));
        }
        let side = thumbs::SIZE as f32;
        let area = egui::Rect::from_min_size(
            pos2(
                rect.center().x - side / 2.0,
                rect.top() + thumbs::CELL_PAD / 2.0,
            ),
            vec2(side, side),
        );
        // a page not drawn yet is a blank sheet of the usual proportion
        let (width, height) = self.drawn.get(&page).map_or((68, 96), |thumb| thumb.size);
        let page_rect =
            egui::Rect::from_center_size(area.center(), vec2(width as f32, height as f32));
        painter.rect_filled(
            page_rect.translate(vec2(1.0, 1.0)),
            0.0,
            Color32::from_black_alpha(60),
        );
        match self.drawn.get(&page) {
            Some(thumb) => painter.image(
                thumb.texture.id(),
                page_rect,
                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            ),
            None => painter.rect_filled(page_rect, 0.0, Color32::WHITE),
        };
        painter.rect_stroke(
            page_rect,
            0.0,
            Stroke::new(1.0_f32, Color32::from_gray(150)),
            StrokeKind::Inside,
        );
        painter.text(
            pos2(rect.center().x, area.bottom() + 2.0),
            Align2::CENTER_TOP,
            (page + 1).to_string(),
            FontId::proportional(12.0),
            theme::paint(colors.text),
        );
    }
}

/// What a row is being edited with.
struct Editing {
    prop: Prop,
    text: String,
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

/// The property list.
#[derive(Default)]
pub struct Properties {
    editing: Option<Editing>,
    context: Option<Context>,
}

impl Properties {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw the list. A colour row asks for the colour window: which colour is returned.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell, colors: &Palette) -> Option<Prop> {
        let context = Context {
            document: shell.current_index(),
            page: shell.current().map_or(0, |open| open.page),
            selection: shell.selection().to_vec(),
        };
        if self.context.as_ref() != Some(&context) {
            self.editing = None;
            self.context = Some(context);
        }
        let groups = shell.properties();
        let mut colour_asked = None;
        let mut applied: Vec<(Prop, Value)> = Vec::new();
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in &groups {
                    self.group(ui, group, colors, &mut colour_asked, &mut applied);
                }
            });
        for (prop, value) in applied {
            let outcome = shell.set_property(prop, value);
            shell.report(outcome);
        }
        colour_asked
    }

    /// One titled group of rows.
    fn group(
        &mut self,
        ui: &mut egui::Ui,
        group: &Group,
        colors: &Palette,
        colour_asked: &mut Option<Prop>,
        applied: &mut Vec<(Prop, Value)>,
    ) {
        egui::CollapsingHeader::new(RichText::new(group.title).strong())
            .id_salt(group.title)
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new(("properties", group.title))
                    .num_columns(2)
                    .striped(true)
                    .spacing([8.0, 3.0])
                    .show(ui, |ui| {
                        for row in &group.rows {
                            let label = ui.label(&row.label);
                            if !row.tip.is_empty() {
                                label.on_hover_text(&row.tip);
                            }
                            self.value_cell(ui, row, colors, colour_asked, applied);
                            ui.end_row();
                        }
                    });
            });
    }

    /// The right column of a row: the value, or the editor while it is being edited.
    fn value_cell(
        &mut self,
        ui: &mut egui::Ui,
        row: &Row,
        colors: &Palette,
        colour_asked: &mut Option<Prop>,
        applied: &mut Vec<(Prop, Value)>,
    ) {
        let (Some(prop), Some(edit)) = (row.prop, &row.edit) else {
            self.plain(ui, row, colors);
            return;
        };
        match edit {
            Edit::Rotation => {
                let current = number_of(row);
                let mut chosen = None;
                egui::ComboBox::from_id_salt(("rotation", prop))
                    .selected_text(&row.shown)
                    .show_ui(ui, |ui| {
                        for degrees in [0, 90, 180, 270] {
                            let on = (current - f64::from(degrees)).abs() < 0.5;
                            if ui.selectable_label(on, format!("{degrees}°")).clicked() && !on {
                                chosen = Some(Value::Number(f64::from(degrees)));
                            }
                        }
                    });
                applied.extend(chosen.map(|value| (prop, value)));
            }
            Edit::Mode => {
                let current = number_of(row);
                let mut chosen = None;
                egui::ComboBox::from_id_salt(("mode", prop))
                    .selected_text(&row.shown)
                    .show_ui(ui, |ui| {
                        for (at, name) in TEXT_MODES.iter().enumerate() {
                            let on = (current - at as f64).abs() < 0.5;
                            if ui.selectable_label(on, format!("{at} - {name}")).clicked() && !on {
                                chosen = Some(Value::Number(at as f64));
                            }
                        }
                    });
                applied.extend(chosen.map(|value| (prop, value)));
            }
            Edit::Choice(choices) => {
                let current = text_of(row);
                let mut chosen = None;
                egui::ComboBox::from_id_salt(("choice", prop))
                    .selected_text(&row.shown)
                    .show_ui(ui, |ui| {
                        for (value, label) in choices {
                            let on = *value == current;
                            if ui.selectable_label(on, label).clicked() && !on {
                                chosen = Some(Value::Text(value.clone()));
                            }
                        }
                    });
                applied.extend(chosen.map(|value| (prop, value)));
            }
            Edit::Color => {
                let response = self
                    .plain(ui, row, colors)
                    .on_hover_text("Double-click to change");
                if response.double_clicked() {
                    *colour_asked = Some(prop);
                }
            }
            Edit::Text | Edit::Number => {
                if self
                    .editing
                    .as_ref()
                    .is_some_and(|editing| editing.prop == prop)
                {
                    self.editor(ui, prop, matches!(edit, Edit::Number), applied);
                } else {
                    let response = self
                        .plain(ui, row, colors)
                        .on_hover_text("Double-click to edit");
                    if response.double_clicked() {
                        self.editing = Some(Editing {
                            prop,
                            text: match &row.value {
                                Some(Value::Text(text)) => text.clone(),
                                Some(Value::Number(_)) | None => row.shown.clone(),
                            },
                            focused: false,
                        });
                    }
                }
            }
        }
    }

    /// A value drawn as text, with its colour swatch; the response senses clicks.
    fn plain(&self, ui: &mut egui::Ui, row: &Row, colors: &Palette) -> egui::Response {
        ui.horizontal(|ui| {
            if let Some(swatch) = row.swatch {
                swatch_box(ui, swatch);
            }
            let text = if row.edit.is_some() {
                RichText::new(&row.shown)
            } else {
                RichText::new(&row.shown).color(theme::paint(colors.text_weak))
            };
            ui.add(egui::Label::new(text).sense(Sense::click()).truncate())
        })
        .inner
    }

    /// The box a value is typed in. Enter or leaving the box applies it, Escape drops it.
    fn editor(
        &mut self,
        ui: &mut egui::Ui,
        prop: Prop,
        numeric: bool,
        applied: &mut Vec<(Prop, Value)>,
    ) {
        let Some(editing) = self.editing.as_mut() else {
            return;
        };
        let response =
            ui.add(egui::TextEdit::singleline(&mut editing.text).desired_width(f32::INFINITY));
        if !editing.focused {
            response.request_focus();
            editing.focused = true;
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        if escape {
            self.editing = None;
        } else if response.lost_focus() {
            let text = std::mem::take(&mut editing.text);
            self.editing = None;
            if numeric {
                // a comma is a decimal point to many people; an unreadable number is let through
                // as not-a-number, which the shell turns into a message
                let value = text
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .unwrap_or(f64::NAN);
                applied.push((prop, Value::Number(value)));
            } else {
                applied.push((prop, Value::Text(text)));
            }
        }
    }
}

/// The number a row holds.
fn number_of(row: &Row) -> f64 {
    match row.value {
        Some(Value::Number(number)) => number,
        _ => 0.0,
    }
}

/// The text a row holds.
fn text_of(row: &Row) -> String {
    match &row.value {
        Some(Value::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

/// A small square of the colour.
fn swatch_box(ui: &mut egui::Ui, colour: DocColor) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    ui.painter().rect_filled(rect, 0.0, Color32::from_gray(128));
    ui.painter().rect_filled(
        rect.shrink(1.0),
        0.0,
        Color32::from_rgb(byte(colour.r), byte(colour.g), byte(colour.b)),
    );
}
