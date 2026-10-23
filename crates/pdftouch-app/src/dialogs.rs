//! The page dialogs of the Document menu and the password window, drawn with `egui`.
//!
//! [`PageDialog`] and [`PasswordDialog`] decide what is asked and what the answer does; this
//! module only draws them. A refusal is shown inside the window, which stays open.

use std::collections::HashMap;

use eframe::egui::{self, Id, TextureHandle, TextureOptions, Ui};

use crate::pagedialog::{BoxFields, Choice, PageDialog, PageKind, degrees_text};
use crate::password::{PasswordDialog, Step};
use crate::shell::{Position, Shell, SourceFile};

/// Import's page pictures on the graphics card, by window and page, kept in the context's own
/// memory. `None` is a page that could not be drawn.
type Pictures = HashMap<(u64, usize), Option<TextureHandle>>;

/// How many pictures are kept before they start again.
const KEPT: usize = 20;

impl PageDialog {
    /// Draw the window. `false` once it is done with: answered or cancelled.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell) -> bool {
        let mut answer = None;
        let error_color = ctx.style().visuals.error_fg_color;
        let modal = egui::Modal::new(Id::new("page-dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(self.title());
            ui.add_space(6.0);
            self.body(ui, ctx, shell);
            if let Some(error) = &self.error {
                ui.add_space(4.0);
                ui.colored_label(error_color, error);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(self.ok_text()).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            None => true,
            Some(false) => false,
            Some(true) => !self.apply(shell),
        }
    }

    /// The part of the window that depends on the kind.
    fn body(&mut self, ui: &mut Ui, ctx: &egui::Context, shell: &Shell) {
        match self.kind.clone() {
            PageKind::Delete => self.scope_ui(ui, "Pages", false),
            PageKind::Export => {
                self.scope_ui(ui, "Pages", true);
                ui.label(
                    "The chosen pages are saved to a new PDF file; the open document does not change.",
                );
            }
            PageKind::Rotate => {
                egui::ComboBox::from_label("Orientation")
                    .selected_text(degrees_text(self.degrees))
                    .show_ui(ui, |ui| {
                        for degrees in [90, -90, 180] {
                            ui.selectable_value(&mut self.degrees, degrees, degrees_text(degrees));
                        }
                    });
                ui.add_space(6.0);
                self.scope_ui(ui, "Pages", true);
            }
            PageKind::Move => {
                ui.horizontal(|ui| {
                    ui.label(format!("New position of page {}:", self.page + 1));
                    ui.add(egui::DragValue::new(&mut self.target).range(1..=self.count));
                });
                ui.label("The page moves to this number; the other pages shift.");
            }
            PageKind::Insert => {
                self.position_ui(ui, "Insert Page");
                self.page_box_ui(ui, "Page Size");
                self.content_ui(ui);
            }
            PageKind::Layout => {
                self.page_box_ui(ui, "Page Size");
                self.content_ui(ui);
                ui.horizontal(|ui| {
                    ui.label("Page Rotate:");
                    egui::ComboBox::from_id_salt("layout-rotation")
                        .selected_text(format!("{}", self.rotation))
                        .show_ui(ui, |ui| {
                            for degrees in [0, 90, 180, 270] {
                                ui.selectable_value(
                                    &mut self.rotation,
                                    degrees,
                                    format!("{degrees}"),
                                );
                            }
                        });
                });
                ui.add_space(6.0);
                self.scope_ui(ui, "Apply to", true);
            }
            PageKind::Import(path, source) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.label(format!("{name}: {} pages", source.pages));
                ui.add_space(6.0);
                self.preview_ui(ui, ctx, shell, &path, &source);
                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.label("Pages to import");
                    ui.radio_value(&mut self.choice, Choice::All, "All");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.choice, Choice::Range, "Pages:");
                        let typed = ui.add(
                            egui::TextEdit::singleline(&mut self.range)
                                .hint_text("e.g. 1-3, 5, 8-"),
                        );
                        if typed.changed() {
                            self.range_typed();
                        }
                    });
                });
                ui.add_space(6.0);
                self.position_ui(ui, "Insert at");
            }
        }
    }

    /// The small picture of a page of the file to import, with the number to choose it by.
    fn preview_ui(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        shell: &Shell,
        path: &std::path::Path,
        source: &SourceFile,
    ) {
        let last = self.clamp_preview(source.pages);
        ui.horizontal(|ui| {
            ui.label("Preview page:");
            ui.add(egui::DragValue::new(&mut self.preview_page).range(1..=last));
        });
        let key = (self.serial, self.preview_page);
        let store = Id::new("import-previews");
        let mut kept = ctx.data_mut(|data| data.get_temp::<Pictures>(store).unwrap_or_default());
        if !kept.contains_key(&key) {
            let texture = self.preview(shell, path, source, key.1).map(|raster| {
                let image = egui::ColorImage::from_rgb([raster.width, raster.height], &raster.rgb);
                ctx.load_texture("import-preview", image, TextureOptions::LINEAR)
            });
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(key, texture);
            ctx.data_mut(|data| data.insert_temp(store, kept.clone()));
        }
        match kept.get(&key) {
            Some(Some(texture)) => {
                ui.image((texture.id(), texture.size_vec2()));
            }
            _ => {
                ui.weak("No preview (pdfium.dll is missing or the page cannot be drawn).");
            }
        }
    }

    /// "Current page / All pages / Pages: [....]".
    fn scope_ui(&mut self, ui: &mut Ui, title: &str, allow_all: bool) {
        ui.group(|ui| {
            ui.label(title);
            ui.radio_value(
                &mut self.choice,
                Choice::Current,
                format!("Current page ({})", self.page + 1),
            );
            if allow_all {
                ui.radio_value(
                    &mut self.choice,
                    Choice::All,
                    format!("All pages ({})", self.count),
                );
            }
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.choice, Choice::Range, "Pages:");
                let typed = ui
                    .add(egui::TextEdit::singleline(&mut self.range).hint_text("e.g. 1-3, 5, 8-"));
                if typed.changed() {
                    self.range_typed();
                }
            });
        });
    }

    /// "Before / After the current page".
    fn position_ui(&mut self, ui: &mut Ui, title: &str) {
        ui.group(|ui| {
            ui.label(title);
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.position, Position::Before, "Before current page");
                ui.radio_value(&mut self.position, Position::After, "After current page");
            });
        });
    }

    /// The page box: left margin, bottom margin, width, height.
    fn page_box_ui(&mut self, ui: &mut Ui, title: &str) {
        ui.group(|ui| {
            ui.label(title);
            box_grid(ui, "media-box", &mut self.media);
        });
    }

    /// The content box, with the button that makes it the page box.
    fn content_ui(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.group(|ui| {
            ui.label("Content Size");
            if ui.button("Page size is content size").clicked() {
                self.content_is_page();
            }
            box_grid(ui, "content-box", &mut self.content);
        });
    }
}

/// The four numbers of a box, two by two, as the Python window lays them out.
fn box_grid(ui: &mut Ui, id: &str, fields: &mut BoxFields) {
    egui::Grid::new(id).num_columns(3).show(ui, |ui| {
        for (row, (label, value)) in BoxFields::LABELS
            .iter()
            .zip(fields.0.iter_mut())
            .enumerate()
        {
            ui.label(*label);
            ui.add(
                egui::DragValue::new(value)
                    .speed(0.5)
                    .suffix(" pt")
                    .range(BoxFields::range(row)),
            );
            ui.end_row();
        }
    });
}

impl PasswordDialog {
    /// Draw the window and act on the answer.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell) -> Step {
        let error_color = ctx.style().visuals.error_fg_color;
        let name = self.file_name();
        let mut answer = None;
        let modal = egui::Modal::new(Id::new("password")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Password");
            ui.add_space(6.0);
            ui.label(format!("\"{name}\" is password protected."));
            if self.again {
                ui.colored_label(error_color, "Wrong password.");
            }
            ui.add_space(6.0);
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.password)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
            if self.take_focus() {
                field.request_focus();
            }
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || entered {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            None => Step::Asking,
            Some(false) => Step::Done,
            Some(true) => self.try_password(shell),
        }
    }
}
