//! The two side panels, drawn: the page thumbnails and the property list.
//!
//! What they show and keep is decided without a window — [`crate::panelstate`] for the strip's
//! bookkeeping and the list's edits, [`crate::thumbs`] for the thumbnails' arithmetic,
//! [`crate::shell`] for the rows of the property list and for what an edit does. This module
//! only draws it and passes what the person did back.

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, pos2, vec2,
};
use pdftouch_core::editor::Rgb as DocColor;

use crate::panelstate::{self, PER_FRAME, PropertyState, StripState, choices};
use crate::shell::{Edit, Group, Prop, Row, Shell, Value};
use crate::theme::{self, Palette};
use crate::thumbs;

/// The page thumbnails.
#[derive(Default)]
pub struct Thumbnails {
    state: StripState<TextureHandle>,
}

impl Thumbnails {
    /// An empty strip.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw the strip; a click on a page goes there.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell, colors: &Palette) {
        let Some((count, current)) = self.state.begin(shell) else {
            return;
        };
        let row = thumbs::row_height();
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(offset) = self.state.take_scroll() {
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
                let ctx = ui.ctx().clone();
                self.state.refresh(shell, page, &mut budget, |raster| {
                    let image = ColorImage::from_rgb([raster.width, raster.height], &raster.rgb);
                    ctx.load_texture("thumb", image, TextureOptions::LINEAR)
                });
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
        let (offset, height) = (output.state.offset.y, output.inner_rect.height());
        if self.state.arrived(current, row, offset, height) {
            ui.ctx().request_repaint();
        }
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
        let (width, height) = self.state.size_of(page);
        let page_rect =
            egui::Rect::from_center_size(area.center(), vec2(width as f32, height as f32));
        painter.rect_filled(
            page_rect.translate(vec2(1.0, 1.0)),
            0.0,
            Color32::from_black_alpha(60),
        );
        match self.state.get(page) {
            Some(thumb) => painter.image(
                thumb.image.id(),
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

/// The property list.
#[derive(Default)]
pub struct Properties {
    state: PropertyState,
}

impl Properties {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw the list. A colour row asks for the colour window: which colour is returned.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell, colors: &Palette) -> Option<Prop> {
        self.state.begin(shell);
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
        panelstate::apply(shell, applied);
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
            Edit::Rotation | Edit::Mode | Edit::Choice(_) => {
                let mut chosen = None;
                egui::ComboBox::from_id_salt(("choice", prop))
                    .selected_text(&row.shown)
                    .show_ui(ui, |ui| {
                        for choice in choices(row, edit) {
                            if ui.selectable_label(choice.on, &choice.label).clicked() && !choice.on
                            {
                                chosen = Some(choice.value);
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
                if self.state.is_editing(prop) {
                    self.editor(ui, matches!(edit, Edit::Number), applied);
                } else {
                    let response = self
                        .plain(ui, row, colors)
                        .on_hover_text("Double-click to edit");
                    if response.double_clicked() {
                        self.state.begin_edit(prop, row);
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
    fn editor(&mut self, ui: &mut egui::Ui, numeric: bool, applied: &mut Vec<(Prop, Value)>) {
        let Some(editing) = self.state.editing.as_mut() else {
            return;
        };
        let response =
            ui.add(egui::TextEdit::singleline(&mut editing.text).desired_width(f32::INFINITY));
        if self.state.take_focus() {
            response.request_focus();
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        applied.extend(self.state.settle(escape, response.lost_focus(), numeric));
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
