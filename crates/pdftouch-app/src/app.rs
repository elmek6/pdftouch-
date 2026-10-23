//! The `egui` half: it draws the menus, carries out the commands and shows the state.
//!
//! `egui` is known here, in [`crate::theme`] and in [`crate::pageview`]. What a command is
//! called, what it does to the open documents and whether its code is here at all are decided in
//! [`crate::action`], [`crate::menu`] and [`crate::shell`], which are tested without a
//! window.

use std::collections::HashMap;
use std::path::PathBuf;

use eframe::egui::{
    self, Align, Color32, Id, Key as GuiKey, Layout, Margin, Modifiers, RichText, Sense, Stroke,
    StrokeKind, vec2,
};
use pdftouch_core::editor::Rgb;

use crate::action::{Action, Availability, Chord, Key};
use crate::colour;
use crate::controller::{
    AddTextAnswer, Answer, CloseTarget, Controller, Dialog, Effect, ICON_LICENSE, SHORTCUT_NOTES,
};
use crate::icons::{self, IconSize};
use crate::menu::{CONTEXT_MENU, EDIT_BAR, Entry, Menu, STANDARD_BAR, Submenu, VIEW_BAR};
use crate::pagedialog::PageKind;
use crate::pageview::{Fit, PageView};
use crate::panels::{Properties, Thumbnails};
use crate::password::Step as PasswordStep;
use crate::printdialog::Ended;
use crate::render::library_error;
use crate::shell::{Mode, Prop, TEXT_SIZES, Tool};
use crate::shellreg;
use crate::store::Store;
use crate::tabs::{self, TabsLayout};
use crate::theme;
use crate::thumbs;

pub use crate::controller::WINDOW_TITLE;

/// What one tab is drawn from.
struct TabCell<'a> {
    /// The document's place in the list.
    index: usize,
    /// How wide the tab is.
    width: f32,
    /// Whether it is the document being shown.
    current: bool,
    /// The document's name.
    name: &'a str,
    /// Whether it has unsaved changes.
    dirty: bool,
    /// The small icon before the name.
    icon: Option<&'a egui::TextureHandle>,
    /// Whether the tab is to be scrolled into view.
    scroll_to: bool,
}

/// One of the buttons of the title bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    /// Shrink the window to the task bar.
    Minimize,
    /// Fill the screen, or give the old size back.
    Maximize,
    /// Close the window.
    Close,
}

/// The height of the title bar, which the tabs sit in when they are on top.
const TITLE_HEIGHT: f32 = 30.0;
/// The width of each of the title bar's buttons.
const CONTROL_WIDTH: f32 = 46.0;
/// The least room the row of tabs is given, however narrow the window.
const TAB_ROOM_LEAST: f32 = 96.0;

/// What a click on a tab asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabAct {
    /// Show this document.
    Switch(usize),
    /// Close this document.
    Close(usize),
}

/// The window.
pub struct PdfTouch {
    /// The state and the commands, which no window library is known to.
    ctl: Controller,
    /// What is typed in the page box of the status bar.
    page_box: String,
    /// Whether a paste chord was down in the last frame, so a held key pastes once.
    paste_was_down: bool,
    /// The page on screen.
    view: PageView,
    /// The icon textures made so far; `None` for a command that has no icon file. Made for
    /// the theme in `theme`, so they are thrown away when it changes.
    icons: HashMap<(Action, IconSize), Option<egui::TextureHandle>>,
    /// A clear square the size of a menu icon, so menu lines without an icon line up.
    blank: Option<egui::TextureHandle>,
    /// The page thumbnails on the left.
    thumbs: Thumbnails,
    /// The property list beside them.
    props: Properties,
    /// What is typed in the search box of the toolbar.
    find_text: String,
    /// Whether the search box holds a regular expression.
    find_regex: bool,
    /// The document whose tab was current in the last frame, so a tab that is switched to
    /// from elsewhere is scrolled into view.
    last_tab: Option<usize>,
}

impl PdfTouch {
    /// A window with nothing open yet.
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>) -> Self {
        let mut ctl = Controller::new(Store::open());
        ctl.theme.apply(&cc.egui_ctx);
        ctl.open_files(files);
        Self {
            ctl,
            page_box: String::new(),
            paste_was_down: false,
            view: PageView::new(),
            icons: HashMap::new(),
            blank: None,
            thumbs: Thumbnails::new(),
            props: Properties::new(),
            find_text: String::new(),
            find_regex: false,
            last_tab: None,
        }
    }

    /// Carry out a command, and what it asked of the window.
    fn perform(&mut self, action: Action, ctx: &egui::Context) {
        self.ctl.perform(action);
        self.carry_out(ctx);
    }

    /// What the commands asked of the window itself.
    fn carry_out(&mut self, ctx: &egui::Context) {
        for effect in self.ctl.take_effects() {
            match effect {
                Effect::Fit(fit) => self.view.fit = Some(fit),
                Effect::CancelPointer => self.view.cancel(),
                Effect::ToggleFullScreen => {
                    let full = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
                }
                Effect::CloseWindow => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Effect::ThemeChanged => {
                    self.ctl.theme.apply(ctx);
                    self.icons.clear();
                }
            }
        }
    }

    /// The clear stand-in for a missing menu icon.
    fn blank_icon(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        self.blank
            .get_or_insert_with(|| {
                let side = IconSize::Menu.pixels() as usize;
                let image = egui::ColorImage::filled([side, side], Color32::TRANSPARENT);
                ctx.load_texture("icon-blank", image, egui::TextureOptions::NEAREST)
            })
            .clone()
    }

    /// The texture of a command's icon, made on first use.
    fn icon(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        size: IconSize,
    ) -> Option<egui::TextureHandle> {
        let lift = self.ctl.theme.colors.icon_lift;
        self.icons
            .entry((action, size))
            .or_insert_with(|| {
                let pixels = icons::load(action.icon()?, size)?.lifted(lift);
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

    /// The page window that is open, drawn; it is dropped once it has been answered.
    fn page_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Page(mut dialog)) = self.ctl.dialog.take() else {
            return;
        };
        if dialog.show(ctx, &mut self.ctl.shell) {
            self.ctl.dialog = Some(Dialog::Page(dialog));
        }
    }

    /// The password window that is open, drawn.
    fn password_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Password(mut dialog)) = self.ctl.dialog.take() else {
            return;
        };
        match dialog.show(ctx, &mut self.ctl.shell) {
            PasswordStep::Asking => self.ctl.dialog = Some(Dialog::Password(dialog)),
            PasswordStep::Done => {}
            PasswordStep::Unlocked(path, source) => {
                self.ctl.open_page_dialog(PageKind::Import(path, source))
            }
        }
    }

    // ------------------------------------------------------------------ drawing

    /// The menu bar, with the open documents listed to its right.
    ///
    /// Like a desktop menu bar: once one menu is open, resting the pointer on another
    /// title opens that one instead. A click elsewhere or Esc closes it (`egui` does that).
    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut titles: Vec<(Id, bool)> = Vec::new();
        let bar = egui::MenuBar::new()
            .style(self.ctl.theme.bar_style())
            .config(egui::containers::menu::MenuConfig::new().style(self.ctl.theme.popup_style()));
        bar.ui(ui, |ui| {
            for menu in Menu::ALL {
                let popup = ui.next_auto_id().with("popup");
                let open = egui::Popup::is_id_open(ctx, popup);
                // the title of the open menu stays pressed, as in Windows
                let (inactive, hovered) = (
                    ui.style().visuals.widgets.inactive,
                    ui.style().visuals.widgets.hovered,
                );
                if open {
                    let pressed = ui.style().visuals.widgets.open;
                    ui.style_mut().visuals.widgets.inactive = pressed;
                    ui.style_mut().visuals.widgets.hovered = pressed;
                }
                let title = ui.menu_button(menu.label(), |ui| {
                    self.menu_entries(ui, ctx, menu.entries());
                    if menu == Menu::Window {
                        self.document_list(ui);
                    }
                });
                ui.style_mut().visuals.widgets.inactive = inactive;
                ui.style_mut().visuals.widgets.hovered = hovered;
                titles.push((
                    egui::Popup::default_response_id(&title.response),
                    title.response.contains_pointer(),
                ));
            }
        });
        let one_is_open = titles
            .iter()
            .any(|(id, _)| egui::Popup::is_id_open(ctx, *id));
        if one_is_open
            && let Some((id, _)) = titles
                .iter()
                .find(|(id, hovered)| *hovered && !egui::Popup::is_id_open(ctx, *id))
        {
            egui::Popup::open_id(ctx, *id);
            ctx.request_repaint();
        }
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
                        if *submenu == Submenu::Recent {
                            self.recent_list(ui, ctx);
                        }
                        self.menu_entries(ui, ctx, submenu.entries());
                    });
                }
                Entry::Command(action) => self.menu_command(ui, ctx, *action),
            }
        }
    }

    /// The recent files, newest first, each a line that opens it.
    fn recent_list(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let recent = self.ctl.shell.recent();
        if recent.is_empty() {
            ui.add_enabled(false, egui::Button::new("(empty)"));
        }
        for (slot, path) in recent.iter().enumerate() {
            let name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let response = ui
                .button(format!("{} {name}", slot + 1))
                .on_hover_text(path.display().to_string());
            if response.clicked() {
                self.perform(Action::OpenRecent(slot), ctx);
                ui.close();
            }
        }
        ui.separator();
    }

    /// The Print window; its answer starts the job or closes it.
    fn print_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Print(mut dialog)) = self.ctl.dialog.take() else {
            return;
        };
        let error = theme::paint(self.ctl.theme.colors.error);
        match dialog.show(ctx, &mut self.ctl.shell, error) {
            Ended::Open => self.ctl.dialog = Some(Dialog::Print(dialog)),
            Ended::Cancelled => {}
            Ended::Saved => self.ctl.shell.say("The print settings were saved."),
            Ended::Print(request) => self.ctl.start_print(*request),
        }
    }

    /// A job under way: one sheet each frame, with a window that can stop it.
    fn print_progress(&mut self, ctx: &egui::Context) {
        let Some((_, done, total)) = &self.ctl.printing else {
            return;
        };
        let (done, total) = (*done, *total);
        let mut cancel = false;
        egui::Modal::new(Id::new("printing")).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.heading("Printing");
            ui.add_space(6.0);
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .text(format!("Sheet {} of {total}", (done + 1).min(total))),
            );
            ui.add_space(6.0);
            cancel = ui.button("Cancel").clicked();
        });
        if cancel {
            self.ctl.cancel_print();
        } else if self.ctl.step_print() {
            ctx.request_repaint();
        }
    }

    /// The Settings window; OK writes the registry when the box was changed.
    fn settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Settings(mut state)) = self.ctl.dialog.take() else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        let modal = egui::Modal::new(Id::new("settings")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("Settings");
            ui.add_space(6.0);
            ui.group(|ui| {
                ui.label(RichText::new("Windows").strong());
                ui.checkbox(
                    &mut state.explorer,
                    format!(
                        "Add \"{}\" to the right-click menu for PDF files",
                        shellreg::LABEL
                    ),
                );
            });
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.label(RichText::new("PDF viewer").strong());
                ui.checkbox(
                    &mut state.viewer,
                    "List PDF Touch+ among the programs that can open PDF files",
                );
                ui.label(
                    "Windows lets only you choose the default program. After OK, pick \
                     PDF Touch+ for .pdf in Default apps:",
                );
                if ui.button("Open Windows Default apps").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/c", "start", "", shellreg::DEFAULT_APPS_PAGE])
                        .spawn();
                }
            });
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.label(RichText::new("Open documents").strong());
                ui.label("Where the tabs of the open documents sit:");
                ui.horizontal(|ui| {
                    for layout in TabsLayout::ALL {
                        ui.radio_value(&mut state.tabs, layout, layout.label());
                    }
                });
            });
            if let Some(error) = &state.error {
                ui.colored_label(theme::paint(self.ctl.theme.colors.error), error);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ok = ui.button("OK").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        cancel |= modal.should_close();
        self.ctl.answer_settings(state, ok, cancel);
    }

    /// One command in a menu: greyed out when its stage is still to come.
    fn menu_command(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, action: Action) {
        // a switch shows a tick when it is on; the other lines keep the same indent
        let on = match action {
            Action::Filter(kind) => Some(!self.ctl.shell.hidden().contains(&kind)),
            Action::Theme(kind) => Some(self.ctl.theme.kind == kind),
            Action::PropertyList => Some(self.ctl.show_props),
            Action::PageThumbnails => Some(self.ctl.show_thumbs),
            Action::EditMode => Some(self.ctl.shell.mode() == Mode::Edit),
            _ => None,
        };
        let label = match on {
            Some(true) => format!("✔ {}", action.label()),
            Some(false) => format!("    {}", action.label()),
            None => action.label(),
        };
        let side = size_of(IconSize::Menu);
        let texture = match self.icon(ctx, action, IconSize::Menu) {
            Some(texture) => texture,
            None => self.blank_icon(ctx),
        };
        let mut button = egui::Button::image_and_text((texture.id(), side), label);
        if let Some(chord) = action.shortcuts().first() {
            button = button.shortcut_text(chord.label());
        }
        let enabled = self.ctl.enabled(action);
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
        if self.ctl.shell.docs().is_empty() {
            ui.add_enabled(false, egui::Button::new("(no document)"));
            return;
        }
        let current = self.ctl.shell.current_index();
        for (index, name) in self.ctl.shell.labels().into_iter().enumerate() {
            let label = format!("{} {name}", index + 1);
            if ui.selectable_label(current == Some(index), label).clicked() {
                self.ctl.shell.switch_to(index);
                ui.close();
            }
        }
    }

    /// One toolbar row: flat icons that light up under the mouse, as in the Python version.
    /// `with_find` ends the row with the search box.
    fn tool_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, row: &[Entry], with_find: bool) {
        let metrics = self.ctl.theme.metrics;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(metrics.tool_gap, metrics.tool_gap);
            for entry in row {
                match entry {
                    Entry::Separator => self.tool_separator(ui),
                    Entry::Submenu(_) => {}
                    Entry::Command(action) => {
                        if self.tool_button(ui, ctx, *action) {
                            self.perform(*action, ctx);
                        }
                    }
                }
            }
            if with_find {
                self.tool_separator(ui);
                self.find_box(ui, ctx);
            }
        });
    }

    /// The search box of the toolbar: Enter searches, then steps to the next hit
    /// (Shift+Enter: the previous one).
    fn find_box(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let has_document = self.ctl.shell.current().is_some();
        ui.label("Find:");
        let field = ui.add_enabled(
            has_document,
            egui::TextEdit::singleline(&mut self.find_text)
                .id(Id::new("find-box"))
                .hint_text("Search text")
                .desired_width(170.0),
        );
        if self.ctl.focus_find {
            field.request_focus();
            self.ctl.focus_find = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(GuiKey::Enter)) {
            let backwards = ui.input(|input| input.modifiers.shift);
            let same = self.find_text.trim() == self.ctl.shell.find_query()
                && self.find_regex == self.ctl.shell.find_is_regex()
                && self.ctl.shell.find_progress().is_some();
            if same {
                self.ctl.shell.find_step(if backwards { -1 } else { 1 });
            } else {
                let text = self.find_text.clone();
                self.ctl.shell.find(&text, self.find_regex);
            }
            field.request_focus();
        }
        ui.add_enabled(
            has_document,
            egui::Checkbox::new(&mut self.find_regex, "Regex"),
        )
        .on_hover_text("Treat the text as a regular expression (letter case is ignored)");
        for (action, glyph) in [(Action::FindPrevious, "<"), (Action::FindNext, ">")] {
            if ui
                .add_enabled(self.ctl.enabled(action), egui::Button::new(glyph))
                .on_hover_text(tip(action))
                .clicked()
            {
                self.perform(action, ctx);
            }
        }
        if let Some((at, total)) = self.ctl.shell.find_progress() {
            ui.label(format!("{at} / {total}"));
        }
    }

    /// The strip of open documents: a row of tabs or a list, as Settings says.
    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let current = self.ctl.shell.current_index();
        let scroll_to = current != self.last_tab;
        self.last_tab = current;
        // a PDF and a picture each have their own small icon in front of the name
        let pdf_icon = self.icon(&ctx, Action::ImportPages, IconSize::Menu);
        let picture_icon = self.icon(&ctx, Action::AddImageFile, IconSize::Menu);
        let tabs: Vec<(String, bool, Option<egui::TextureHandle>)> = self
            .ctl
            .shell
            .docs()
            .iter()
            .map(|open| {
                let icon = if open.image.is_some() {
                    picture_icon.clone()
                } else {
                    pdf_icon.clone()
                };
                (open.name(), open.document.dirty(), icon)
            })
            .collect();
        let mut act = None;
        match self.ctl.tabs_layout {
            TabsLayout::Horizontal => {
                let width = tabs::tab_width(ui.available_width(), tabs.len());
                egui::ScrollArea::horizontal()
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 1.0;
                            for (index, (name, dirty, icon)) in tabs.iter().enumerate() {
                                let cell = TabCell {
                                    index,
                                    width,
                                    current: current == Some(index),
                                    name,
                                    dirty: *dirty,
                                    icon: icon.as_ref(),
                                    scroll_to,
                                };
                                act = self.tab_cell(ui, &cell).or(act);
                            }
                        });
                    });
            }
            TabsLayout::Vertical => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let width = ui.available_width();
                        for (index, (name, dirty, icon)) in tabs.iter().enumerate() {
                            let cell = TabCell {
                                index,
                                width,
                                current: current == Some(index),
                                name,
                                dirty: *dirty,
                                icon: icon.as_ref(),
                                scroll_to,
                            };
                            act = self.tab_cell(ui, &cell).or(act);
                        }
                    });
            }
        }
        match act {
            Some(TabAct::Switch(index)) => self.ctl.shell.switch_to(index),
            Some(TabAct::Close(index)) => self.close_tab(index),
            None => {}
        }
    }

    /// One tab: an icon, the document's name (a dot in front while it is unsaved) and a
    /// close button. A click switches to it, the close button or a middle click closes it.
    /// In the list the rows are taller and the close button shows only where the mouse is.
    fn tab_cell(&self, ui: &mut egui::Ui, cell: &TabCell<'_>) -> Option<TabAct> {
        let colors = self.ctl.theme.colors;
        let metrics = self.ctl.theme.metrics;
        let vertical = self.ctl.tabs_layout == TabsLayout::Vertical;
        let height = if vertical { 34.0 } else { TITLE_HEIGHT - 2.0 };
        let (rect, response) = ui.allocate_exact_size(vec2(cell.width, height), Sense::click());
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            vec2(16.0, 16.0),
        );
        let close = ui.interact(
            close_rect,
            Id::new(("tab-close", cell.index)),
            Sense::click(),
        );
        if cell.current && cell.scroll_to {
            response.scroll_to_me(None);
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let round = egui::CornerRadius::same(metrics.corner);
            if cell.current {
                let fill = if vertical {
                    colors.selected
                } else {
                    colors.input
                };
                painter.rect_filled(rect, round, theme::paint(fill));
                let accent = if vertical {
                    egui::Rect::from_min_size(rect.left_top(), vec2(3.0, rect.height()))
                } else {
                    egui::Rect::from_min_size(rect.left_top(), vec2(rect.width(), 2.0))
                };
                painter.rect_filled(
                    accent,
                    egui::CornerRadius::ZERO,
                    theme::paint(colors.accent),
                );
            } else if response.hovered() {
                painter.rect_filled(rect, round, theme::paint(colors.hover));
            }
            let mut left = rect.left() + if vertical { 12.0 } else { 8.0 };
            if let Some(icon) = cell.icon {
                let side = size_of(IconSize::Menu);
                let at = egui::Rect::from_min_size(
                    egui::pos2(left, rect.center().y - side.y / 2.0),
                    side,
                );
                painter.image(
                    icon.id(),
                    at,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                left += side.x + 8.0;
            }
            let room = (cell.width - (left - rect.left()) - 24.0).max(28.0);
            let text = tabs::shortened(cell.name, (room / 7.0) as usize);
            let text = if cell.dirty {
                format!("● {text}")
            } else {
                text
            };
            painter.text(
                egui::pos2(left, rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(metrics.body),
                theme::paint(colors.text),
            );
            if !vertical || response.hovered() || cell.current {
                if close.hovered() {
                    painter.rect_filled(
                        close_rect,
                        egui::CornerRadius::same(metrics.corner),
                        theme::paint(colors.pressed),
                    );
                }
                painter.text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    egui::FontId::proportional(metrics.body + 2.0),
                    theme::paint(colors.text),
                );
            }
        }
        let response = response.on_hover_text(cell.name);
        if close.clicked() || response.clicked_by(egui::PointerButton::Middle) {
            Some(TabAct::Close(cell.index))
        } else if response.clicked() {
            Some(TabAct::Switch(cell.index))
        } else {
            None
        }
    }

    /// The title bar the window draws itself (the system's is switched off): the program's
    /// name, the tabs when they sit on top, room to drag the window by, and the buttons.
    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let colors = self.ctl.theme.colors;
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        let controls = 3.0 * CONTROL_WIDTH;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(8.0);
            ui.add_sized(
                vec2(84.0, TITLE_HEIGHT),
                egui::Label::new(
                    RichText::new(WINDOW_TITLE)
                        .size(self.ctl.theme.metrics.body)
                        .color(theme::paint(colors.text)),
                )
                .selectable(false),
            );
            if !self.ctl.shell.docs().is_empty() && self.ctl.tabs_layout == TabsLayout::Horizontal {
                let room = (ui.available_width() - controls - 24.0).max(TAB_ROOM_LEAST);
                ui.allocate_ui(vec2(room, TITLE_HEIGHT), |ui| self.tab_strip(ui));
            }
            let free = (ui.available_width() - controls).max(0.0);
            let (rect, grip) =
                ui.allocate_exact_size(vec2(free, TITLE_HEIGHT), Sense::click_and_drag());
            let _ = rect;
            if grip.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if grip.double_clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            for control in [Control::Minimize, Control::Maximize, Control::Close] {
                if self.control_button(ui, control, maximized).clicked() {
                    match control {
                        Control::Minimize => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        Control::Maximize => {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        Control::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    }
                }
            }
        });
    }

    /// One of the three buttons at the right end of the title bar, drawn with lines so no
    /// font has to carry the symbols.
    fn control_button(
        &self,
        ui: &mut egui::Ui,
        control: Control,
        maximized: bool,
    ) -> egui::Response {
        let colors = self.ctl.theme.colors;
        let (rect, response) =
            ui.allocate_exact_size(vec2(CONTROL_WIDTH, TITLE_HEIGHT), Sense::click());
        let closing = control == Control::Close;
        if response.hovered() {
            let fill = if closing {
                Color32::from_rgb(232, 17, 35)
            } else {
                theme::paint(colors.hover)
            };
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::ZERO, fill);
        }
        let ink = if closing && response.hovered() {
            Color32::WHITE
        } else {
            theme::paint(colors.text)
        };
        let stroke = Stroke::new(1.0_f32, ink);
        let center = rect.center().round();
        let painter = ui.painter();
        match control {
            Control::Minimize => {
                painter.hline(center.x - 5.0..=center.x + 5.0, center.y + 0.5, stroke);
            }
            Control::Maximize if maximized => {
                let back = egui::Rect::from_min_size(
                    egui::pos2(center.x - 3.0, center.y - 5.5),
                    vec2(8.0, 8.0),
                );
                let front = egui::Rect::from_min_size(
                    egui::pos2(center.x - 5.5, center.y - 3.0),
                    vec2(8.0, 8.0),
                );
                painter.rect_stroke(back, egui::CornerRadius::ZERO, stroke, StrokeKind::Middle);
                painter.rect_filled(front, egui::CornerRadius::ZERO, theme::paint(colors.window));
                painter.rect_stroke(front, egui::CornerRadius::ZERO, stroke, StrokeKind::Middle);
            }
            Control::Maximize => {
                let square = egui::Rect::from_center_size(center, vec2(10.0, 10.0));
                painter.rect_stroke(square, egui::CornerRadius::ZERO, stroke, StrokeKind::Middle);
            }
            Control::Close => {
                painter.line_segment(
                    [
                        egui::pos2(center.x - 5.0, center.y - 5.0),
                        egui::pos2(center.x + 5.0, center.y + 5.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        egui::pos2(center.x + 5.0, center.y - 5.0),
                        egui::pos2(center.x - 5.0, center.y + 5.0),
                    ],
                    stroke,
                );
            }
        }
        response
    }

    /// Close one document from its tab, asking first when it has unsaved changes.
    fn close_tab(&mut self, index: usize) {
        match self.ctl.shell.docs().get(index) {
            Some(open) if open.document.dirty() => {
                self.ctl.dialog = Some(Dialog::Unsaved(CloseTarget::Document(index)));
            }
            Some(_) => self.ctl.shell.close(index),
            None => {}
        }
    }

    /// The thin line between two groups of toolbar buttons.
    fn tool_separator(&self, ui: &mut egui::Ui) {
        let (metrics, colors) = (self.ctl.theme.metrics, self.ctl.theme.colors);
        let height = size_of(IconSize::Tool).y + 2.0 * metrics.tool_pad;
        let (rect, _) =
            ui.allocate_exact_size(vec2(metrics.tool_separator, height), Sense::hover());
        let x = rect.center().x.round() + 0.5;
        ui.painter().vline(
            x,
            (rect.top() + 3.0)..=(rect.bottom() - 3.0),
            Stroke::new(1.0_f32, theme::paint(colors.separator)),
        );
    }

    /// One flat toolbar button; whether it was clicked. There is no frame until the mouse
    /// is over it, and a command that cannot be used shows a faded icon and no highlight.
    fn tool_button(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, action: Action) -> bool {
        let (metrics, colors) = (self.ctl.theme.metrics, self.ctl.theme.colors);
        let enabled = self.ctl.enabled(action);
        let icon = self.icon(ctx, action, IconSize::Tool);
        let pad = metrics.tool_pad;
        let text_color = theme::paint(if enabled {
            colors.text
        } else {
            colors.text_disabled
        });
        let galley = icon.is_none().then(|| {
            ui.painter().layout_no_wrap(
                action.short_label(),
                egui::FontId::proportional(metrics.body),
                text_color,
            )
        });
        let content = match &galley {
            Some(galley) => galley.size(),
            None => size_of(IconSize::Tool),
        };
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(content + vec2(2.0 * pad, 2.0 * pad), sense);
        if ui.is_rect_visible(rect) {
            let down = enabled && response.is_pointer_button_down_on();
            let active = (self.ctl.shell.tool() != Tool::Select
                && self.ctl.shell.tool().action() == action)
                || (action == Action::PropertyList && self.ctl.show_props)
                || (action == Action::PageThumbnails && self.ctl.show_thumbs);
            if action == Action::EditMode {
                // the mode button wears the mode's colour: green for reading, amber for editing
                let base = match self.ctl.shell.mode() {
                    Mode::View => Color32::from_rgb(76, 175, 80),
                    Mode::Edit => Color32::from_rgb(255, 179, 0),
                };
                let fill = if down {
                    base.gamma_multiply(0.75)
                } else if response.hovered() {
                    base.gamma_multiply(0.9)
                } else {
                    base
                };
                ui.painter().rect(
                    rect,
                    egui::CornerRadius::same(metrics.corner),
                    fill,
                    Stroke::new(1.0_f32, base.gamma_multiply(0.6)),
                    StrokeKind::Inside,
                );
            } else if enabled && (response.hovered() || down || active) {
                let fill = if down || active {
                    colors.pressed
                } else {
                    colors.hover
                };
                ui.painter().rect(
                    rect,
                    egui::CornerRadius::same(metrics.corner),
                    theme::paint(fill),
                    Stroke::new(1.0_f32, theme::paint(colors.hover_edge)),
                    StrokeKind::Inside,
                );
            }
            let at = egui::Rect::from_center_size(rect.center(), content)
                .min
                .round();
            match (icon, galley) {
                (_, Some(galley)) => {
                    ui.painter().galley(at, galley, text_color);
                }
                (Some(texture), None) => {
                    let tint = if enabled {
                        Color32::WHITE
                    } else {
                        Color32::from_white_alpha(metrics.disabled_icon_alpha)
                    };
                    ui.painter().image(
                        texture.id(),
                        egui::Rect::from_min_size(at, content),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        tint,
                    );
                }
                (None, None) => {}
            }
        }
        let response = response.on_hover_text(tip(action));
        enabled && response.clicked()
    }

    /// The status bar: what the program last said, and where in the document we are.
    fn status_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            let status = self.ctl.shell.status().to_owned();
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
        let has_document = self.ctl.shell.current().is_some();
        let label = format!("{:.0}%", self.ctl.shell.zoom() * 100.0);
        ui.add_enabled_ui(has_document, |ui| {
            ui.menu_button(label, |ui| {
                for percent in [25, 50, 75, 100, 125, 150, 200, 300, 400] {
                    if ui.button(format!("{percent}%")).clicked() {
                        self.ctl.shell.set_zoom(f64::from(percent) / 100.0);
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
        let count = self.ctl.shell.page_count();
        let page = self.ctl.shell.current().map_or(0, |open| open.page);
        // right to left: the last button is drawn first
        for action in [Action::LastPage, Action::NextPage] {
            if ui
                .add_enabled(self.ctl.enabled(action), egui::Button::new(arrow(action)))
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
        if self.ctl.focus_page_box {
            field.request_focus();
            self.ctl.focus_page_box = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(GuiKey::Enter)) {
            match self.page_box.trim().parse::<usize>() {
                Ok(number) if number >= 1 && number <= count => self.ctl.shell.go_page(number - 1),
                _ => self
                    .ctl
                    .shell
                    .say(format!("Type a page number between 1 and {count}.")),
            }
        }
        for action in [Action::PreviousPage, Action::FirstPage] {
            if ui
                .add_enabled(self.ctl.enabled(action), egui::Button::new(arrow(action)))
                .on_hover_text(tip(action))
                .clicked()
            {
                self.perform(action, ctx);
            }
        }
    }

    /// The middle of the window: what is known about the document and its page.
    fn body(&mut self, ui: &mut egui::Ui) {
        let Some(facts) = self.ctl.shell.facts() else {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.heading(WINDOW_TITLE);
                ui.label("PDF object editor.");
                ui.add_space(12.0);
                ui.label("No document is open. File > Open (Ctrl+O), or File > New (Ctrl+N).");
                if let Some(trouble) = library_error() {
                    ui.add_space(12.0);
                    ui.colored_label(theme::paint(self.ctl.theme.colors.error), trouble);
                }
            });
            return;
        };
        let _ = facts;
        let ctx = ui.ctx().clone();
        if let Some(page) = self.view.show(ui, &mut self.ctl.shell) {
            page.context_menu(|ui| self.menu_entries(ui, &ctx, CONTEXT_MENU));
        }
    }

    /// The property list left of the page and the thumbnails right of it, while a document
    /// is open.
    fn side_panels(&mut self, ctx: &egui::Context) {
        if self.ctl.shell.current().is_none() {
            return;
        }
        let colors = self.ctl.theme.colors;
        let frame = egui::Frame::new()
            .fill(theme::paint(colors.window))
            .inner_margin(Margin::same(2));
        if self.ctl.show_thumbs {
            let width = thumbs::SIZE as f32 + 2.0 * thumbs::CELL_PAD + 12.0;
            egui::SidePanel::right("thumbnails")
                .frame(frame)
                .resizable(true)
                .default_width(width)
                .width_range(width..=width * 2.5)
                .show(ctx, |ui| self.thumbs.show(ui, &mut self.ctl.shell, &colors));
        }
        if self.ctl.show_props && self.ctl.shell.mode() == Mode::Edit {
            let asked = egui::SidePanel::left("properties")
                .frame(frame)
                .resizable(true)
                .default_width(280.0)
                .width_range(180.0..=640.0)
                .show(ctx, |ui| self.props.show(ui, &mut self.ctl.shell, &colors))
                .inner;
            match asked {
                Some(Prop::Fill) => self.perform(Action::FillColor, ctx),
                Some(Prop::Stroke) => self.perform(Action::StrokeColor, ctx),
                _ => {}
            }
        }
    }

    /// The window that is waiting for an answer, if any.
    fn dialogs(&mut self, ctx: &egui::Context) {
        self.ctl.open_wanted_dialogs();
        if self.ctl.printing.is_some() {
            return self.print_progress(ctx);
        }
        match self.ctl.dialog {
            Some(Dialog::Password(_)) => return self.password_dialog(ctx),
            Some(Dialog::Print(_)) => return self.print_dialog(ctx),
            Some(Dialog::AddText(_)) => return self.add_text_dialog(ctx),
            Some(Dialog::EditObject(_)) => return self.edit_object_dialog(ctx),
            Some(Dialog::Color(_)) => return self.color_dialog(ctx),
            Some(Dialog::Page(_)) => return self.page_dialog(ctx),
            Some(Dialog::Settings(_)) => return self.settings_dialog(ctx),
            _ => {}
        }
        let Some(dialog) = &self.ctl.dialog else {
            return;
        };
        match dialog {
            Dialog::AddText(_)
            | Dialog::EditObject(_)
            | Dialog::Color(_)
            | Dialog::Page(_)
            | Dialog::Print(_)
            | Dialog::Password(_)
            | Dialog::Settings(_) => {}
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
                    self.ctl.dialog = None;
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
                        ui.colored_label(theme::paint(self.ctl.theme.colors.error), trouble);
                    }
                    ui.add_space(8.0);
                    close = ui.button("Close").clicked();
                });
                if close {
                    self.ctl.dialog = None;
                }
            }
            Dialog::Unsaved(target) => {
                let target = *target;
                let names = self.ctl.unsaved_names(target);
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
                    self.ctl.answer_unsaved(target, answer);
                    self.carry_out(ctx);
                }
            }
        }
    }

    /// The Edit Object window.
    fn edit_object_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::EditObject(mut state)) = self.ctl.dialog.take() else {
            return;
        };
        let mut answer = None;
        let modal = egui::Modal::new(Id::new("edit-object")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(format!("Edit {}", state.info.kind.label()));
            ui.add_space(6.0);
            if state.info.text.is_some() {
                let edit = ui.add(
                    egui::TextEdit::multiline(&mut state.text)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if !state.focused {
                    edit.request_focus();
                    state.focused = true;
                }
                ui.add_space(6.0);
            }
            egui::Grid::new("edit-object-form")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    if state.info.font_size.is_some() {
                        ui.label("Size:");
                        ui.add(
                            egui::DragValue::new(&mut state.size)
                                .range(TEXT_SIZES.0..=TEXT_SIZES.1)
                                .suffix(" pt"),
                        );
                        ui.end_row();
                    }
                    if let Some(fill) = &mut state.fill {
                        ui.label("Fill color:");
                        ui.color_edit_button_rgb(fill);
                        ui.end_row();
                    }
                    if let Some(stroke) = &mut state.stroke {
                        ui.label("Stroke color:");
                        ui.color_edit_button_rgb(stroke);
                        ui.end_row();
                    }
                    if state.info.line_width.is_some() {
                        ui.label("Line width:");
                        ui.add(
                            egui::DragValue::new(&mut state.width)
                                .range(0.0..=200.0)
                                .speed(0.1)
                                .suffix(" pt"),
                        );
                        ui.end_row();
                    }
                    ui.label("Opacity:");
                    ui.add(
                        egui::DragValue::new(&mut state.opacity)
                            .range(0.0..=100.0)
                            .suffix(" %"),
                    );
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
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
        self.ctl.answer_edit_object(state, answer);
    }

    /// The Fill Color / Stroke Color window.
    fn color_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Color(mut state)) = self.ctl.dialog.take() else {
            return;
        };
        let mut answer = None;
        let title = if state.fill {
            "Fill color"
        } else {
            "Stroke color"
        };
        let modal = egui::Modal::new(Id::new("color")).show(ctx, |ui| {
            ui.heading(title);
            ui.add_space(6.0);
            let mut picked = Color32::from_rgb(state.color[0], state.color[1], state.color[2]);
            egui::color_picker::color_picker_color32(
                ui,
                &mut picked,
                egui::color_picker::Alpha::Opaque,
            );
            let [r, g, b, _] = picked.to_array();
            state.color = [r, g, b];
            ui.label(colour::describe(Rgb::new(
                f64::from(r) / 255.0,
                f64::from(g) / 255.0,
                f64::from(b) / 255.0,
            )));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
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
        self.ctl.answer_color(state, answer);
    }

    /// The Add Text window, over the page.
    fn add_text_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::AddText(mut state)) = self.ctl.dialog.take() else {
            return;
        };
        let problem = self.ctl.add_text_problem(&state);
        let error_color = theme::paint(self.ctl.theme.colors.error);
        let mut answer = None;
        let modal = egui::Modal::new(Id::new("add-text")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("Add Text");
            ui.add_space(6.0);
            let edit = ui.add(
                egui::TextEdit::multiline(&mut state.text)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("Text to add (Enter for a new line)"),
            );
            if !state.focused {
                edit.request_focus();
                state.focused = true;
            }
            ui.add_space(6.0);
            egui::Grid::new("add-text-form")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Font:");
                    ui.horizontal(|ui| {
                        let shown = state
                            .faces
                            .iter()
                            .find(|(id, _)| Some(id) == state.face.as_ref())
                            .map_or("(none)", |(_, name)| name.as_str())
                            .to_owned();
                        egui::ComboBox::from_id_salt("add-text-font")
                            .width(280.0)
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(320.0)
                                    .show(ui, |ui| {
                                        for (id, name) in &state.faces {
                                            ui.selectable_value(
                                                &mut state.face,
                                                Some(id.clone()),
                                                name,
                                            );
                                        }
                                    });
                            });
                        if ui
                            .button("From file…")
                            .on_hover_text("Choose a .ttf / .ttc font file")
                            .clicked()
                        {
                            answer = Some(AddTextAnswer::FontFile);
                        }
                    });
                    ui.end_row();
                    ui.label("Size:");
                    ui.add(
                        egui::DragValue::new(&mut state.size)
                            .range(TEXT_SIZES.0..=TEXT_SIZES.1)
                            .suffix(" pt"),
                    );
                    ui.end_row();
                    ui.label("Color:");
                    ui.color_edit_button_rgb(&mut state.color);
                    ui.end_row();
                });
            if let Some(problem) = &problem {
                ui.add_space(4.0);
                ui.colored_label(error_color, problem);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let ready = !state.text.trim().is_empty() && problem.is_none();
                if ui.add_enabled(ready, egui::Button::new("Insert")).clicked() {
                    answer = Some(AddTextAnswer::Insert);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(AddTextAnswer::Cancel);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(AddTextAnswer::Cancel);
        }
        self.ctl.answer_add_text(state, answer);
    }

    /// Write the window's size down, for the next run.
    fn keep_window(&mut self, ctx: &egui::Context) {
        let (rect, maximized) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.inner_rect, viewport.maximized.unwrap_or(false))
        });
        let Some(rect) = rect else { return };
        let size = rect.size();
        self.ctl.keep_window((size.x, size.y), maximized);
    }

    /// Ctrl+C, Ctrl+X and Ctrl+V. The window library reports the first two as events and
    /// the third not at all for copied objects (see [`crate::keys`]).
    fn clipboard_keys(&mut self, ctx: &egui::Context) {
        let (copy, cut, focused) = ctx.input(|input| {
            (
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Copy)),
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Cut)),
                input.focused,
            )
        });
        let down = focused && crate::keys::paste_chord_down();
        let pressed = down && !self.paste_was_down;
        self.paste_was_down = down;
        if self.ctl.dialog.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        for (wanted, action) in [
            (copy, Action::Copy),
            (cut, Action::Cut),
            (pressed, Action::Paste),
        ] {
            if wanted && self.ctl.enabled(action) {
                self.perform(action, ctx);
            }
        }
    }

    /// PDF files dropped on the window are opened.
    fn dropped_files(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        if !files.is_empty() {
            self.ctl.drop_files(files);
        }
    }

    /// Carry out the command whose keys were pressed, if any.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.ctl.dialog.is_some() {
            return;
        }
        for action in Action::all() {
            if !self.ctl.enabled(action) {
                continue;
            }
            let selecting = matches!(
                action,
                Action::SelectAll
                    | Action::NextObject
                    | Action::PreviousObject
                    | Action::Deselect
                    | Action::DeleteObject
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
}

/// An icon's side as an `egui` size.
fn size_of(size: IconSize) -> egui::Vec2 {
    egui::Vec2::splat(size.pixels() as f32)
}

impl eframe::App for PdfTouch {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shortcuts(ctx);
        self.clipboard_keys(ctx);
        self.dropped_files(ctx);

        let colors = self.ctl.theme.colors;
        let bar = |margin: Margin| {
            egui::Frame::new()
                .fill(theme::paint(colors.window))
                .inner_margin(margin)
        };
        let line = Stroke::new(1.0_f32, theme::paint(colors.bar_line));
        let lines = ctx.layer_painter(egui::LayerId::background());
        egui::TopBottomPanel::top("titlebar")
            .frame(bar(Margin::ZERO))
            .show_separator_line(false)
            .show(ctx, |ui| self.title_bar(ui, ctx));
        egui::TopBottomPanel::top("menu")
            .frame(bar(Margin::symmetric(2, 1)))
            .show_separator_line(false)
            .show(ctx, |ui| self.menu_bar(ui, ctx));
        let has_tabs = !self.ctl.shell.docs().is_empty();
        let toolbars = egui::TopBottomPanel::top("toolbars")
            .frame(bar(Margin::symmetric(3, 2)))
            .show_separator_line(false)
            .show(ctx, |ui| match self.ctl.shell.mode() {
                Mode::View => self.tool_row(ui, ctx, VIEW_BAR, true),
                Mode::Edit => {
                    self.tool_row(ui, ctx, STANDARD_BAR, true);
                    self.tool_row(ui, ctx, EDIT_BAR, false);
                }
            });
        let rect = toolbars.response.rect;
        lines.hline(rect.x_range(), rect.bottom() - 0.5, line);
        let status = egui::TopBottomPanel::bottom("status")
            .frame(bar(Margin::symmetric(6, 3)))
            .show_separator_line(false)
            .show(ctx, |ui| self.status_bar(ui, ctx));
        let rect = status.response.rect;
        lines.hline(rect.x_range(), rect.top() + 0.5, line);
        if has_tabs && self.ctl.tabs_layout == TabsLayout::Vertical {
            egui::SidePanel::left("tabs-list")
                .frame(bar(Margin::same(2)))
                .resizable(true)
                .default_width(225.0)
                .width_range(140.0..=420.0)
                .show(ctx, |ui| self.tab_strip(ui));
        }
        self.side_panels(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::paint(colors.page_area)))
            .show(ctx, |ui| self.body(ui));

        self.dialogs(ctx);
        self.carry_out(ctx);
        if let Some(title) = self.ctl.new_title() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        if ctx.input(|input| input.viewport().close_requested()) {
            self.keep_window(ctx);
            if self.ctl.close_requested() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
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
        Key::F => GuiKey::F,
        Key::G => GuiKey::G,
        Key::I => GuiKey::I,
        Key::K => GuiKey::K,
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
        Key::F2 => GuiKey::F2,
        Key::F3 => GuiKey::F3,
        Key::F4 => GuiKey::F4,
        Key::F11 => GuiKey::F11,
    }
}
