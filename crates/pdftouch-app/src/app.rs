//! The `egui` half: it draws the menus, carries out the commands and shows the state.
//!
//! This is the only module that knows `egui` exists. What a command is called, what it
//! does to the open documents and whether its code is here at all are decided in
//! [`crate::action`], [`crate::menu`] and [`crate::shell`], which are tested without a
//! window.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{self, Align, Color32, Id, Key as GuiKey, Layout, Modifiers, RichText};
use pdftouch_core::pagerange::PageSize;

use crate::action::{Action, Availability, Chord, Key};
use crate::icons::{self, IconSize};
use crate::menu::{EDIT_BAR, Entry, Menu, STANDARD_BAR};
use crate::pageview::{Fit, PageView};
use crate::render::library_error;
use crate::shell::{Outcome, Shell};
use crate::view;

/// The program's name, in the title bar and the About window.
pub const WINDOW_TITLE: &str = "PDF Touch+";

/// The icon attribution, kept in one place in the repository and shown in About.
const ICON_LICENSE: &str = include_str!("../../../assets/icons/LICENSE.txt");

/// The shortcut list of Help > Shortcuts; the keys the page view brings are marked.
const SHORTCUT_NOTES: &[(&str, &str)] = &[
    ("Ctrl+N / Ctrl+O", "New document / open a file"),
    ("Ctrl+S / Ctrl+Shift+S", "Save / save under another name"),
    ("Ctrl+W / Ctrl+Shift+W", "Close the document / close all"),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    (
        "Alt+T / P / N / L",
        "First / previous / next / last page (also Ctrl+Home, PgUp, PgDn, End)",
    ),
    ("Ctrl+G", "Go to page: the box in the status bar"),
    ("Ctrl+Shift+N / Alt+Del", "Insert a page / delete this page"),
    ("Ctrl+R / Ctrl+Shift+R", "Rotate the page right / left"),
    ("Ctrl+plus / Ctrl+minus / Ctrl+wheel", "Zoom in / out"),
    (
        "Ctrl+0 / Ctrl+1 / Ctrl+2",
        "Actual size / fit page / fit width",
    ),
    ("Ctrl+A / Esc", "Select all objects / select nothing"),
    ("Tab", "Select the next object"),
    (
        "Arrow keys (Shift: ten times)",
        "Move the selected objects by a point",
    ),
    (
        "Shift or Ctrl + click",
        "Add an object to the selection, or take it out",
    ),
    (
        "Alt + click",
        "Select the object underneath the selected one",
    ),
    (
        "Shift while dragging",
        "One direction only / keep the shape when resizing",
    ),
    ("F11", "Full screen"),
    ("F1", "This list"),
];

/// A window that waits for an answer.
enum Dialog {
    /// Help > Shortcuts.
    Shortcuts,
    /// Help > About.
    About,
    /// A document with unsaved changes is about to go.
    Unsaved(CloseTarget),
}

/// What the unsaved-changes question is being asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseTarget {
    /// One document.
    Document(usize),
    /// Every document.
    All,
    /// The program.
    Quit,
}

/// The window.
pub struct PdfTouch {
    /// The documents and the state they are shown with.
    shell: Shell,
    /// What is typed in the page box of the status bar.
    page_box: String,
    /// Whether the page box is to take the keyboard next frame (Ctrl+G).
    focus_page_box: bool,
    /// The window waiting for an answer, if any.
    dialog: Option<Dialog>,
    /// Whether the window may really close now.
    allow_close: bool,
    /// The title the window was last given.
    title: String,
    /// The page on screen.
    view: PageView,
    /// The icon textures made so far; `None` for a command that has no icon file.
    icons: HashMap<(Action, IconSize), Option<egui::TextureHandle>>,
}

impl PdfTouch {
    /// A window with nothing open yet.
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut shell = Shell::new();
        match library_error() {
            Some(trouble) => shell.say(trouble),
            None => shell.say("Open a PDF with Ctrl+O, or start a new one with Ctrl+N."),
        }
        Self {
            shell,
            page_box: String::new(),
            focus_page_box: false,
            dialog: None,
            allow_close: false,
            title: WINDOW_TITLE.to_owned(),
            view: PageView::new(),
            icons: HashMap::new(),
        }
    }

    /// The texture of a command's icon, made on first use.
    fn icon(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        size: IconSize,
    ) -> Option<egui::TextureHandle> {
        self.icons
            .entry((action, size))
            .or_insert_with(|| {
                let pixels = icons::load(action.icon()?, size)?;
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [pixels.width, pixels.height],
                    &pixels.rgba,
                );
                let name = format!("icon-{}", action.icon()?);
                Some(ctx.load_texture(name, image, egui::TextureOptions::NEAREST))
            })
            .clone()
    }

    // ------------------------------------------------------------------ commands

    /// Whether a command can be used right now.
    fn enabled(&self, action: Action) -> bool {
        if !action.ready() {
            return false;
        }
        let open = self.shell.current();
        match action {
            Action::New | Action::Open | Action::Shortcuts | Action::About | Action::Exit => true,
            Action::FullScreen => true,
            Action::CloseAll => !self.shell.docs().is_empty(),
            Action::Undo => open.is_some_and(|open| open.document.can_undo()),
            Action::Redo => open.is_some_and(|open| open.document.can_redo()),
            Action::DeletePage => open.is_some_and(|open| open.document.page_count() > 1),
            Action::FirstPage | Action::PreviousPage => open.is_some_and(|open| open.page > 0),
            Action::NextPage | Action::LastPage => {
                open.is_some_and(|open| open.page + 1 < open.document.page_count())
            }
            _ => open.is_some(),
        }
    }

    /// Carry out a command.
    fn perform(&mut self, action: Action, ctx: &egui::Context) {
        match action {
            Action::New => {
                let outcome = self.shell.new_document(PageSize::A4);
                self.shell.report(outcome);
            }
            Action::Open => self.open_dialog(),
            Action::Close => match self.shell.current_index() {
                Some(index) if self.shell.docs()[index].document.dirty() => {
                    self.dialog = Some(Dialog::Unsaved(CloseTarget::Document(index)));
                }
                Some(_) => self.shell.close_current(),
                None => {}
            },
            Action::CloseAll => {
                if self.shell.unsaved().is_empty() {
                    self.shell.close_all();
                } else {
                    self.dialog = Some(Dialog::Unsaved(CloseTarget::All));
                }
            }
            Action::Save => self.save_current(false),
            Action::SaveAs => self.save_current(true),
            Action::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::Undo => {
                let outcome = self.shell.undo();
                self.shell.report(outcome);
            }
            Action::Redo => {
                let outcome = self.shell.redo();
                self.shell.report(outcome);
            }
            Action::FirstPage => self.shell.go_page(0),
            Action::PreviousPage => self.shell.step_page(-1),
            Action::NextPage => self.shell.step_page(1),
            Action::LastPage => self.shell.go_page(usize::MAX),
            Action::GoToPage => self.focus_page_box = true,
            Action::InsertPage => {
                let outcome = self.shell.insert_page();
                self.shell.report(outcome);
            }
            Action::DeletePage => {
                let outcome = self.shell.delete_page();
                self.shell.report(outcome);
            }
            Action::DuplicatePage => {
                let outcome = self.shell.duplicate_page();
                self.shell.report(outcome);
            }
            Action::RotateRight => {
                let outcome = self.shell.rotate_page(90);
                self.shell.report(outcome);
            }
            Action::RotateLeft => {
                let outcome = self.shell.rotate_page(-90);
                self.shell.report(outcome);
            }
            Action::ZoomIn => self
                .shell
                .set_zoom(view::zoom_stepped(self.shell.zoom(), 1)),
            Action::ZoomOut => self
                .shell
                .set_zoom(view::zoom_stepped(self.shell.zoom(), -1)),
            Action::ActualSize => self.shell.set_zoom(1.0),
            Action::FitWidth => self.view.fit = Some(Fit::Width),
            Action::FitPage => self.view.fit = Some(Fit::Page),
            Action::SelectAll => self.shell.select_all(),
            Action::NextObject => self.shell.step_selection(1),
            Action::PreviousObject => self.shell.step_selection(-1),
            Action::Deselect => {
                self.shell.deselect();
                self.view.cancel();
            }
            Action::Filter(kind) => self.shell.toggle_kind(kind),
            Action::MakeAllSelectable => self.shell.show_all_kinds(),
            Action::FullScreen => {
                let full = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            Action::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Action::About => self.dialog = Some(Dialog::About),
            other => {
                if let Availability::Stage(stage) = other.availability() {
                    self.shell.say(format!(
                        "{}: {} comes with stage {}.",
                        other.label(),
                        stage.what(),
                        stage.name()
                    ));
                }
            }
        }
    }

    /// File > Open: one or more files.
    fn open_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .add_filter("All files", &["*"])
            .pick_files();
        for path in picked.unwrap_or_default() {
            let outcome = self.shell.open_path(path);
            self.shell.report(outcome);
        }
    }

    /// Save the current document, asking for a name when it has none.
    fn save_current(&mut self, ask: bool) {
        let outcome = self.save_outcome(ask);
        self.shell.report(outcome);
    }

    /// The save itself, so the dialogs can use it too.
    fn save_outcome(&mut self, ask: bool) -> Outcome {
        let Some(open) = self.shell.current() else {
            return Err("No document is open.".to_owned());
        };
        let known = open.document.path().map(PathBuf::from);
        let target = match (ask, &known) {
            (false, Some(_)) => None,
            _ => {
                let mut dialog = rfd::FileDialog::new().add_filter("PDF documents", &["pdf"]);
                if let Some(path) = &known {
                    if let Some(folder) = path.parent() {
                        dialog = dialog.set_directory(folder);
                    }
                    if let Some(name) = path.file_name() {
                        dialog = dialog.set_file_name(name.to_string_lossy());
                    }
                } else {
                    dialog = dialog.set_file_name(format!("{}.pdf", open.document.name()));
                }
                match dialog.save_file() {
                    Some(path) => Some(path),
                    None => return Ok("Not saved.".to_owned()),
                }
            }
        };
        self.shell.save(target)
    }

    // ------------------------------------------------------------------ drawing

    /// The menu bar, with the open documents listed to its right.
    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::MenuBar::new().ui(ui, |ui| {
            for menu in Menu::ALL {
                ui.menu_button(menu.label(), |ui| {
                    self.menu_entries(ui, ctx, menu.entries());
                    if menu == Menu::Window {
                        self.document_list(ui);
                    }
                });
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.shell.docs().len() > 1 {
                    let names = self.shell.labels();
                    let current = self.shell.current_index().unwrap_or(0);
                    egui::ComboBox::from_id_salt("documents")
                        .selected_text(names.get(current).cloned().unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for (index, name) in names.iter().enumerate() {
                                if ui.selectable_label(index == current, name).clicked() {
                                    self.shell.switch_to(index);
                                }
                            }
                        });
                }
            });
        });
    }

    /// The lines of one menu.
    fn menu_entries(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, entries: &[Entry]) {
        for entry in entries {
            match entry {
                Entry::Separator => {
                    ui.separator();
                }
                Entry::Submenu(submenu) => {
                    ui.menu_button(submenu.label(), |ui| {
                        self.menu_entries(ui, ctx, submenu.entries());
                    });
                }
                Entry::Command(action) => self.menu_command(ui, ctx, *action),
            }
        }
    }

    /// One command in a menu: greyed out when its stage is still to come.
    fn menu_command(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, action: Action) {
        let label = match action {
            Action::Filter(kind) if !self.shell.hidden().contains(&kind) => {
                format!("✓ {}", action.label())
            }
            Action::Filter(_) => format!("    {}", action.label()),
            _ => action.label(),
        };
        let side = size_of(IconSize::Menu);
        let mut button = match self.icon(ctx, action, IconSize::Menu) {
            Some(texture) => egui::Button::image_and_text((texture.id(), side), label),
            None => egui::Button::new(label),
        };
        if let Some(chord) = action.shortcuts().first() {
            button = button.shortcut_text(chord.label());
        }
        let enabled = self.enabled(action);
        let response = ui.add_enabled(enabled, button).on_hover_text(tip(action));
        if !enabled {
            let _ = response.on_disabled_hover_text(tip(action));
        } else if response.clicked() {
            self.perform(action, ctx);
            ui.close();
        }
    }

    /// The Window menu's list of open documents.
    fn document_list(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        if self.shell.docs().is_empty() {
            ui.add_enabled(false, egui::Button::new("(no document)"));
            return;
        }
        let current = self.shell.current_index();
        for (index, name) in self.shell.labels().into_iter().enumerate() {
            let label = format!("{} {name}", index + 1);
            if ui.selectable_label(current == Some(index), label).clicked() {
                self.shell.switch_to(index);
                ui.close();
            }
        }
    }

    /// One toolbar row.
    fn tool_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, row: &[Entry]) {
        ui.horizontal_wrapped(|ui| {
            for entry in row {
                match entry {
                    Entry::Separator => {
                        ui.separator();
                    }
                    Entry::Submenu(_) => {}
                    Entry::Command(action) => {
                        let enabled = self.enabled(*action);
                        let side = size_of(IconSize::Tool);
                        let button = match self.icon(ctx, *action, IconSize::Tool) {
                            Some(texture) => egui::Button::image((texture.id(), side)),
                            None => egui::Button::new(action.short_label()).small(),
                        };
                        let response = ui.add_enabled(enabled, button);
                        let response = response.on_hover_text(tip(*action));
                        if !enabled {
                            let _ = response.on_disabled_hover_text(tip(*action));
                        } else if response.clicked() {
                            self.perform(*action, ctx);
                        }
                    }
                }
            }
        });
    }

    /// The status bar: what the program last said, and where in the document we are.
    fn status_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            let status = self.shell.status().to_owned();
            ui.label(status);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // The zoom box and the continuous switch belong to the page view (B2);
                // they are shown greyed out so the bar does not move when it arrives.
                self.zoom_box(ui);
                let mut continuous = true;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut continuous, "Continuous scrolling"),
                );
                ui.separator();
                self.page_navigation(ui, ctx);
            });
        });
    }

    /// The zoom button of the status bar: the zoom, and a list of others to pick.
    fn zoom_box(&mut self, ui: &mut egui::Ui) {
        let has_document = self.shell.current().is_some();
        let label = format!("{:.0}%", self.shell.zoom() * 100.0);
        ui.add_enabled_ui(has_document, |ui| {
            ui.menu_button(label, |ui| {
                for percent in [25, 50, 75, 100, 125, 150, 200, 300, 400] {
                    if ui.button(format!("{percent}%")).clicked() {
                        self.shell.set_zoom(f64::from(percent) / 100.0);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Fit width").clicked() {
                    self.view.fit = Some(Fit::Width);
                    ui.close();
                }
                if ui.button("Fit page").clicked() {
                    self.view.fit = Some(Fit::Page);
                    ui.close();
                }
            });
        });
    }

    /// The page buttons and the page box of the status bar.
    fn page_navigation(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let count = self.shell.page_count();
        let page = self.shell.current().map_or(0, |open| open.page);
        // right to left: the last button is drawn first
        for action in [Action::LastPage, Action::NextPage] {
            if ui
                .add_enabled(self.enabled(action), egui::Button::new(arrow(action)))
                .on_hover_text(tip(action))
                .clicked()
            {
                self.perform(action, ctx);
            }
        }
        ui.label(format!("/ {count}"));
        // the box shows the page we are on, except while it is being typed in
        let box_id = Id::new("page-box");
        if !ui.memory(|memory| memory.has_focus(box_id)) {
            self.page_box = format!("{}", page + 1);
        }
        let field = ui.add_enabled(
            count > 0,
            egui::TextEdit::singleline(&mut self.page_box)
                .id(box_id)
                .desired_width(40.0)
                .horizontal_align(Align::Center),
        );
        if self.focus_page_box {
            field.request_focus();
            self.focus_page_box = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(GuiKey::Enter)) {
            match self.page_box.trim().parse::<usize>() {
                Ok(number) if number >= 1 && number <= count => self.shell.go_page(number - 1),
                _ => self
                    .shell
                    .say(format!("Type a page number between 1 and {count}.")),
            }
        }
        for action in [Action::PreviousPage, Action::FirstPage] {
            if ui
                .add_enabled(self.enabled(action), egui::Button::new(arrow(action)))
                .on_hover_text(tip(action))
                .clicked()
            {
                self.perform(action, ctx);
            }
        }
    }

    /// The middle of the window: what is known about the document and its page.
    fn body(&mut self, ui: &mut egui::Ui) {
        let Some(facts) = self.shell.facts() else {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.heading(WINDOW_TITLE);
                ui.label("PDF object editor.");
                ui.add_space(12.0);
                ui.label("No document is open. File > Open (Ctrl+O), or File > New (Ctrl+N).");
                if let Some(trouble) = library_error() {
                    ui.add_space(12.0);
                    ui.colored_label(Color32::from_rgb(170, 60, 60), trouble);
                }
            });
            return;
        };
        let _ = facts;
        self.view.show(ui, &mut self.shell);
    }

    /// The window that is waiting for an answer, if any.
    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        match dialog {
            Dialog::Shortcuts => {
                let mut close = false;
                egui::Modal::new(Id::new("shortcuts")).show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading("Shortcuts");
                    ui.add_space(6.0);
                    egui::Grid::new("shortcut-list")
                        .num_columns(2)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            for (keys, what) in SHORTCUT_NOTES {
                                ui.label(RichText::new(*keys).strong());
                                ui.label(*what);
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Selecting, moving and resizing objects arrive with the page view.",
                        )
                        .italics(),
                    );
                    ui.add_space(8.0);
                    close = ui.button("Close").clicked();
                });
                if close {
                    self.dialog = None;
                }
            }
            Dialog::About => {
                let mut close = false;
                egui::Modal::new(Id::new("about")).show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.heading(WINDOW_TITLE);
                    ui.label("PDF object editor.");
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.add_space(8.0);
                    ui.label(ICON_LICENSE.trim());
                    ui.add_space(8.0);
                    ui.label("Pages are drawn with PDFium (pdfium.dll, BSD-3-Clause).");
                    if let Some(trouble) = library_error() {
                        ui.colored_label(Color32::from_rgb(170, 60, 60), trouble);
                    }
                    ui.add_space(8.0);
                    close = ui.button("Close").clicked();
                });
                if close {
                    self.dialog = None;
                }
            }
            Dialog::Unsaved(target) => {
                let target = *target;
                let names = match target {
                    CloseTarget::Document(index) => self
                        .shell
                        .docs()
                        .get(index)
                        .map(|open| vec![open.document.name()])
                        .unwrap_or_default(),
                    CloseTarget::All | CloseTarget::Quit => self.shell.unsaved(),
                };
                let mut answer = None;
                egui::Modal::new(Id::new("unsaved")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.heading("Unsaved changes");
                    ui.add_space(6.0);
                    for name in &names {
                        ui.label(format!("• {name}"));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            answer = Some(Answer::Save);
                        }
                        if ui.button("Don't save").clicked() {
                            answer = Some(Answer::Discard);
                        }
                        if ui.button("Cancel").clicked() {
                            answer = Some(Answer::Cancel);
                        }
                    });
                });
                if let Some(answer) = answer {
                    self.answer_unsaved(target, answer, ctx);
                }
            }
        }
    }

    /// What the unsaved-changes question was answered with.
    fn answer_unsaved(&mut self, target: CloseTarget, answer: Answer, ctx: &egui::Context) {
        self.dialog = None;
        match answer {
            Answer::Cancel => {}
            Answer::Save => {
                let indices: Vec<usize> = match target {
                    CloseTarget::Document(index) => vec![index],
                    CloseTarget::All | CloseTarget::Quit => (0..self.shell.docs().len())
                        .filter(|index| self.shell.docs()[*index].document.dirty())
                        .collect(),
                };
                for index in indices {
                    self.shell.switch_to(index);
                    let outcome = self.save_outcome(false);
                    let failed = outcome.is_err();
                    self.shell.report(outcome);
                    if failed || self.shell.docs()[index].document.dirty() {
                        return; // the save was cancelled or failed: nothing is closed
                    }
                }
                self.finish_close(target, ctx);
            }
            Answer::Discard => self.finish_close(target, ctx),
        }
    }

    /// Close what the question was about, now that it is answered.
    fn finish_close(&mut self, target: CloseTarget, ctx: &egui::Context) {
        match target {
            CloseTarget::Document(index) => self.shell.close(index),
            CloseTarget::All => self.shell.close_all(),
            CloseTarget::Quit => {
                self.shell.close_all();
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Carry out the command whose keys were pressed, if any.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        for action in Action::all() {
            if !self.enabled(action) {
                continue;
            }
            let selecting = matches!(
                action,
                Action::SelectAll | Action::NextObject | Action::PreviousObject | Action::Deselect
            );
            if selecting && ctx.wants_keyboard_input() {
                continue;
            }
            for chord in action.shortcuts() {
                let pressed = ctx.input_mut(|input| {
                    input.consume_shortcut(&egui::KeyboardShortcut::new(
                        modifiers(*chord),
                        gui_key(chord.key),
                    ))
                });
                if pressed {
                    self.perform(action, ctx);
                    return;
                }
            }
        }
    }

    /// Give the window the title of the document being shown.
    fn retitle(&mut self, ctx: &egui::Context) {
        let title = self.shell.title();
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

/// An icon's side as an `egui` size.
fn size_of(size: IconSize) -> egui::Vec2 {
    egui::Vec2::splat(size.pixels() as f32)
}

/// An answer to the unsaved-changes question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// Save, then close.
    Save,
    /// Close and lose the changes.
    Discard,
    /// Close nothing.
    Cancel,
}

impl eframe::App for PdfTouch {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shortcuts(ctx);

        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menu_bar(ui, ctx));
        egui::TopBottomPanel::top("toolbars").show(ctx, |ui| {
            self.tool_row(ui, ctx, STANDARD_BAR);
            ui.separator();
            self.tool_row(ui, ctx, EDIT_BAR);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_bar(ui, ctx));
        egui::CentralPanel::default().show(ctx, |ui| self.body(ui));

        self.dialogs(ctx);
        self.retitle(ctx);

        if ctx.input(|input| input.viewport().close_requested()) && !self.allow_close {
            if self.shell.unsaved().is_empty() {
                self.allow_close = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved(CloseTarget::Quit));
            }
        }
    }
}

/// The tooltip of a command: what it does, or which stage brings it.
fn tip(action: Action) -> String {
    match action.availability() {
        Availability::Ready => action.tip(),
        Availability::Stage(stage) => format!(
            "{} — comes with stage {} ({})",
            action.tip(),
            stage.name(),
            stage.what()
        ),
    }
}

/// The arrow a page button is drawn with until the icons are there.
fn arrow(action: Action) -> &'static str {
    match action {
        Action::FirstPage => "|<",
        Action::PreviousPage => "<",
        Action::NextPage => ">",
        Action::LastPage => ">|",
        _ => "",
    }
}

/// A chord's modifiers, as `egui` holds them.
fn modifiers(chord: Chord) -> Modifiers {
    Modifiers {
        alt: chord.alt,
        ctrl: chord.ctrl,
        shift: chord.shift,
        mac_cmd: false,
        command: false,
    }
}

/// A key of [`crate::action::Key`], as `egui` holds it.
fn gui_key(key: Key) -> GuiKey {
    match key {
        Key::A => GuiKey::A,
        Key::C => GuiKey::C,
        Key::D => GuiKey::D,
        Key::E => GuiKey::E,
        Key::G => GuiKey::G,
        Key::I => GuiKey::I,
        Key::L => GuiKey::L,
        Key::M => GuiKey::M,
        Key::N => GuiKey::N,
        Key::O => GuiKey::O,
        Key::P => GuiKey::P,
        Key::Q => GuiKey::Q,
        Key::R => GuiKey::R,
        Key::S => GuiKey::S,
        Key::T => GuiKey::T,
        Key::V => GuiKey::V,
        Key::W => GuiKey::W,
        Key::X => GuiKey::X,
        Key::Y => GuiKey::Y,
        Key::Z => GuiKey::Z,
        Key::Num0 => GuiKey::Num0,
        Key::Num1 => GuiKey::Num1,
        Key::Num2 => GuiKey::Num2,
        Key::Plus => GuiKey::Plus,
        Key::Minus => GuiKey::Minus,
        Key::Delete => GuiKey::Delete,
        Key::Home => GuiKey::Home,
        Key::End => GuiKey::End,
        Key::PageUp => GuiKey::PageUp,
        Key::PageDown => GuiKey::PageDown,
        Key::Tab => GuiKey::Tab,
        Key::Escape => GuiKey::Escape,
        Key::F1 => GuiKey::F1,
        Key::F3 => GuiKey::F3,
        Key::F4 => GuiKey::F4,
        Key::F11 => GuiKey::F11,
    }
}
