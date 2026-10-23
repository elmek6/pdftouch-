//! The Print window drawn with `egui`: [`PrintDialog`] decides, this only paints it.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, ColorImage, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use pdftouch_print::{ARRANGE, RangeMode, Sheet, Subset, fmt_mm};

use crate::printdialog::{
    Ended, KEPT, Made, PREVIEW, PreviewFit, PrintDialog, SheetStep, arrange_label,
};
use crate::printjob::{IMAGE_DPIS, PERCENTS, ROTATIONS, Scaling, rotation_label};
use crate::shell::Shell;

/// Room kept below the window's content for its title and its buttons.
const CHROME: f32 = 90.0;

/// The preview's page pictures on the graphics card, kept in the context's own memory.
type Pictures = HashMap<Made, TextureHandle>;

fn vec(pair: (f32, f32)) -> Vec2 {
    Vec2::new(pair.0, pair.1)
}

impl PrintDialog {
    /// Draw the window; the answer says whether it is still open.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, error_color: Color32) -> Ended {
        let frame = self.begin_frame();
        let mut ended = Ended::Open;
        let modal = egui::Modal::new(Id::new("print")).show(ctx, |ui| {
            ui.heading(self.title());
            ui.add_space(4.0);
            // on a short screen the form scrolls and the buttons stay in sight
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - CHROME).max(200.0))
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(330.0);
                            self.printer_group(ui);
                            self.range_group(ui);
                            self.handling_group(ui);
                        });
                        ui.vertical(|ui| self.preview_group(ui, ctx, shell, &frame.sheets));
                    });
                });
            if let Some(message) = self.message() {
                ui.colored_label(error_color, message);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if self.setup {
                    if ui.button("Save").clicked() {
                        ended = Ended::Saved;
                    }
                } else {
                    let refusal = self.print_refusal(&frame);
                    let button = ui.add_enabled(refusal.is_none(), egui::Button::new("Print"));
                    let button = match refusal {
                        Some(why) => button.on_disabled_hover_text(why),
                        None => button,
                    };
                    if button.clicked() {
                        ended = self.request(&frame.sheets);
                    }
                }
                if ui.button("Cancel").clicked() {
                    ended = Ended::Cancelled;
                }
            });
        });
        if modal.should_close() && matches!(ended, Ended::Open) {
            ended = Ended::Cancelled;
        }
        self.finish(shell, &ended);
        ended
    }

    fn printer_group(&mut self, ui: &mut Ui) {
        ui.group(|ui| {
            ui.label(egui::RichText::new("Printer").strong());
            ui.horizontal(|ui| {
                ui.label("Name:");
                let shown = if self.form.printer.is_empty() {
                    "No printer installed".to_owned()
                } else {
                    self.form.printer.clone()
                };
                let mut chosen = None;
                egui::ComboBox::from_id_salt("printer")
                    .selected_text(shown)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for name in &self.printers {
                            let on = *name == self.form.printer;
                            if ui.selectable_label(on, name).clicked() {
                                chosen = Some(name.clone());
                            }
                        }
                    });
                if let Some(name) = chosen {
                    self.choose_printer(&name);
                }
                let properties = ui
                    .add_enabled(!self.form.printer.is_empty(), egui::Button::new("Properties…"))
                    .on_hover_text(
                        "The printer driver's own settings (paper, orientation, duplex, colour, tray)",
                    );
                if properties.clicked() {
                    self.properties();
                }
            });
        });
    }

    fn range_group(&mut self, ui: &mut Ui) {
        let count = self.source.sizes.len().max(1);
        let current = self.source.current + 1;
        let mut edited = None;
        let form = &mut self.form;
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Print Range").strong());
            ui.radio_value(&mut form.range_mode, RangeMode::All, "All");
            ui.radio_value(
                &mut form.range_mode,
                RangeMode::Current,
                format!("Current page ({current})"),
            );
            ui.horizontal(|ui| {
                ui.radio_value(&mut form.range_mode, RangeMode::Range, "Pages from");
                let first = ui.add(egui::DragValue::new(&mut form.first).range(1..=count));
                ui.label("to");
                let last = ui.add(egui::DragValue::new(&mut form.last).range(1..=count));
                if first.changed() || last.changed() {
                    edited = Some(first.changed());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Subset:");
                egui::ComboBox::from_id_salt("subset")
                    .selected_text(match form.subset {
                        Subset::All => "All pages in range",
                        Subset::Odd => "Odd pages only",
                        Subset::Even => "Even pages only",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut form.subset, Subset::All, "All pages in range");
                        ui.selectable_value(&mut form.subset, Subset::Odd, "Odd pages only");
                        ui.selectable_value(&mut form.subset, Subset::Even, "Even pages only");
                    });
                ui.checkbox(&mut form.reverse, "Reverse pages");
            });
        });
        if let Some(first_changed) = edited {
            self.range_edited(first_changed);
        }
    }

    fn handling_group(&mut self, ui: &mut Ui) {
        let form = &mut self.form;
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Print Handling").strong());
            egui::Grid::new("handling").num_columns(2).show(ui, |ui| {
                ui.label("Copies:");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut form.copies).range(1..=999));
                    ui.add_enabled(form.copies > 1, egui::Checkbox::new(&mut form.collate, "Collate"));
                });
                ui.end_row();

                ui.label("Page Scaling:");
                ui.horizontal(|ui| {
                    scaling_box(ui, &mut form.scaling);
                });
                ui.end_row();

                if let Some(file_dpi) = form.file_dpi {
                    ui.label("Resolution:");
                    ui.add_enabled_ui(form.scaling == Scaling::Actual, |ui| {
                        resolution_box(ui, &mut form.resolution, file_dpi);
                    })
                    .response
                    .on_hover_text(
                        "With Actual Size: image pixels per inch on paper. More dpi prints the image smaller and sharper.",
                    );
                    ui.end_row();
                }

                ui.label("Page Arrange:");
                egui::ComboBox::from_id_salt("arrange")
                    .selected_text(arrange_label(form.per_sheet))
                    .show_ui(ui, |ui| {
                        for count in ARRANGE {
                            ui.selectable_value(&mut form.per_sheet, count, arrange_label(count));
                        }
                    });
                ui.end_row();

                ui.label("Page Rotate:");
                egui::ComboBox::from_id_salt("rotate")
                    .selected_text(rotation_label(form.rotate))
                    .show_ui(ui, |ui| {
                        for degrees in ROTATIONS {
                            ui.selectable_value(&mut form.rotate, degrees, rotation_label(degrees));
                        }
                    });
                ui.end_row();

                ui.label("");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut form.auto_rotate, "Auto-Rotate");
                    ui.checkbox(&mut form.auto_center, "Auto-Center");
                });
                ui.end_row();

                let free = !form.auto_center && form.per_sheet == 1;
                ui.label("Position:");
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(free, |ui| {
                        ui.label("X:");
                        ui.add(
                            egui::DragValue::new(&mut form.position_mm.0)
                                .range(0.0..=2000.0)
                                .speed(0.5)
                                .max_decimals(1),
                        );
                        ui.label("Y:");
                        ui.add(
                            egui::DragValue::new(&mut form.position_mm.1)
                                .range(0.0..=2000.0)
                                .speed(0.5)
                                .max_decimals(1),
                        );
                        ui.label("mm");
                    });
                })
                .response
                .on_hover_text(
                    "Where the page goes on the paper (its top-left corner) when Auto-Center is off. \
                     You can also drag it in the preview.",
                );
                ui.end_row();

                ui.label("Print What:");
                egui::ComboBox::from_id_salt("what")
                    .selected_text(if form.annotations {
                        "Document and Markups"
                    } else {
                        "Document"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut form.annotations, true, "Document and Markups");
                        ui.selectable_value(&mut form.annotations, false, "Document");
                    });
                ui.end_row();
            });
        });
    }

    fn preview_group(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        shell: &mut Shell,
        sheets: &[Sheet],
    ) {
        ui.group(|ui| {
            ui.label(egui::RichText::new("Preview").strong());
            let (response, painter) = ui.allocate_painter(vec(PREVIEW), Sense::click_and_drag());
            let (paper_w, paper_h) = self.caps.paper;
            let fit = PreviewFit::of(self.caps.paper);
            let scale = fit.scale;
            let origin = response.rect.min + vec(fit.offset);
            let paper = Rect::from_min_size(origin, vec(fit.size));
            let ink = ui.visuals().text_color();
            painter.rect_filled(
                paper.translate(Vec2::splat(3.0)),
                0.0,
                Color32::from_black_alpha(50),
            );
            painter.rect_filled(paper, 0.0, Color32::WHITE);
            painter.rect_stroke(
                paper,
                0.0,
                Stroke::new(1.0_f32, Color32::from_gray(90)),
                StrokeKind::Middle,
            );
            let (px, py, pw, ph) = self.caps.printable;
            let area = Rect::from_min_size(
                origin + Vec2::new(px as f32, py as f32) * scale,
                Vec2::new(pw as f32, ph as f32) * scale,
            );
            painter.rect_stroke(
                area,
                0.0,
                Stroke::new(1.0_f32, Color32::from_gray(190)),
                StrokeKind::Middle,
            );

            let ppp = ctx.pixels_per_point();
            let mut page_rect = None;
            if let Some(sheet) = sheets.get(self.sheet) {
                for placement in &sheet.placements {
                    let (x, y, w, h) = placement.rect;
                    let rect = Rect::from_min_size(
                        origin + Vec2::new(x as f32, y as f32) * scale,
                        Vec2::new(w as f32, h as f32) * scale,
                    );
                    page_rect.get_or_insert(rect);
                    let wanted = (rect.width().max(rect.height()) * ppp).ceil().max(1.0) as u32;
                    if let Some(picture) = self.texture(ctx, shell, placement, wanted) {
                        let painter = painter.with_clip_rect(paper);
                        painter.image(
                            picture.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(1.0_f32, Color32::from_gray(150)),
                        StrokeKind::Middle,
                    );
                }
            }
            // the page can be dragged where it is placed by hand
            if self.page_is_free() {
                self.drag(&response, page_rect, scale, sheets);
            }
            // dimension lines, in millimetres
            let font = egui::FontId::proportional(11.0);
            painter.text(
                Pos2::new(paper.center().x, paper.top() - 12.0),
                Align2::CENTER_CENTER,
                format!("{} mm", fmt_mm(paper_w)),
                font.clone(),
                ink,
            );
            painter.text(
                Pos2::new(paper.left() - 6.0, paper.center().y),
                Align2::RIGHT_CENTER,
                format!("{} mm", fmt_mm(paper_h)),
                font,
                ink,
            );

            ui.horizontal(|ui| {
                let count = sheets.len();
                let at = self.sheet;
                if ui.add_enabled(at > 0, egui::Button::new("|<")).clicked() {
                    self.step(SheetStep::First, count);
                }
                if ui.add_enabled(at > 0, egui::Button::new("<")).clicked() {
                    self.step(SheetStep::Previous, count);
                }
                ui.label(format!(
                    "{} of {count}",
                    if count == 0 { 0 } else { at + 1 }
                ));
                if ui
                    .add_enabled(at + 1 < count, egui::Button::new(">"))
                    .clicked()
                {
                    self.step(SheetStep::Next, count);
                }
                if ui
                    .add_enabled(at + 1 < count, egui::Button::new(">|"))
                    .clicked()
                {
                    self.step(SheetStep::Last, count);
                }
            });
            let (dw, dh) = self.reference_size(sheets);
            ui.label(format!("Document: {} × {} mm", fmt_mm(dw), fmt_mm(dh)));
            ui.label(format!(
                "Paper: {} × {} mm",
                fmt_mm(paper_w),
                fmt_mm(paper_h)
            ));
        });
    }

    /// Move the page in the preview with the mouse: the position fields follow.
    fn drag(
        &mut self,
        response: &egui::Response,
        page: Option<Rect>,
        scale: f32,
        sheets: &[Sheet],
    ) {
        let Some(page) = page else { return };
        let over = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
            .is_some_and(|at| page.contains(at));
        if over {
            response.ctx.set_cursor_icon(egui::CursorIcon::Move);
        }
        if response.dragged() && scale > 0.0 {
            let delta = response.drag_delta() / scale;
            self.drag_by((f64::from(delta.x), f64::from(delta.y)), sheets);
        }
    }

    /// The texture of a placed page for the preview, made when it is not there yet.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        shell: &mut Shell,
        placement: &pdftouch_print::Placement,
        wanted: u32,
    ) -> Option<TextureHandle> {
        let made = self.picture_key(shell, placement, wanted)?;
        let id = Id::new("print-pictures");
        let kept = ctx.data_mut(|data| data.get_temp::<Pictures>(id).unwrap_or_default());
        if let Some(texture) = kept.get(&made) {
            return Some(texture.clone());
        }
        let raster = self.picture(shell, &made, placement)?;
        let image = ColorImage::from_rgb([raster.width, raster.height], &raster.rgb);
        let texture = ctx.load_texture("print-preview", image, TextureOptions::LINEAR);
        let mut kept = kept;
        if kept.len() >= KEPT {
            kept.clear();
        }
        kept.insert(made, texture.clone());
        ctx.data_mut(|data| data.insert_temp(id, kept));
        Some(texture)
    }
}

/// The scaling list: the named ways, the usual percentages, and a number to type.
fn scaling_box(ui: &mut Ui, scaling: &mut Scaling) {
    egui::ComboBox::from_id_salt("scaling")
        .selected_text(scaling.label())
        .show_ui(ui, |ui| {
            for named in Scaling::NAMED {
                ui.selectable_value(scaling, named, named.label());
            }
            ui.separator();
            for percent in PERCENTS {
                ui.selectable_value(
                    scaling,
                    Scaling::Percent(percent),
                    Scaling::Percent(percent).label(),
                );
            }
        });
    if let Scaling::Percent(value) = scaling {
        ui.add(
            egui::DragValue::new(value)
                .range(1.0..=1000.0)
                .suffix("%")
                .max_decimals(2),
        )
        .on_hover_text("Type a percentage between 1 and 1000");
    } else if ui
        .small_button("%")
        .on_hover_text("Choose your own percentage")
        .clicked()
    {
        *scaling = Scaling::Percent(100.0);
    }
}

/// The resolution list of a picture: its own, then the usual ones.
fn resolution_box(ui: &mut Ui, resolution: &mut Option<f64>, file_dpi: f64) {
    let own = format!("As in the file ({} dpi)", (file_dpi * 10.0).round() / 10.0);
    let shown = resolution.map_or_else(|| own.clone(), |dpi| format!("{dpi} dpi"));
    egui::ComboBox::from_id_salt("resolution")
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(resolution, None, own);
            for dpi in IMAGE_DPIS {
                ui.selectable_value(resolution, Some(dpi), format!("{dpi} dpi"));
            }
        });
}
