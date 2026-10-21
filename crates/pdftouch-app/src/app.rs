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
use pdftouch_core::insert::Point as PagePoint;
use pdftouch_core::pagerange::PageSize;

use crate::action::{Action, Availability, Chord, Key};
use crate::colour;
use crate::dialogs::{PageDialog, PageKind};
use crate::icons::{self, IconSize};
use crate::menu::{CONTEXT_MENU, EDIT_BAR, Entry, Menu, STANDARD_BAR, Submenu, VIEW_BAR};
use crate::pageview::{Fit, PageView};
use crate::panels::{Properties, Thumbnails};
use crate::password::{PasswordDialog, Purpose, Step as PasswordStep};
use crate::printdialog::{Ended, PrintDialog};
use crate::printjob::{PrintRequest, PrintRun, Step};
use crate::render::library_error;
use crate::shell::{
    FaceId, Mode, NewText, ObjectEdit, ObjectInfo, OpenError, Outcome, Pasted, Prop, Shell,
    TEXT_SIZES, TextStyle, Tool, is_image_file,
};
use crate::shellreg::{self, RegExe};
use crate::store::{Store, WindowState};
use crate::tabs::{self, TabsLayout};
use crate::theme::{self, Theme, ThemeKind};
use crate::thumbs;
use crate::view;
use pdftouch_settings::Setting;

/// The picture file types the Open windows list.
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];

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
    ("F2", "Switch between View mode (reading) and Edit mode"),
    (
        "Ctrl+F / Ctrl+K / Ctrl+Shift+K",
        "Search box / next hit / previous hit",
    ),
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
    /// Object > Add Text: the text, its font, size and colour.
    AddText(Box<AddText>),
    /// Object > Edit Object: text, size, colours, line width, opacity.
    EditObject(Box<EditObjectState>),
    /// Object > Fill Color / Stroke Color.
    Color(ColorState),
    /// One of the Document menu's page windows.
    Page(Box<PageDialog>),
    /// File > Settings.
    Settings(SettingsState),
    /// File > Print and Print Setup & Preview.
    Print(Box<PrintDialog>),
    /// A locked file wants its password.
    Password(Box<PasswordDialog>),
}

/// What the Settings window is showing.
struct SettingsState {
    /// Whether the Explorer entry is to be there.
    explorer: bool,
    /// Whether it was there when the window opened.
    was: bool,
    /// Whether the program is to be offered as a PDF viewer.
    viewer: bool,
    /// Whether it was offered when the window opened.
    viewer_was: bool,
    /// Where the strip of open documents is to sit.
    tabs: TabsLayout,
    /// What went wrong the last time OK was pressed.
    error: Option<String>,
}

/// What the Edit Object window is showing.
struct EditObjectState {
    /// The object as it was when the window opened.
    info: ObjectInfo,
    /// The text being edited.
    text: String,
    /// The font size.
    size: f64,
    /// The fill colour, for an object that has one.
    fill: Option<[f32; 3]>,
    /// The stroke colour.
    stroke: Option<[f32; 3]>,
    /// The line width.
    width: f64,
    /// The opacity in percent.
    opacity: f64,
    /// Whether the first box has been given the keyboard yet.
    focused: bool,
}

/// What the colour window is showing.
struct ColorState {
    /// Fill (`true`) or stroke.
    fill: bool,
    /// The colour being chosen.
    color: egui::Color32,
}

/// An RGB colour as the three floats `egui` edits.
fn array_of(color: Rgb) -> [f32; 3] {
    [color.r as f32, color.g as f32, color.b as f32]
}

/// Three floats from `egui` as the colour the file is written with: four decimals.
fn rgb_of(color: [f32; 3]) -> Rgb {
    let round = |value: f32| (f64::from(value) * 10_000.0).round() / 10_000.0;
    Rgb::new(round(color[0]), round(color[1]), round(color[2]))
}

/// What the Add Text window is showing.
struct AddText {
    /// The page point the text's top-left corner goes to.
    at: PagePoint,
    /// What has been typed.
    text: String,
    /// The fonts to choose from, with the names they are listed under.
    faces: Vec<(FaceId, String)>,
    /// The font chosen.
    face: Option<FaceId>,
    /// The size in points.
    size: f64,
    /// The colour.
    color: [f32; 3],
    /// Whether the text box has been given the keyboard yet.
    focused: bool,
}

/// What was pressed in the Add Text window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddTextAnswer {
    /// Put the text on the page.
    Insert,
    /// Give it up.
    Cancel,
    /// Choose a font file.
    FontFile,
}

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
    /// Whether a paste chord was down in the last frame, so a held key pastes once.
    paste_was_down: bool,
    /// Whether the page box is to take the keyboard next frame (Ctrl+G).
    focus_page_box: bool,
    /// The window waiting for an answer, if any.
    dialog: Option<Dialog>,
    /// Locked files that were opened and have not been asked about yet.
    locked: Vec<PathBuf>,
    /// Whether the window may really close now.
    allow_close: bool,
    /// The title the window was last given.
    title: String,
    /// The page on screen.
    view: PageView,
    /// The icon textures made so far; `None` for a command that has no icon file. Made for
    /// the theme in `theme`, so they are thrown away when it changes.
    icons: HashMap<(Action, IconSize), Option<egui::TextureHandle>>,
    /// A clear square the size of a menu icon, so menu lines without an icon line up.
    blank: Option<egui::TextureHandle>,
    /// The look of the window.
    theme: Theme,
    /// The page thumbnails on the left.
    thumbs: Thumbnails,
    /// The property list beside them.
    props: Properties,
    /// Whether the thumbnails show (View > Page Thumbnails).
    show_thumbs: bool,
    /// Whether the property list shows (View > Property List).
    show_props: bool,
    /// The print job under way and how many sheets of how many are done.
    printing: Option<(PrintRun, usize, usize)>,
    /// Where the strip of open documents sits (Settings).
    tabs_layout: TabsLayout,
    /// What is typed in the search box of the toolbar.
    find_text: String,
    /// Whether the search box holds a regular expression.
    find_regex: bool,
    /// Whether the search box is to take the keyboard next frame (Ctrl+F).
    focus_find: bool,
    /// The document whose tab was current in the last frame, so a tab that is switched to
    /// from elsewhere is scrolled into view.
    last_tab: Option<usize>,
}

impl PdfTouch {
    /// A window with nothing open yet.
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>) -> Self {
        let store = Store::open();
        let kind = ThemeKind::ALL
            .into_iter()
            .find(|kind| Some(kind.label()) == store.text(Setting::Theme).as_deref())
            .unwrap_or(ThemeKind::Light);
        let show_thumbs = store.flag(Setting::Thumbnails, true);
        let tabs_layout = TabsLayout::from_label(store.text(Setting::Tabs).as_deref());
        let theme = kind.theme();
        theme.apply(&cc.egui_ctx);
        let mut shell = Shell::with_store(store);
        // the window always opens for reading; the Edit button switches
        shell.set_mode(Mode::View);
        match library_error() {
            Some(trouble) => shell.say(trouble),
            None => shell.say("Open a PDF with Ctrl+O, or start a new one with Ctrl+N."),
        }
        let mut window = Self {
            shell,
            page_box: String::new(),
            paste_was_down: false,
            focus_page_box: false,
            dialog: None,
            allow_close: false,
            locked: Vec::new(),
            title: WINDOW_TITLE.to_owned(),
            view: PageView::new(),
            icons: HashMap::new(),
            blank: None,
            theme,
            thumbs: Thumbnails::new(),
            props: Properties::new(),
            show_thumbs,
            show_props: true,
            printing: None,
            tabs_layout,
            find_text: String::new(),
            find_regex: false,
            focus_find: false,
            last_tab: None,
        };
        window.open_files(files);
        window
    }

    /// Files dropped on the window: a picture goes onto the page of an open PDF that can be
    /// edited, anything else opens as it does from the command line.
    fn drop_files(&mut self, files: Vec<PathBuf>) {
        let (pictures, others): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|path| is_image_file(path));
        for path in pictures {
            if self.shell.current().is_some() && self.shell.editable() {
                let outcome = self.shell.add_image_file(&path);
                self.shell.report(outcome);
            } else {
                self.open_one(path);
            }
        }
        self.open_files(others);
    }

    /// Open the files a person handed over: on the command line, or dropped on the window.
    fn open_files(&mut self, files: Vec<PathBuf>) {
        for path in files {
            let is_pdf = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
            if is_pdf || is_image_file(&path) {
                self.open_one(path);
            } else {
                self.shell.say(format!(
                    "{}: only PDF and picture files can be opened.",
                    path.display()
                ));
            }
        }
    }

    /// Give the window another look. The choice is not kept between runs (B5 does that).
    fn set_theme(&mut self, kind: ThemeKind, ctx: &egui::Context) {
        if self.theme.kind == kind {
            return;
        }
        self.theme = kind.theme();
        self.shell
            .store_mut()
            .put_text(Setting::Theme, kind.label());
        self.theme.apply(ctx);
        self.icons.clear();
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
        let lift = self.theme.colors.icon_lift;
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

    /// Whether a command can be used right now.
    fn enabled(&mut self, action: Action) -> bool {
        if !action.ready() {
            return false;
        }
        if action == Action::Paste {
            return self.shell.current().is_some() && self.shell.can_paste();
        }
        if action == Action::AddImageClipboard {
            return self.shell.current().is_some() && self.shell.clipboard_has_image();
        }
        if action.edits() && self.shell.mode() == Mode::View {
            return false;
        }
        let open = self.shell.current();
        // a picture is one canvas: it has no pages to add, take away or reshape
        let picture = open.is_some_and(|open| open.image.is_some());
        if picture
            && matches!(
                action,
                Action::InsertPage
                    | Action::ImportPages
                    | Action::Layout
                    | Action::DeletePage
                    | Action::DeletePages
                    | Action::DuplicatePage
                    | Action::MovePage
            )
        {
            return false;
        }
        match action {
            Action::New | Action::Open | Action::Shortcuts | Action::About | Action::Exit => true,
            Action::PropertyList => self.shell.mode() == Mode::Edit,
            Action::Theme(_) | Action::PageThumbnails => true,
            Action::EditMode => true,
            Action::FindNext | Action::FindPrevious => {
                open.is_some()
                    && self
                        .shell
                        .find_progress()
                        .is_some_and(|(_, total)| total > 0)
            }
            Action::Settings => true,
            Action::ClearRecent => !self.shell.recent().is_empty(),
            Action::OpenRecent(slot) => slot < self.shell.recent().len(),
            Action::FullScreen => true,
            Action::CloseAll => !self.shell.docs().is_empty(),
            Action::DeleteObject | Action::FillColor | Action::StrokeColor | Action::Cut => {
                !self.shell.selection().is_empty()
            }
            // a picture document copies its whole picture when nothing is selected
            Action::Copy => {
                !self.shell.selection().is_empty()
                    || self
                        .shell
                        .current()
                        .is_some_and(|open| open.image.is_some())
            }
            Action::EditObject | Action::SetToBackground | Action::SetToForeground => {
                self.shell.selection().len() == 1
            }
            Action::Undo => open.is_some_and(|open| open.document.can_undo()),
            Action::Redo => open.is_some_and(|open| open.document.can_redo()),
            Action::DeletePage | Action::DeletePages | Action::MovePage => {
                open.is_some_and(|open| open.document.page_count() > 1)
            }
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
            Action::InsertPage => self.open_page_dialog(PageKind::Insert),
            Action::DeletePages => {
                if self.shell.page_count() < 2 {
                    self.shell
                        .say("The document has only one page; it cannot be deleted.");
                } else {
                    self.open_page_dialog(PageKind::Delete);
                }
            }
            Action::RotatePages => self.open_page_dialog(PageKind::Rotate),
            Action::ExportPages => self.open_page_dialog(PageKind::Export),
            Action::Layout => self.open_page_dialog(PageKind::Layout),
            Action::MovePage => self.open_page_dialog(PageKind::Move),
            Action::ImportPages => self.import_dialog(),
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
                if self.shell.tool() != Tool::Select {
                    self.shell.set_tool(Tool::Select);
                }
            }
            Action::DeleteObject => {
                let outcome = self.shell.delete_selection();
                self.shell.report(outcome);
            }
            Action::AddImageFile => {
                let picked = self
                    .file_dialog()
                    .add_filter("Pictures", &PICTURES)
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(path) = picked {
                    let outcome = self.shell.add_image_file(&path);
                    self.shell.report(outcome);
                }
            }
            Action::AddImageClipboard => {
                let outcome = self.shell.add_image_from_clipboard();
                self.shell.report(outcome);
            }
            Action::Copy => {
                let outcome = self.shell.copy();
                self.shell.report(outcome);
            }
            Action::Cut => {
                let outcome = self.shell.cut();
                self.shell.report(outcome);
            }
            Action::Paste => match self.shell.paste() {
                Ok(Pasted::Objects(said)) => self.shell.say(said),
                Ok(Pasted::Text(text)) => self.paste_text(&text),
                Err(error) => self.shell.say(error),
            },
            Action::SetToBackground | Action::SetToForeground => {
                let outcome = self.shell.set_order(action == Action::SetToForeground);
                self.shell.report(outcome);
            }
            Action::EditObject => self.shell.want_object_edit(),
            Action::FillColor | Action::StrokeColor => {
                let fill = action == Action::FillColor;
                let start = self
                    .shell
                    .selected_color(fill)
                    .unwrap_or(Rgb::new(0.0, 0.0, 0.0));
                let [r, g, b] = array_of(start);
                self.dialog = Some(Dialog::Color(ColorState {
                    fill,
                    color: egui::Color32::from_rgb(
                        (r * 255.0).round() as u8,
                        (g * 255.0).round() as u8,
                        (b * 255.0).round() as u8,
                    ),
                }));
            }
            Action::SelectTool => self.pick_tool(Tool::Select),
            Action::AddText => self.pick_tool(Tool::Text),
            Action::AddLine => self.pick_tool(Tool::Line),
            Action::AddRectangle => self.pick_tool(Tool::Rectangle),
            Action::Filter(kind) => self.shell.toggle_kind(kind),
            Action::MakeAllSelectable => self.shell.show_all_kinds(),
            Action::FullScreen => {
                let full = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            Action::Theme(kind) => self.set_theme(kind, ctx),
            Action::PropertyList => self.show_props = !self.show_props,
            Action::EditMode => {
                let next = match self.shell.mode() {
                    Mode::View => Mode::Edit,
                    Mode::Edit => Mode::View,
                };
                self.shell.set_mode(next);
                self.view.cancel();
            }
            Action::Find => self.focus_find = true,
            Action::FindNext => self.shell.find_step(1),
            Action::FindPrevious => self.shell.find_step(-1),
            Action::PageThumbnails => {
                self.show_thumbs = !self.show_thumbs;
                let on = self.show_thumbs;
                self.shell.store_mut().put_flag(Setting::Thumbnails, on);
            }
            Action::Settings => self.open_settings(),
            Action::ClearRecent => self.shell.clear_recent(),
            Action::OpenRecent(slot) => {
                if let Some(path) = self.shell.recent().get(slot).cloned() {
                    self.open_one(path);
                }
            }
            Action::PrintSetup => self.open_print(true),
            Action::Print => self.open_print(false),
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

    /// Open one of the Document menu's page windows.
    fn open_page_dialog(&mut self, kind: PageKind) {
        if let Some(dialog) = PageDialog::new(kind, &mut self.shell) {
            self.dialog = Some(Dialog::Page(Box::new(dialog)));
        }
    }

    /// Document > Import Page(s): choose the file, then ask which of its pages.
    fn import_dialog(&mut self) {
        let Some(path) = self
            .file_dialog()
            .add_filter("PDF documents", &["pdf"])
            .pick_file()
        else {
            return;
        };
        match self.shell.inspect_pdf(&path, "") {
            Ok(source) => self.open_page_dialog(PageKind::Import(path, source)),
            Err(OpenError::Password) => {
                let dialog = PasswordDialog::new(path, Purpose::Import);
                self.dialog = Some(Dialog::Password(Box::new(dialog)));
            }
            Err(error) => {
                let said = error.said(&path);
                self.shell.say(said);
            }
        }
    }

    /// The page window that is open, drawn; it is dropped once it has been answered.
    fn page_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Page(mut dialog)) = self.dialog.take() else {
            return;
        };
        if dialog.show(ctx, &mut self.shell) {
            self.dialog = Some(Dialog::Page(dialog));
        }
    }

    /// Take a tool, and drop whatever the pointer was doing.
    fn pick_tool(&mut self, tool: Tool) {
        self.view.cancel();
        self.shell.set_tool(tool);
    }

    /// Text from another program: the Add Text window, filled with it, for the page's
    /// top-left corner.
    fn paste_text(&mut self, text: &str) {
        let corner = self.shell.layout().and_then(|layout| {
            let inverse = layout.to_device.inverse()?;
            let (x, y) = inverse.apply(36.0, 36.0);
            Some(PagePoint::new(x, y))
        });
        match corner {
            Some(at) => {
                self.open_add_text(at);
                if let Some(Dialog::AddText(state)) = &mut self.dialog {
                    state.text = text.to_owned();
                }
            }
            None => self.shell.say("The page cannot be placed on."),
        }
    }

    /// Open the Add Text window for a click of the Text tool.
    fn open_add_text(&mut self, at: PagePoint) {
        let faces: Vec<(FaceId, String)> = self
            .shell
            .font_faces()
            .iter()
            .map(|face| (FaceId::of(face), face.label()))
            .collect();
        let style = self.shell.text_style().clone();
        let face = self.shell.default_face();
        let color = [
            style.color.r as f32,
            style.color.g as f32,
            style.color.b as f32,
        ];
        self.dialog = Some(Dialog::AddText(Box::new(AddText {
            at,
            text: String::new(),
            faces,
            face,
            size: style.size,
            color,
            focused: false,
        })));
    }

    /// A file window that starts in the folder the last file came from.
    fn file_dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match self.shell.last_dir() {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        }
    }

    /// File > Open: one or more files.
    fn open_dialog(&mut self) {
        let picked = self
            .file_dialog()
            .add_filter("PDF documents", &["pdf"])
            .add_filter("Pictures", &PICTURES)
            .add_filter("All files", &["*"])
            .pick_files();
        for path in picked.unwrap_or_default() {
            self.open_one(path);
        }
    }

    /// Open one file; a locked one waits in line for its password.
    fn open_one(&mut self, path: PathBuf) {
        match self.shell.open_with_password(&path, "") {
            Ok(said) => self.shell.say(said),
            Err(OpenError::Password) => self.locked.push(path),
            Err(error) => {
                let said = error.said(&path);
                self.shell.say(said);
            }
        }
    }

    /// The password window for the next locked file, when no other window is open.
    fn ask_next_password(&mut self) {
        if self.dialog.is_none() && !self.locked.is_empty() {
            let path = self.locked.remove(0);
            let dialog = PasswordDialog::new(path, Purpose::Open);
            self.dialog = Some(Dialog::Password(Box::new(dialog)));
        }
    }

    /// The password window that is open, drawn.
    fn password_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Password(mut dialog)) = self.dialog.take() else {
            return;
        };
        match dialog.show(ctx, &mut self.shell) {
            PasswordStep::Asking => self.dialog = Some(Dialog::Password(dialog)),
            PasswordStep::Done => {}
            PasswordStep::Unlocked(path, source) => {
                self.open_page_dialog(PageKind::Import(path, source))
            }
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
                let mut dialog = rfd::FileDialog::new();
                if let Some(image) = &open.image {
                    // a picture is saved as a picture (PNG or JPEG) or as a PDF
                    let stem = image
                        .path
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    dialog = dialog
                        .add_filter("PNG picture", &["png"])
                        .add_filter("JPEG picture", &["jpg", "jpeg"])
                        .add_filter("PDF documents", &["pdf"])
                        .set_file_name(format!("{stem}_edited.png"));
                    if let Some(folder) = image.path.parent() {
                        dialog = dialog.set_directory(folder);
                    }
                } else {
                    dialog = dialog.add_filter("PDF documents", &["pdf"]);
                }
                if let Some(path) = &known {
                    if let Some(folder) = path.parent() {
                        dialog = dialog.set_directory(folder);
                    }
                    if let Some(name) = path.file_name() {
                        dialog = dialog.set_file_name(name.to_string_lossy());
                    }
                } else {
                    if open.image.is_none() {
                        dialog = dialog.set_file_name(format!("{}.pdf", open.name()));
                    }
                }
                match dialog.save_file() {
                    Some(mut path) => {
                        let wanted = |ext: &str| {
                            path.extension()
                                .is_some_and(|extension| extension.eq_ignore_ascii_case(ext))
                        };
                        if open.image.is_some()
                            && !wanted("png")
                            && !wanted("jpg")
                            && !wanted("jpeg")
                            && !wanted("pdf")
                        {
                            path.set_extension("png");
                        }
                        Some(path)
                    }
                    None => return Ok("Not saved.".to_owned()),
                }
            }
        };
        self.shell.save(target)
    }

    // ------------------------------------------------------------------ drawing

    /// The menu bar, with the open documents listed to its right.
    ///
    /// Like a desktop menu bar: once one menu is open, resting the pointer on another
    /// title opens that one instead. A click elsewhere or Esc closes it (`egui` does that).
    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut titles: Vec<(Id, bool)> = Vec::new();
        let bar = egui::MenuBar::new()
            .style(self.theme.bar_style())
            .config(egui::containers::menu::MenuConfig::new().style(self.theme.popup_style()));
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
        let recent = self.shell.recent();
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

    /// File > Print / Print Setup & Preview.
    fn open_print(&mut self, setup: bool) {
        if let Some(dialog) = PrintDialog::new(&mut self.shell, setup) {
            self.dialog = Some(Dialog::Print(Box::new(dialog)));
        }
    }

    /// The Print window; its answer starts the job or closes it.
    fn print_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Print(mut dialog)) = self.dialog.take() else {
            return;
        };
        let error = theme::paint(self.theme.colors.error);
        match dialog.show(ctx, &mut self.shell, error) {
            Ended::Open => self.dialog = Some(Dialog::Print(dialog)),
            Ended::Cancelled => {}
            Ended::Saved => self.shell.say("The print settings were saved."),
            Ended::Print(request) => self.start_print(*request),
        }
    }

    /// Begin a job; a printer that refuses it is told in the status bar.
    fn start_print(&mut self, request: PrintRequest) {
        let total = request.sheets.len();
        match PrintRun::start(request, None) {
            Ok(run) => self.printing = Some((run, 0, total)),
            Err(error) => self.shell.say(error),
        }
    }

    /// A job under way: one sheet each frame, with a window that can stop it.
    fn print_progress(&mut self, ctx: &egui::Context) {
        let Some((run, done, total)) = self.printing.take() else {
            return;
        };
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
            run.cancel();
            self.shell.say("Printing was cancelled.");
            return;
        }
        match run.step(&mut self.shell) {
            (Step::More(done, total), Some(run)) => {
                self.printing = Some((run, done, total));
                ctx.request_repaint();
            }
            (Step::Failed(error), _) => self.shell.say(error),
            (Step::Done(total), _) => self.shell.say(format!("Printed {total} sheets.")),
            (Step::More(..), None) => {}
        }
    }

    /// File > Settings: ask the registry whether the Explorer entry is there.
    fn open_settings(&mut self) {
        let was = std::env::current_exe()
            .ok()
            .is_some_and(|exe| shellreg::is_registered(&mut RegExe, &exe.display().to_string()));
        let viewer_was = std::env::current_exe()
            .ok()
            .is_some_and(|exe| shellreg::is_viewer(&mut RegExe, &exe.display().to_string()));
        self.dialog = Some(Dialog::Settings(SettingsState {
            explorer: was,
            was,
            viewer: viewer_was,
            viewer_was,
            tabs: self.tabs_layout,
            error: None,
        }));
    }

    /// The Settings window; OK writes the registry when the box was changed.
    fn settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Settings(mut state)) = self.dialog.take() else {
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
                ui.colored_label(theme::paint(self.theme.colors.error), error);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ok = ui.button("OK").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        cancel |= modal.should_close();
        if ok {
            match self.apply_settings(&state) {
                Ok(()) => return,
                Err(error) => state.error = Some(error),
            }
        }
        if !cancel && !ok || state.error.is_some() {
            self.dialog = Some(Dialog::Settings(state));
        }
    }

    /// Put the Explorer entry where the box says.
    fn apply_settings(&mut self, state: &SettingsState) -> Result<(), String> {
        if state.tabs != self.tabs_layout {
            self.tabs_layout = state.tabs;
            self.shell
                .store_mut()
                .put_text(Setting::Tabs, state.tabs.label());
        }
        if state.viewer != state.viewer_was {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            let exe = exe.display().to_string();
            if state.viewer {
                shellreg::register_viewer(&mut RegExe, &exe)?;
                self.shell
                    .say("PDF Touch+ is listed as a PDF viewer: choose it in Default apps.");
            } else {
                shellreg::unregister_viewer(&mut RegExe, &exe)?;
                self.shell
                    .say("PDF Touch+ is no longer listed as a PDF viewer.");
            }
        }
        if state.explorer == state.was {
            return Ok(());
        }
        if state.explorer {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            shellreg::register(&mut RegExe, &exe.display().to_string())?;
            self.shell.say("The Explorer entry was added.");
        } else {
            shellreg::unregister(&mut RegExe)?;
            self.shell.say("The Explorer entry was removed.");
        }
        Ok(())
    }

    /// One command in a menu: greyed out when its stage is still to come.
    fn menu_command(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, action: Action) {
        // a switch shows a tick when it is on; the other lines keep the same indent
        let on = match action {
            Action::Filter(kind) => Some(!self.shell.hidden().contains(&kind)),
            Action::Theme(kind) => Some(self.theme.kind == kind),
            Action::PropertyList => Some(self.show_props),
            Action::PageThumbnails => Some(self.show_thumbs),
            Action::EditMode => Some(self.shell.mode() == Mode::Edit),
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

    /// One toolbar row: flat icons that light up under the mouse, as in the Python version.
    /// `with_find` ends the row with the search box.
    fn tool_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, row: &[Entry], with_find: bool) {
        let metrics = self.theme.metrics;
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
        let has_document = self.shell.current().is_some();
        ui.label("Find:");
        let field = ui.add_enabled(
            has_document,
            egui::TextEdit::singleline(&mut self.find_text)
                .id(Id::new("find-box"))
                .hint_text("Search text")
                .desired_width(170.0),
        );
        if self.focus_find {
            field.request_focus();
            self.focus_find = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(GuiKey::Enter)) {
            let backwards = ui.input(|input| input.modifiers.shift);
            let same = self.find_text.trim() == self.shell.find_query()
                && self.find_regex == self.shell.find_is_regex()
                && self.shell.find_progress().is_some();
            if same {
                self.shell.find_step(if backwards { -1 } else { 1 });
            } else {
                let text = self.find_text.clone();
                self.shell.find(&text, self.find_regex);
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
                .add_enabled(self.enabled(action), egui::Button::new(glyph))
                .on_hover_text(tip(action))
                .clicked()
            {
                self.perform(action, ctx);
            }
        }
        if let Some((at, total)) = self.shell.find_progress() {
            ui.label(format!("{at} / {total}"));
        }
    }

    /// The strip of open documents: a row of tabs or a list, as Settings says.
    fn tab_strip(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let current = self.shell.current_index();
        let scroll_to = current != self.last_tab;
        self.last_tab = current;
        // a PDF and a picture each have their own small icon in front of the name
        let pdf_icon = self.icon(&ctx, Action::ImportPages, IconSize::Menu);
        let picture_icon = self.icon(&ctx, Action::AddImageFile, IconSize::Menu);
        let tabs: Vec<(String, bool, Option<egui::TextureHandle>)> = self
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
        match self.tabs_layout {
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
            Some(TabAct::Switch(index)) => self.shell.switch_to(index),
            Some(TabAct::Close(index)) => self.close_tab(index),
            None => {}
        }
    }

    /// One tab: an icon, the document's name (a dot in front while it is unsaved) and a
    /// close button. A click switches to it, the close button or a middle click closes it.
    /// In the list the rows are taller and the close button shows only where the mouse is.
    fn tab_cell(&self, ui: &mut egui::Ui, cell: &TabCell<'_>) -> Option<TabAct> {
        let colors = self.theme.colors;
        let metrics = self.theme.metrics;
        let vertical = self.tabs_layout == TabsLayout::Vertical;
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
        let colors = self.theme.colors;
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
        let controls = 3.0 * CONTROL_WIDTH;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(8.0);
            ui.add_sized(
                vec2(84.0, TITLE_HEIGHT),
                egui::Label::new(
                    RichText::new(WINDOW_TITLE)
                        .size(self.theme.metrics.body)
                        .color(theme::paint(colors.text)),
                )
                .selectable(false),
            );
            if !self.shell.docs().is_empty() && self.tabs_layout == TabsLayout::Horizontal {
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
        let colors = self.theme.colors;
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
        match self.shell.docs().get(index) {
            Some(open) if open.document.dirty() => {
                self.dialog = Some(Dialog::Unsaved(CloseTarget::Document(index)));
            }
            Some(_) => self.shell.close(index),
            None => {}
        }
    }

    /// The thin line between two groups of toolbar buttons.
    fn tool_separator(&self, ui: &mut egui::Ui) {
        let (metrics, colors) = (self.theme.metrics, self.theme.colors);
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
        let (metrics, colors) = (self.theme.metrics, self.theme.colors);
        let enabled = self.enabled(action);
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
            let active = (self.shell.tool() != Tool::Select
                && self.shell.tool().action() == action)
                || (action == Action::PropertyList && self.show_props)
                || (action == Action::PageThumbnails && self.show_thumbs);
            if action == Action::EditMode {
                // the mode button wears the mode's colour: green for reading, amber for editing
                let base = match self.shell.mode() {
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
                    ui.colored_label(theme::paint(self.theme.colors.error), trouble);
                }
            });
            return;
        };
        let _ = facts;
        let ctx = ui.ctx().clone();
        if let Some(page) = self.view.show(ui, &mut self.shell) {
            page.context_menu(|ui| self.menu_entries(ui, &ctx, CONTEXT_MENU));
        }
    }

    /// The property list left of the page and the thumbnails right of it, while a document
    /// is open.
    fn side_panels(&mut self, ctx: &egui::Context) {
        if self.shell.current().is_none() {
            return;
        }
        let colors = self.theme.colors;
        let frame = egui::Frame::new()
            .fill(theme::paint(colors.window))
            .inner_margin(Margin::same(2));
        if self.show_thumbs {
            let width = thumbs::SIZE as f32 + 2.0 * thumbs::CELL_PAD + 12.0;
            egui::SidePanel::right("thumbnails")
                .frame(frame)
                .resizable(true)
                .default_width(width)
                .width_range(width..=width * 2.5)
                .show(ctx, |ui| self.thumbs.show(ui, &mut self.shell, &colors));
        }
        if self.show_props && self.shell.mode() == Mode::Edit {
            let asked = egui::SidePanel::left("properties")
                .frame(frame)
                .resizable(true)
                .default_width(280.0)
                .width_range(180.0..=640.0)
                .show(ctx, |ui| self.props.show(ui, &mut self.shell, &colors))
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
        if self.dialog.is_none()
            && let Some(at) = self.shell.text_wanted()
        {
            self.open_add_text(at);
        }
        if self.dialog.is_none() && self.shell.object_edit_wanted() {
            match self.shell.object_info() {
                Some(info) => self.open_edit_object(info),
                None => self.shell.end_object_edit(),
            }
        }
        if self.printing.is_some() {
            return self.print_progress(ctx);
        }
        self.ask_next_password();
        match self.dialog {
            Some(Dialog::Password(_)) => return self.password_dialog(ctx),
            Some(Dialog::Print(_)) => return self.print_dialog(ctx),
            Some(Dialog::AddText(_)) => return self.add_text_dialog(ctx),
            Some(Dialog::EditObject(_)) => return self.edit_object_dialog(ctx),
            Some(Dialog::Color(_)) => return self.color_dialog(ctx),
            Some(Dialog::Page(_)) => return self.page_dialog(ctx),
            Some(Dialog::Settings(_)) => return self.settings_dialog(ctx),
            _ => {}
        }
        let Some(dialog) = &self.dialog else {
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
                        ui.colored_label(theme::paint(self.theme.colors.error), trouble);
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
                        .map(|open| vec![open.name()])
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

    /// Open the Edit Object window for the selected object.
    fn open_edit_object(&mut self, info: ObjectInfo) {
        self.dialog = Some(Dialog::EditObject(Box::new(EditObjectState {
            text: info.text.clone().unwrap_or_default(),
            size: info.font_size.unwrap_or(12.0),
            fill: info.fill.map(array_of),
            stroke: info.stroke.map(array_of),
            width: info.line_width.unwrap_or(1.0),
            opacity: (info.opacity * 100.0).round(),
            focused: false,
            info,
        })));
    }

    /// The Edit Object window.
    fn edit_object_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::EditObject(mut state)) = self.dialog.take() else {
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
        match answer {
            None => self.dialog = Some(Dialog::EditObject(state)),
            Some(false) => self.shell.end_object_edit(),
            Some(true) => {
                let info = &state.info;
                let differs = |a: f64, b: f64| (a - b).abs() > 1e-9;
                let same_color = |new: Option<[f32; 3]>, old: Option<Rgb>| {
                    new.map(rgb_of) == old.map(|old| rgb_of(array_of(old)))
                };
                let edit = ObjectEdit {
                    text: info
                        .text
                        .as_ref()
                        .filter(|old| **old != state.text)
                        .map(|_| state.text.clone()),
                    font_size: info
                        .font_size
                        .filter(|old| differs(*old, state.size))
                        .map(|_| state.size),
                    fill: if same_color(state.fill, info.fill) {
                        None
                    } else {
                        state.fill.map(rgb_of)
                    },
                    stroke: if same_color(state.stroke, info.stroke) {
                        None
                    } else {
                        state.stroke.map(rgb_of)
                    },
                    line_width: info
                        .line_width
                        .filter(|old| differs(*old, state.width))
                        .map(|_| state.width),
                    opacity: differs(info.opacity, state.opacity / 100.0)
                        .then_some(state.opacity / 100.0),
                };
                let outcome = self.shell.edit_object(&edit);
                let failed = outcome.is_err();
                self.shell.report(outcome);
                if failed {
                    self.dialog = Some(Dialog::EditObject(state));
                } else {
                    self.shell.end_object_edit();
                }
            }
        }
    }

    /// The Fill Color / Stroke Color window.
    fn color_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::Color(mut state)) = self.dialog.take() else {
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
            egui::color_picker::color_picker_color32(
                ui,
                &mut state.color,
                egui::color_picker::Alpha::Opaque,
            );
            let [r, g, b, _] = state.color.to_array();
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
        match answer {
            None => self.dialog = Some(Dialog::Color(state)),
            Some(false) => {}
            Some(true) => {
                let [r, g, b, _] = state.color.to_array();
                let color = rgb_of([
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                ]);
                let outcome = self.shell.set_color(state.fill, color);
                self.shell.report(outcome);
            }
        }
    }

    /// The Add Text window, over the page.
    fn add_text_dialog(&mut self, ctx: &egui::Context) {
        let Some(Dialog::AddText(mut state)) = self.dialog.take() else {
            return;
        };
        let missing = match &state.face {
            Some(face) => self.shell.missing_chars(face, &state.text),
            None => Err("No font is available.".to_owned()),
        };
        let problem = match &missing {
            Ok(chars) if chars.is_empty() => None,
            Ok(chars) => Some(format!(
                "Characters not in this font: {}",
                chars
                    .iter()
                    .map(|c| if *c == ' ' { '␣' } else { *c })
                    .map(String::from)
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            Err(error) => Some(format!("Cannot read the font: {error}")),
        };
        let error_color = theme::paint(self.theme.colors.error);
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
        match answer {
            None => self.dialog = Some(Dialog::AddText(state)),
            Some(AddTextAnswer::Cancel) => self.shell.cancel_text(),
            Some(AddTextAnswer::FontFile) => {
                let picked = self
                    .file_dialog()
                    .add_filter("TrueType fonts", &["ttf", "ttc"])
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(path) = picked {
                    match self.shell.add_font_file(&path) {
                        Ok(_) => {
                            state.faces = self
                                .shell
                                .font_faces()
                                .iter()
                                .map(|face| (FaceId::of(face), face.label()))
                                .collect();
                            let wanted = self
                                .shell
                                .font_faces()
                                .iter()
                                .find(|face| face.path == path)
                                .map(FaceId::of);
                            if wanted.is_some() {
                                state.face = wanted;
                            }
                        }
                        Err(error) => self.shell.say(error),
                    }
                }
                self.dialog = Some(Dialog::AddText(state));
            }
            Some(AddTextAnswer::Insert) => {
                let new = NewText {
                    text: state.text.clone(),
                    style: TextStyle {
                        face: state.face.clone(),
                        size: state.size.clamp(TEXT_SIZES.0, TEXT_SIZES.1),
                        color: Rgb::new(
                            f64::from(state.color[0]),
                            f64::from(state.color[1]),
                            f64::from(state.color[2]),
                        ),
                    },
                };
                let outcome = self.shell.add_text(state.at, &new);
                let failed = outcome.is_err();
                self.shell.report(outcome);
                if failed {
                    self.dialog = Some(Dialog::AddText(state));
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
        if self.dialog.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        for (wanted, action) in [
            (copy, Action::Copy),
            (cut, Action::Cut),
            (pressed, Action::Paste),
        ] {
            if wanted && self.enabled(action) {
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
            self.drop_files(files);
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

    /// Write the window's size down, for the next run.
    fn keep_window(&mut self, ctx: &egui::Context) {
        let (rect, maximized) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.inner_rect, viewport.maximized.unwrap_or(false))
        });
        let Some(rect) = rect else { return };
        // a maximized window keeps the size it had before, which the stored one still is
        let size = rect.size();
        let window = match (maximized, self.shell.store().window()) {
            (true, Some(old)) => WindowState {
                maximized: true,
                ..old
            },
            _ => WindowState {
                width: size.x,
                height: size.y,
                maximized,
            },
        };
        self.shell.store_mut().put_window(window);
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
        self.clipboard_keys(ctx);
        self.dropped_files(ctx);

        let colors = self.theme.colors;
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
        let has_tabs = !self.shell.docs().is_empty();
        let toolbars = egui::TopBottomPanel::top("toolbars")
            .frame(bar(Margin::symmetric(3, 2)))
            .show_separator_line(false)
            .show(ctx, |ui| match self.shell.mode() {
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
        if has_tabs && self.tabs_layout == TabsLayout::Vertical {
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
        self.retitle(ctx);

        if ctx.input(|input| input.viewport().close_requested()) {
            self.keep_window(ctx);
        }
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
