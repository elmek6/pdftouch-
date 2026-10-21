//! Print and Print Setup & Preview: the printer, the pages, how they are handled and a
//! measured picture of each sheet, in millimetres.
//!
//! The form's values are [`PrintForm`]'s and the arithmetic is `pdftouch-print`'s; this module
//! only draws them and asks the printer what its paper is. Print Setup is the same window
//! with a Save button: it keeps the choices and prints nothing.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, ColorImage, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2,
};
use pdftouch_core::clipboard::DocumentId;
use pdftouch_doc::PageVersion;
use pdftouch_print::{
    ARRANGE, RangeMode, Sheet, Subset, fmt_mm, layout, select_pages, with_copies,
};

use crate::printjob::{
    DevField, DevMode, IMAGE_DPIS, PERCENTS, PrintForm, PrintRequest, ROTATIONS, Raster, Scaling,
    capped_scale, rotation_label,
};
use crate::render;
use crate::shell::{PrintSource, Shell};
use crate::winprint::{self, Caps};

/// The preview's fixed size, like Foxit's: it always shows the whole sheet.
const PREVIEW: Vec2 = Vec2::new(270.0, 300.0);
/// Room left around the sheet for the dimension lines: left, top and right, bottom.
const MARGIN: Vec2 = Vec2::new(46.0, 24.0);
/// Room kept below the window's content for its title and its buttons.
const CHROME: f32 = 90.0;
/// How many page pictures the preview keeps before it starts again.
const KEPT: usize = 40;

/// What the window ended with this frame.
#[derive(Debug)]
pub enum Ended {
    /// Still open.
    Open,
    /// Closed without doing anything.
    Cancelled,
    /// Print Setup was saved.
    Saved,
    /// The pages are to be printed.
    Print(Box<PrintRequest>),
}

/// What a page picture in the preview was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Made {
    document: DocumentId,
    version: PageVersion,
    page: usize,
    annotations: bool,
    pixels: u32,
    rotation: i32,
}

/// The Print window and what has been chosen in it.
pub struct PrintDialog {
    setup: bool,
    form: PrintForm,
    source: PrintSource,
    printers: Vec<String>,
    /// Driver settings chosen in this window, by printer.
    modes: HashMap<String, DevMode>,
    caps: Caps,
    caps_error: Option<String>,
    caps_stale: bool,
    sheet: usize,
    error: Option<String>,
    pictures: HashMap<Made, TextureHandle>,
}

impl PrintDialog {
    /// The window for the document on screen, starting from what was chosen last time.
    /// `None` when nothing is open.
    pub fn new(shell: &mut Shell, setup: bool) -> Option<Self> {
        let source = shell.print_source()?;
        let printers = winprint::printers();
        let mut form = PrintForm::restored(shell.store(), source.sizes.len());
        if !printers.contains(&form.printer) {
            form.printer = winprint::default_printer()
                .filter(|name| printers.contains(name))
                .or_else(|| printers.first().cloned())
                .unwrap_or_default();
        }
        form.last = source.sizes.len().max(1);
        form.file_dpi = source.image_dpi;
        Some(Self {
            setup,
            form,
            source,
            printers,
            modes: HashMap::new(),
            caps: Caps::A4,
            caps_error: None,
            caps_stale: true,
            sheet: 0,
            error: None,
            pictures: HashMap::new(),
        })
    }

    /// Ask the printer about its paper again if the printer or its settings changed.
    fn refresh_caps(&mut self) {
        if !self.caps_stale {
            return;
        }
        self.caps_stale = false;
        if self.form.printer.is_empty() {
            self.caps = Caps::A4;
            self.caps_error = None;
            return;
        }
        match winprint::caps(&self.form.printer, self.modes.get(&self.form.printer)) {
            Ok(caps) => {
                self.caps = caps;
                self.caps_error = None;
            }
            Err(error) => {
                self.caps = Caps::A4;
                self.caps_error = Some(error);
            }
        }
    }

    /// The sheets for one copy, with the pages they hold.
    fn sheets(&self) -> (Vec<Sheet>, Vec<usize>) {
        let options = self.form.options();
        let pages = select_pages(self.source.sizes.len(), self.source.current, options);
        let sheets =
            layout(&self.source.sizes, &pages, self.caps.printable, options).unwrap_or_default();
        (sheets, pages)
    }

    /// The driver's own window, then what it says about copies carried over to the form.
    fn properties(&mut self) {
        let name = self.form.printer.clone();
        match winprint::driver_dialog(&name, self.modes.get(&name)) {
            Ok(Some(mode)) => {
                if let Some(copies) = mode.get(DevField::Copies).filter(|copies| *copies > 0) {
                    self.form.copies = i32::from(copies);
                }
                if let Some(collate) = mode.get(DevField::Collate) {
                    self.form.collate = collate == 1;
                }
                self.modes.insert(name, mode);
                self.caps_stale = true;
                self.error = None;
            }
            Ok(None) => {}
            Err(error) => self.error = Some(error),
        }
    }

    /// Draw the window; the answer says whether it is still open.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, error_color: Color32) -> Ended {
        self.refresh_caps();
        let (sheets, pages) = self.sheets();
        self.sheet = self.sheet.min(sheets.len().saturating_sub(1));
        let mut ended = Ended::Open;
        let title = if self.setup {
            "Print Setup & Preview"
        } else {
            "Print"
        };
        let modal = egui::Modal::new(Id::new("print")).show(ctx, |ui| {
            ui.heading(title);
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
                        ui.vertical(|ui| self.preview_group(ui, ctx, shell, &sheets));
                    });
                });
            if let Some(error) = self.error.as_ref().or(self.caps_error.as_ref()) {
                ui.colored_label(error_color, error);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can_print = !pages.is_empty();
                if self.setup {
                    if ui.button("Save").clicked() {
                        ended = Ended::Saved;
                    }
                } else {
                    let ready = can_print && !self.printers.is_empty();
                    let button = ui.add_enabled(ready, egui::Button::new("Print"));
                    let button = if !can_print {
                        button.on_disabled_hover_text("No pages to print in this selection")
                    } else if self.printers.is_empty() {
                        button.on_disabled_hover_text("No printer is installed")
                    } else {
                        button
                    };
                    if button.clicked() {
                        ended = self.request(&sheets);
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
        if matches!(ended, Ended::Saved | Ended::Print(_)) {
            self.form.keep(shell.store_mut());
            shell.store().save();
        }
        ended
    }

    /// What to print: the sheets of one copy repeated as the copies and collation say.
    fn request(&mut self, sheets: &[Sheet]) -> Ended {
        if render::library().is_none() {
            self.error = Some("pdfium.dll was not found: pages cannot be printed.".to_owned());
            return Ended::Open;
        }
        let options = self.form.options();
        // the program lays copies out itself, so the driver is told to print one
        let mode = self
            .modes
            .get(&self.form.printer)
            .cloned()
            .map(|mode| mode.with(DevField::Copies, 1));
        Ended::Print(Box::new(PrintRequest {
            printer: self.form.printer.clone(),
            mode,
            title: self.source.name.clone(),
            sheets: with_copies(sheets, options),
            sizes: self.source.sizes.clone(),
            annotations: self.form.annotations,
        }))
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
                egui::ComboBox::from_id_salt("printer")
                    .selected_text(shown)
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for name in &self.printers {
                            if ui
                                .selectable_value(&mut self.form.printer, name.clone(), name)
                                .changed()
                            {
                                self.caps_stale = true;
                            }
                        }
                    });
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
        let form = &mut self.form;
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("Print Range").strong());
            ui.radio_value(&mut form.range_mode, RangeMode::All, "All");
            ui.radio_value(
                &mut form.range_mode,
                RangeMode::Current,
                format!("Current page ({})", self.source.current + 1),
            );
            ui.horizontal(|ui| {
                ui.radio_value(&mut form.range_mode, RangeMode::Range, "Pages from");
                let first = ui.add(egui::DragValue::new(&mut form.first).range(1..=count));
                ui.label("to");
                let last = ui.add(egui::DragValue::new(&mut form.last).range(1..=count));
                if first.changed() || last.changed() {
                    form.range_mode = RangeMode::Range;
                    if first.changed() {
                        form.last = form.last.max(form.first);
                    } else {
                        form.first = form.first.min(form.last);
                    }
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
            let (response, painter) = ui.allocate_painter(PREVIEW, Sense::click_and_drag());
            let (paper_w, paper_h) = self.caps.paper;
            let room = PREVIEW - MARGIN * 2.0;
            let scale = (room.x / paper_w as f32)
                .min(room.y / paper_h as f32)
                .max(0.01);
            let size = Vec2::new(paper_w as f32 * scale, paper_h as f32 * scale);
            let origin = response.rect.min
                + Vec2::new(
                    MARGIN.x + (room.x - size.x) / 2.0,
                    MARGIN.y + (room.y - size.y) / 2.0,
                );
            let paper = Rect::from_min_size(origin, size);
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
                    if let Some(picture) = self.picture(ctx, shell, placement, wanted) {
                        let painter = painter.with_clip_rect(paper);
                        painter.image(
                            picture.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        painter.rect_stroke(
                            rect,
                            0.0,
                            Stroke::new(1.0_f32, Color32::from_gray(150)),
                            StrokeKind::Middle,
                        );
                    } else {
                        painter.rect_stroke(
                            rect,
                            0.0,
                            Stroke::new(1.0_f32, Color32::from_gray(150)),
                            StrokeKind::Middle,
                        );
                    }
                }
            }
            // the page can be dragged where it is placed by hand
            let free = !self.form.auto_center && self.form.per_sheet == 1;
            if free {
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
                    self.sheet = 0;
                }
                if ui.add_enabled(at > 0, egui::Button::new("<")).clicked() {
                    self.sheet = at - 1;
                }
                ui.label(format!(
                    "{} of {count}",
                    if count == 0 { 0 } else { at + 1 }
                ));
                if ui
                    .add_enabled(at + 1 < count, egui::Button::new(">"))
                    .clicked()
                {
                    self.sheet = at + 1;
                }
                if ui
                    .add_enabled(at + 1 < count, egui::Button::new(">|"))
                    .clicked()
                {
                    self.sheet = count.saturating_sub(1);
                }
            });
            let reference = sheets
                .get(self.sheet)
                .and_then(|sheet| sheet.placements.first())
                .map_or(self.source.current, |placement| placement.page);
            let (dw, dh) = self
                .source
                .sizes
                .get(reference)
                .copied()
                .unwrap_or((0.0, 0.0));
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
            let (x, y) = sheets
                .get(self.sheet)
                .and_then(|sheet| sheet.placements.first())
                .map_or((0.0, 0.0), |placement| (placement.rect.0, placement.rect.1));
            let to_mm = |points: f64| points * 25.4 / 72.0;
            self.form.position_mm = (
                to_mm(x + f64::from(delta.x)).clamp(0.0, 2000.0),
                to_mm(y + f64::from(delta.y)).clamp(0.0, 2000.0),
            );
        }
    }

    /// The picture of a placed page for the preview, made when it is not there yet.
    fn picture(
        &mut self,
        ctx: &egui::Context,
        shell: &mut Shell,
        placement: &pdftouch_print::Placement,
        wanted: u32,
    ) -> Option<TextureHandle> {
        let (document, version) = shell.thumbnail_key(placement.page)?;
        let made = Made {
            document,
            version,
            page: placement.page,
            annotations: self.form.annotations,
            pixels: wanted,
            rotation: placement.rotation,
        };
        if let Some(texture) = self.pictures.get(&made) {
            return Some(texture.clone());
        }
        let (width, height) = self.source.sizes.get(placement.page).copied()?;
        let longest = width.max(height);
        if longest <= 0.0 {
            return None;
        }
        let scale = capped_scale(f64::from(wanted) / longest, (width, height));
        let bitmap = shell.render_page(placement.page, scale, self.form.annotations)?;
        let raster = Raster::of(&bitmap).rotated(placement.rotation);
        let image = ColorImage::from_rgb([raster.width, raster.height], &raster.rgb);
        let texture = ctx.load_texture("print-preview", image, TextureOptions::LINEAR);
        if self.pictures.len() >= KEPT {
            self.pictures.clear();
        }
        self.pictures.insert(made, texture.clone());
        Some(texture)
    }
}

fn arrange_label(count: usize) -> String {
    if count == 1 {
        "None".to_owned()
    } else {
        format!("{count} pages per sheet")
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
