//! The page dialogs of the Document menu, drawn with `egui`.
//!
//! One window type with a kind: they all ask the same few things — which pages, which
//! number, which place — and hand the answer to [`Shell`], which does the work and says what
//! happened. A refusal is shown inside the window, which stays open.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, Id, Ui};

use crate::shell::{BoxLayout, Position, Scope, Shell, SourceFile};

/// The longest side of the import preview, in pixels.
const PREVIEW_SIDE: f64 = 200.0;

/// A page picture on the graphics card (a texture has no `Debug` of its own).
#[derive(Clone)]
struct Preview(egui::TextureHandle);

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Preview")
    }
}

/// What a page window is for.
#[derive(Debug, Clone, PartialEq)]
pub enum PageKind {
    /// Document > Delete Pages.
    Delete,
    /// Document > Rotate Pages.
    Rotate,
    /// Document > Export Page(s).
    Export,
    /// Document > Layout.
    Layout,
    /// Document > Insert Page.
    Insert,
    /// Document > Move Page.
    Move,
    /// Document > Import Page(s): the file chosen and what it holds.
    Import(PathBuf, SourceFile),
}

/// Which of the three page choices is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Current,
    All,
    Range,
}

/// A box as the window edits it: left, bottom, width, height, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxFields([f64; 4]);

impl BoxFields {
    fn of(corners: [f64; 4]) -> Self {
        let [left, bottom, right, top] = corners;
        Self([left, bottom, right - left, top - bottom])
    }

    fn corners(self) -> [f64; 4] {
        let [left, bottom, width, height] = self.0;
        [left, bottom, left + width, bottom + height]
    }
}

/// A page window and what has been entered in it.
#[derive(Debug, Clone)]
pub struct PageDialog {
    kind: PageKind,
    page: usize,
    count: usize,
    choice: Choice,
    range: String,
    degrees: i64,
    target: usize,
    position: Position,
    media: BoxFields,
    content: BoxFields,
    rotation: i64,
    error: Option<String>,
    /// Import: the page shown (from one) and the pictures drawn so far, by page. `None` is a
    /// page that could not be drawn.
    preview_page: usize,
    previews: HashMap<usize, Option<Preview>>,
}

impl PageDialog {
    /// A window of this kind for the page on screen, filled from what the page has now.
    pub fn new(kind: PageKind, shell: &mut Shell) -> Option<Self> {
        let open = shell.current()?;
        let (page, count) = (open.page, open.document.page_count());
        let layout = shell.page_box_layout().unwrap_or(BoxLayout {
            media: [0.0, 0.0, 595.276, 841.89],
            crop: None,
            rotation: 0,
        });
        Some(Self {
            kind,
            page,
            count,
            choice: Choice::Current,
            range: String::new(),
            degrees: 90,
            target: page + 1,
            position: Position::Before,
            media: BoxFields::of(layout.media),
            content: BoxFields::of(layout.crop.unwrap_or(layout.media)),
            rotation: layout.rotation,
            error: None,
            preview_page: 1,
            previews: HashMap::new(),
        })
    }

    fn title(&self) -> &'static str {
        match self.kind {
            PageKind::Delete => "Delete Pages",
            PageKind::Rotate => "Rotate Pages",
            PageKind::Export => "Export Page(s)",
            PageKind::Layout => "Layout",
            PageKind::Insert => "New page attribute",
            PageKind::Move => "Move Page",
            PageKind::Import(..) => "Import Page(s)",
        }
    }

    fn ok_text(&self) -> &'static str {
        match self.kind {
            PageKind::Delete => "Delete",
            PageKind::Rotate => "Rotate",
            PageKind::Export => "Continue",
            PageKind::Move => "Move",
            PageKind::Insert => "Insert",
            PageKind::Import(..) => "Import",
            PageKind::Layout => "OK",
        }
    }

    /// The pages the window's choice names.
    fn scope(&self) -> Scope {
        match self.choice {
            Choice::Current => Scope::Current,
            Choice::All => Scope::All,
            Choice::Range => Scope::Range(self.range.clone()),
        }
    }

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
                self.page_box_ui(ui, "Page Size", true);
                self.content_ui(ui);
            }
            PageKind::Layout => {
                self.page_box_ui(ui, "Page Size", true);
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
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.range)
                                    .hint_text("e.g. 1-3, 5, 8-"),
                            )
                            .changed()
                        {
                            self.choice = Choice::Range;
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
        let last = source.pages.max(1);
        self.preview_page = self.preview_page.clamp(1, last);
        ui.horizontal(|ui| {
            ui.label("Preview page:");
            ui.add(egui::DragValue::new(&mut self.preview_page).range(1..=last));
        });
        let page = self.preview_page;
        let texture = self.previews.entry(page).or_insert_with(|| {
            let bitmap = shell.source_preview(path, &source.password, page - 1, PREVIEW_SIDE)?;
            let mut rgb = Vec::with_capacity(bitmap.width * bitmap.height * 3);
            for line in 0..bitmap.height {
                let start = line * bitmap.stride;
                rgb.extend_from_slice(bitmap.data.get(start..start + bitmap.width * 3)?);
            }
            let image = egui::ColorImage::from_rgb([bitmap.width, bitmap.height], &rgb);
            Some(Preview(ctx.load_texture(
                "import-preview",
                image,
                egui::TextureOptions::LINEAR,
            )))
        });
        match texture {
            Some(Preview(texture)) => {
                ui.image((texture.id(), texture.size_vec2()));
            }
            None => {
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
                if ui
                    .add(egui::TextEdit::singleline(&mut self.range).hint_text("e.g. 1-3, 5, 8-"))
                    .changed()
                {
                    self.choice = Choice::Range;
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
    fn page_box_ui(&mut self, ui: &mut Ui, title: &str, page: bool) {
        let fields = if page {
            &mut self.media
        } else {
            &mut self.content
        };
        ui.group(|ui| {
            ui.label(title);
            box_grid(ui, if page { "media-box" } else { "content-box" }, fields);
        });
    }

    /// The content box, with the button that makes it the page box.
    fn content_ui(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.group(|ui| {
            ui.label("Content Size");
            if ui.button("Page size is content size").clicked() {
                self.content = self.media;
            }
            box_grid(ui, "content-box", &mut self.content);
        });
    }

    /// Carry the answer out; `true` when the window is done.
    fn apply(&mut self, shell: &mut Shell) -> bool {
        let outcome = match self.kind.clone() {
            PageKind::Delete => shell.delete_pages(&self.scope()),
            PageKind::Rotate => shell.rotate_pages(&self.scope(), self.degrees),
            PageKind::Move => shell.move_page(self.target.saturating_sub(1)),
            PageKind::Export => match self.export_target(shell) {
                Some(path) => shell.export_pages(&self.scope(), &path),
                None => return false, // the file dialog was cancelled: stay here
            },
            PageKind::Insert => {
                let media = self.media.corners();
                let crop = self.crop();
                shell.insert_blank_page(self.position, media, crop)
            }
            PageKind::Layout => {
                let layout = BoxLayout {
                    media: self.media.corners(),
                    crop: self.crop(),
                    rotation: self.rotation,
                };
                shell.set_page_layout(&self.scope(), &layout)
            }
            PageKind::Import(path, source) => {
                let password = source.password.clone();
                let pages = match self.choice {
                    Choice::Range => {
                        match Scope::Range(self.range.clone()).pages(0, self.source_pages()) {
                            Ok(pages) => Some(pages),
                            Err(error) => {
                                self.error = Some(error);
                                return false;
                            }
                        }
                    }
                    _ => None,
                };
                shell.import_pages(&path, pages.as_deref(), self.position, &password)
            }
        };
        match outcome {
            Ok(said) => {
                shell.say(said);
                true
            }
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    /// The content box, or `None` when it is the page box (no `/CropBox` is written).
    fn crop(&self) -> Option<[f64; 4]> {
        let (media, crop) = (self.media.corners(), self.content.corners());
        let same = media.iter().zip(&crop).all(|(a, b)| (a - b).abs() < 1e-6);
        (!same).then_some(crop)
    }

    /// How many pages the file to import has.
    fn source_pages(&self) -> usize {
        match &self.kind {
            PageKind::Import(_, source) => source.pages,
            _ => 0,
        }
    }

    /// Ask where the exported pages go.
    fn export_target(&self, shell: &Shell) -> Option<PathBuf> {
        let open = shell.current()?;
        let mut dialog = rfd::FileDialog::new().add_filter("PDF documents", &["pdf"]);
        match open.document.path() {
            Some(path) => {
                if let Some(folder) = path.parent() {
                    dialog = dialog.set_directory(folder);
                }
                let stem = path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default();
                dialog = dialog.set_file_name(format!("{stem}_pages.pdf"));
            }
            None => dialog = dialog.set_file_name("Untitled_pages.pdf"),
        }
        let mut path = dialog.save_file()?;
        if path
            .extension()
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("pdf"))
        {
            path.as_mut_os_string().push(".pdf");
        }
        Some(path)
    }
}

/// How a rotation reads in the list.
fn degrees_text(degrees: i64) -> &'static str {
    match degrees {
        90 => "90° clockwise",
        -90 => "90° counterclockwise",
        _ => "180°",
    }
}

/// The four numbers of a box, two by two, as the Python window lays them out.
fn box_grid(ui: &mut Ui, id: &str, fields: &mut BoxFields) {
    egui::Grid::new(id).num_columns(3).show(ui, |ui| {
        let labels = ["Left margin:", "Bottom margin:", "Width:", "Height:"];
        for (row, (label, value)) in labels.iter().zip(fields.0.iter_mut()).enumerate() {
            ui.label(*label);
            let drag = egui::DragValue::new(value).speed(0.5).suffix(" pt");
            ui.add(if row >= 2 {
                drag.range(1.0..=14_400.0)
            } else {
                drag.range(-14_400.0..=14_400.0)
            });
            ui.end_row();
        }
    });
}
