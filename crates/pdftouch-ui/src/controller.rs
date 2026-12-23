//! What the window does, without drawing it.
//!
//! The commands, the windows that wait for an answer and the rules that go with them live
//! here, and no window library is known: the interface (the iced front end)
//! shows [`Controller::shell`] and the [`Dialog`] that is open, and hands every press back.
//! What only the interface can do (fit the page to the window, go full screen, close) comes
//! out as an [`Effect`] for it to carry out.

use std::path::PathBuf;

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::Point as PagePoint;
use pdftouch_core::pagerange::PageSize;
use pdftouch_pdfium::FindOptions;
use pdftouch_settings::Setting;

use crate::action::Action;
use crate::newdialog::NewDocument;
use crate::pagedialog::{PageDialog, PageKind};
use crate::password::{PasswordDialog, Purpose};
use crate::printdialog::{Ended, PrintDialog};
use crate::printjob::{PrintRequest, PrintRun, Step};
use crate::shell::{
    FaceId, Mode, NewText, ObjectEdit, ObjectInfo, OpenError, Outcome, Pasted, Shell, TEXT_SIZES,
    TextStyle, Tool, is_image_file,
};
use crate::shellreg::{self, RegExe};
use crate::store::{Store, WindowState};
use crate::tabs::TabsLayout;
use crate::theme::{Theme, ThemeKind};
use crate::view::{self, Fit};

/// The picture file types the Open windows list.
pub const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];

/// The program's name, in the title bar and the About window.
pub const WINDOW_TITLE: &str = "PDF Touch+";

/// The icon attribution, kept in one place in the repository and shown in About.
pub const ICON_LICENSE: &str = include_str!("../../../assets/icons/LICENSE.txt");

/// Help > Shortcuts, word for word as Python's (`main_window.py > SHORTCUTS`, user's decision
/// 2026-12-10): the keys (bold) and what they do.
pub const SHORTCUT_ROWS: &[(&str, &str)] = &[
    (
        "F2",
        "Switch between View mode (reading) and Edit mode (changing the pages)",
    ),
    ("Alt + click", "Select the next object underneath"),
    (
        "Drag on empty space",
        "Select all objects inside the box (Ctrl / Shift: add to the selection)",
    ),
    (
        "Ctrl / Shift + click",
        "Add an object to the selection, or take it out",
    ),
    (
        "Drag a handle",
        "Resize the selected object (Shift on a corner: keep proportions)",
    ),
    (
        "Arrow keys",
        "Move the selected object(s) by 1 pt (Shift: 10 pt)",
    ),
    ("Tab / Shift+Tab", "Next / previous object"),
    ("Double-click, Enter, Ctrl+E", "Edit text"),
    (
        "Alt+1 / Alt+2",
        "Set the selected object to the background / foreground",
    ),
    (
        "Ctrl+V (image)",
        "Paste an image copied in another program; or drag an image file onto the window",
    ),
    ("Add Text", "Click on the page, then type the text"),
    ("Line / Rectangle", "Drag (Shift: 45\u{b0} steps / square)"),
    (
        "Alt+T / P / N / L",
        "First / previous / next / last page (also Ctrl+Home, PgUp, PgDn, End)",
    ),
    ("Alt+Del", "Delete the current page"),
    ("Ctrl+G", "Go to page"),
    ("Ctrl+R / Ctrl+Shift+R", "Rotate the page right / left"),
    (
        "Properties panel",
        "Double-click a value or press F2 to edit; changes apply by themselves",
    ),
];

/// A window that waits for an answer.
pub enum Dialog {
    /// Help > Shortcuts.
    Shortcuts,
    /// Help > About.
    About,
    /// File > New: a PDF page or a picture.
    New(Box<NewDocument>),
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
    /// Live mode: the assistant wants to write a file; Allow or Deny.
    Approve(pdftouch_mcp::Approval),
}

impl Dialog {
    /// The kind of window, as live mode's `ui_state` names it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
            Self::New(_) => "New",
            Self::Unsaved(_) => "Unsaved",
            Self::AddText(_) => "AddText",
            Self::EditObject(_) => "EditObject",
            Self::Color(_) => "Color",
            Self::Page(_) => "Page",
            Self::Settings(_) => "Settings",
            Self::Print(_) => "Print",
            Self::Password(_) => "Password",
            Self::Approve(_) => "Approve",
        }
    }
}

/// What the Settings window is showing.
pub struct SettingsState {
    /// Whether the Explorer entry is to be there.
    pub explorer: bool,
    /// Whether it was there when the window opened.
    pub was: bool,
    /// Whether the program is to be offered as a PDF viewer.
    pub viewer: bool,
    /// Whether it was offered when the window opened.
    pub viewer_was: bool,
    /// Where the strip of open documents is to sit.
    pub tabs: TabsLayout,
    /// The window's look.
    pub theme: ThemeKind,
    /// What went wrong the last time OK was pressed.
    pub error: Option<String>,
}

/// What the Edit Object window is showing.
pub struct EditObjectState {
    /// The object as it was when the window opened.
    pub info: ObjectInfo,
    /// The text being edited.
    pub text: String,
    /// The font size.
    pub size: f64,
    /// The fill colour, for an object that has one.
    pub fill: Option<[f32; 3]>,
    /// The stroke colour.
    pub stroke: Option<[f32; 3]>,
    /// The line width.
    pub width: f64,
    /// The opacity in percent.
    pub opacity: f64,
}

/// What the colour window is showing.
pub struct ColorState {
    /// Fill (`true`) or stroke.
    pub fill: bool,
    /// The colour being chosen, as bytes.
    pub color: [u8; 3],
}

/// What the Add Text window is showing.
pub struct AddText {
    /// The page point the text's top-left corner goes to.
    pub at: PagePoint,
    /// What has been typed.
    pub text: String,
    /// The fonts to choose from, with the names they are listed under.
    pub faces: Vec<(FaceId, String)>,
    /// The font chosen.
    pub face: Option<FaceId>,
    /// The size in points.
    pub size: f64,
    /// The colour.
    pub color: [f32; 3],
}

/// What was pressed in the Add Text window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddTextAnswer {
    /// Put the text on the page.
    Insert,
    /// Give it up.
    Cancel,
    /// Choose a font file.
    FontFile,
}

/// What the unsaved-changes question is being asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseTarget {
    /// One document.
    Document(usize),
    /// Every document.
    All,
    /// The program.
    Quit,
}

/// An answer to the unsaved-changes question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Save, then close.
    Save,
    /// Close and lose the changes.
    Discard,
    /// Close nothing.
    Cancel,
}

/// Something only the interface can do, asked for by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Fit the page to the window.
    Fit(Fit),
    /// Drop whatever the pointer was doing with the page.
    CancelPointer,
    /// Fill the screen, or give the old size back.
    ToggleFullScreen,
    /// Close the window; there is nothing left to ask.
    CloseWindow,
    /// The look changed: draw with the new colours and make the icons again.
    ThemeChanged,
}

/// An RGB colour as the three floats a colour box edits.
pub fn array_of(color: Rgb) -> [f32; 3] {
    [color.r as f32, color.g as f32, color.b as f32]
}

/// Three floats from a colour box as the colour the file is written with: four decimals.
pub fn rgb_of(color: [f32; 3]) -> Rgb {
    let round = |value: f32| (f64::from(value) * 10_000.0).round() / 10_000.0;
    Rgb::new(round(color[0]), round(color[1]), round(color[2]))
}

/// The window's state and what its commands do.
pub struct Controller {
    /// The documents and the state they are shown with.
    pub shell: Shell,
    /// The window waiting for an answer, if any.
    pub dialog: Option<Dialog>,
    /// Locked files that were opened and have not been asked about yet.
    pub locked: Vec<PathBuf>,
    /// Whether the window may really close now.
    pub allow_close: bool,
    /// The title the window was last given.
    pub title: String,
    /// The look of the window.
    pub theme: Theme,
    /// Whether the thumbnails show (View > Page Thumbnails).
    pub show_thumbs: bool,
    /// Whether the pages follow each other in one scroll (View > Continuous Scrolling).
    pub continuous: bool,
    /// The assistant gate is switched on (the window starts or stops it; see `ai_gate`).
    pub ai_access: bool,
    /// What the gate says to the person (listening, port, token file, or why it cannot).
    pub ai_gate: String,
    /// The callers the person has allowed (`Agent::key`), kept between runs.
    pub ai_allowed: Vec<String>,
    /// Whether the property list shows (View > Property List).
    pub show_props: bool,
    /// The print job under way and how many sheets of how many are done.
    pub printing: Option<(PrintRun, usize, usize)>,
    /// Where the strip of open documents sits (Settings).
    pub tabs_layout: TabsLayout,
    /// Whether the page box of the status bar is to take the keyboard (Ctrl+G).
    pub focus_page_box: bool,
    /// Whether the search box is to take the keyboard (Ctrl+F).
    pub focus_find: bool,
    /// What Ctrl+F puts in the search box when the find bar is not open yet.
    pub find_seed: Option<String>,
    /// What is typed in the page box of the status bar.
    pub page_box: String,
    /// What is typed in the search box of the toolbar.
    pub find_text: String,
    /// How the search box is read: regular expression, letter case, whole words.
    pub find_options: FindOptions,
    /// Live mode: the user's answer to the assistant's write (job, allowed), for the MCP
    /// server to take ([`crate::live::Live`]).
    pub approval_answer: Option<(u64, bool)>,
    /// Live mode: whether an assistant is connected (the title says so).
    pub ai_connected: bool,
    /// What the interface is still to do.
    effects: Vec<Effect>,
}

/// The zoom percentages the status bar's zoom list offers.
pub const ZOOM_STEPS: [u32; 9] = [25, 50, 75, 100, 125, 150, 200, 300, 400];

impl Controller {
    /// A window with nothing open yet, set up from what the store remembers.
    pub fn new(store: Store) -> Self {
        let kind = ThemeKind::ALL
            .into_iter()
            .find(|kind| Some(kind.label()) == store.text(Setting::Theme).as_deref())
            .unwrap_or(ThemeKind::Light);
        let show_thumbs = store.flag(Setting::Thumbnails, true);
        let continuous = store.flag(Setting::Continuous, true);
        let ai_access = store.flag(Setting::AiAccess, true);
        let ai_allowed = store.list(Setting::AiAllowed);
        let tabs_layout = TabsLayout::from_label(store.text(Setting::Tabs).as_deref());
        let mut shell = Shell::with_store(store);
        // the window always opens for reading; the Edit button switches
        shell.set_mode(Mode::View);
        match crate::render::library_error() {
            Some(trouble) => shell.say(trouble),
            None => shell.say("Open a PDF with Ctrl+O, or start a new one with Ctrl+N."),
        }
        Self {
            shell,
            dialog: None,
            locked: Vec::new(),
            allow_close: false,
            title: WINDOW_TITLE.to_owned(),
            theme: kind.theme(),
            show_thumbs,
            continuous,
            ai_access,
            ai_gate: String::new(),
            ai_allowed,
            show_props: true,
            printing: None,
            tabs_layout,
            focus_page_box: false,
            focus_find: false,
            find_seed: None,
            page_box: String::new(),
            find_text: String::new(),
            find_options: FindOptions::default(),
            approval_answer: None,
            ai_connected: false,
            effects: Vec::new(),
        }
    }

    // ------------------------------------------------------------------ boxes and keys

    /// The zoom button's text.
    pub fn zoom_label(&self) -> String {
        let zoom = self.shell.zoom();
        if let Some(fitted) = self.shell.current().and_then(|open| open.fitted)
            && fitted.holds(zoom)
        {
            return fitted.fit.label().to_owned();
        }
        format!("{:.0}%", zoom * 100.0)
    }

    /// Pick a zoom from the list.
    pub fn zoom_percent(&mut self, percent: u32) {
        self.shell.set_zoom(f64::from(percent) / 100.0);
    }

    /// Enter in the zoom box: a fit by its name (handed back, since only the window knows its
    /// room) or a percentage such as `150`, `150%` or `62,5`; anything else is ignored and
    /// the box shows the zoom again.
    pub fn submit_zoom_box(&mut self, text: &str) -> Option<Fit> {
        let text = text.trim();
        if let Some(fit) = Fit::ALL
            .into_iter()
            .find(|fit| fit.label().eq_ignore_ascii_case(text))
        {
            return Some(fit);
        }
        let number = text.trim_end_matches('%').trim().replace(',', ".");
        if let Ok(percent) = number.parse::<f64>()
            && percent.is_finite()
        {
            self.shell.set_zoom(percent / 100.0);
        }
        None
    }

    /// The page box shows the page we are on (called while it is not being typed in).
    pub fn sync_page_box(&mut self) {
        let page = self.shell.current().map_or(0, |open| open.page);
        self.page_box = format!("{}", page + 1);
    }

    /// Enter in the page box: go to the page typed, or say what is allowed.
    pub fn submit_page_box(&mut self) {
        let count = self.shell.page_count();
        match self.page_box.trim().parse::<usize>() {
            Ok(number) if number >= 1 && number <= count => self.shell.go_page(number - 1),
            _ => self
                .shell
                .say(format!("Type a page number between 1 and {count}.")),
        }
    }

    /// Enter in the search box: search for what is typed, or when that is what was searched
    /// for already, step to the next hit (the previous one when `backwards`).
    pub fn submit_find(&mut self, backwards: bool) {
        let same = self.find_text.trim() == self.shell.find_query()
            && self.find_options == self.shell.find_options()
            && self.shell.find_progress().is_some();
        if same {
            self.shell.find_step(if backwards { -1 } else { 1 });
        } else {
            let text = self.find_text.clone();
            self.shell.find(&text, self.find_options);
        }
    }

    /// Close one document from its tab, asking first when it has unsaved changes.
    pub fn close_tab(&mut self, index: usize) {
        match self.shell.docs().get(index) {
            Some(open) if open.document.dirty() => {
                self.dialog = Some(Dialog::Unsaved(CloseTarget::Document(index)));
            }
            Some(_) => self.shell.close(index),
            None => {}
        }
    }

    /// Whether a toolbar button is shown pressed: the tool in hand, or a panel that is showing.
    pub fn tool_on(&self, action: Action) -> bool {
        (self.shell.tool() != Tool::Select && self.shell.tool().action() == action)
            || (action == Action::PropertyList && self.show_props)
            || (action == Action::PageThumbnails && self.show_thumbs)
    }

    /// Whether a switch command is on: `None` for a command that is not a switch.
    pub fn checked(&self, action: Action) -> Option<bool> {
        match action {
            Action::Filter(kind) => Some(!self.shell.hidden().contains(&kind)),
            Action::Theme(kind) => Some(self.theme.kind == kind),
            Action::PropertyList => Some(self.show_props),
            Action::PageThumbnails => Some(self.show_thumbs),
            Action::ContinuousScrolling => Some(self.continuous),
            Action::AiAccess => Some(self.ai_access),
            Action::EditMode => Some(self.shell.mode() == Mode::Edit),
            Action::HighlightFields => Some(self.shell.highlight_fields()),
            _ => None,
        }
    }

    /// Whether a command's keys are to be looked at: no window is waiting, the command is
    /// available, and the selection commands stay out of a text box that has the keyboard.
    pub fn shortcut_wanted(&mut self, action: Action, typing: bool) -> bool {
        if self.dialog.is_some() || !self.enabled(action) {
            return false;
        }
        let selecting = matches!(
            action,
            Action::SelectAll
                | Action::NextObject
                | Action::PreviousObject
                | Action::Deselect
                | Action::DeleteObject
        );
        !(selecting && typing)
    }

    /// What the interface is to do now; the list is emptied.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    // ------------------------------------------------------------------ files

    /// Files dropped on the window: a picture goes onto the page shown when that page can be
    /// edited (Edit mode, not read-only, no window waiting), anything else opens as it does
    /// from the command line.
    pub fn drop_files(&mut self, files: Vec<PathBuf>) {
        let (pictures, others): (Vec<_>, Vec<_>) =
            files.into_iter().partition(|path| is_image_file(path));
        // asked once: a picture opened by this drop takes none of the others
        let onto_page = self.dialog.is_none()
            && self.shell.current().is_some()
            && self.shell.mode() == Mode::Edit
            && self.shell.editable();
        for path in pictures {
            if onto_page {
                let outcome = self.shell.add_image_file(&path);
                self.shell.report(outcome);
            } else {
                self.open_one(path);
            }
        }
        self.open_files(others);
    }

    /// Open the files a person handed over: on the command line, or dropped on the window.
    pub fn open_files(&mut self, files: Vec<PathBuf>) {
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

    /// Open one file; a locked one waits in line for its password.
    pub fn open_one(&mut self, path: PathBuf) {
        match self.shell.open_with_password(&path, "") {
            Ok(said) => self.shell.say(said),
            Err(OpenError::Password) => self.locked.push(path),
            Err(error) => {
                let said = error.said(&path);
                self.shell.say(said);
            }
        }
    }

    /// A file window that starts in the folder the last file came from.
    pub fn file_dialog(&self) -> crate::filedialog::FileDialog {
        let dialog = crate::filedialog::FileDialog::new();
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

    /// Save the current document, asking for a name when it has none.
    pub fn save_current(&mut self, ask: bool) {
        let outcome = self.save_outcome(ask);
        self.shell.report(outcome);
    }

    /// The save itself, so the dialogs can use it too.
    pub fn save_outcome(&mut self, ask: bool) -> Outcome {
        let Some(open) = self.shell.current() else {
            return Err("No document is open.".to_owned());
        };
        let known = open.document.path().map(PathBuf::from);
        let target = match (ask, &known) {
            (false, Some(_)) => None,
            _ => {
                let mut dialog = crate::filedialog::FileDialog::new();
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
                } else if open.image.is_none() {
                    dialog = dialog.set_file_name(format!("{}.pdf", open.name()));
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

    // ------------------------------------------------------------------ commands

    /// Give the window another look.
    fn set_theme(&mut self, kind: ThemeKind) {
        if self.theme.kind == kind {
            return;
        }
        self.theme = kind.theme();
        self.shell
            .store_mut()
            .put_text(Setting::Theme, kind.label());
        self.effects.push(Effect::ThemeChanged);
    }

    /// Whether a command can be used right now.
    pub fn enabled(&mut self, action: Action) -> bool {
        if !action.ready() {
            return false;
        }
        // View mode is read-only: nothing that changes the document, pasting included; a
        // form filled in there can still be taken back
        let view = self.shell.mode() == Mode::View;
        if action.edits()
            && view
            && !(matches!(action, Action::Undo | Action::Redo) && self.shell.fillable())
        {
            return false;
        }
        if view && action == Action::Copy {
            return self.shell.has_text_selection();
        }
        if matches!(action, Action::HighlightFields | Action::ResetForm) {
            return self.shell.fillable();
        }
        if action == Action::Paste {
            return self.shell.current().is_some() && self.shell.can_paste();
        }
        if action == Action::AddImageClipboard {
            return self.shell.current().is_some() && self.shell.clipboard_has_image();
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
            Action::Theme(_)
            | Action::PageThumbnails
            | Action::ContinuousScrolling
            | Action::AiAccess
            | Action::ForgetAiAllowed => true,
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
            Action::NextDocument | Action::PreviousDocument => self.shell.docs().len() > 1,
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
            Action::EditObject => self.shell.selection().len() == 1,
            Action::SetToBackground | Action::SetToForeground => !self.shell.selection().is_empty(),
            Action::Ocr | Action::OcrInvisible => self.shell.ocr_problem().is_none(),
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
    pub fn perform(&mut self, action: Action) {
        match action {
            Action::New => self.open_new_dialog(),
            Action::Open => self.open_dialog(),
            Action::Close => match self.shell.current_index() {
                Some(index)
                    if self
                        .shell
                        .docs()
                        .get(index)
                        .is_some_and(|doc| doc.document.dirty()) =>
                {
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
            Action::Exit => self.effects.push(Effect::CloseWindow),
            Action::Undo => {
                self.shell.form_cancel();
                let outcome = self.shell.undo();
                self.shell.report(outcome);
            }
            Action::Redo => {
                self.shell.form_cancel();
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
            Action::FitWidth => self.effects.push(Effect::Fit(Fit::Width)),
            Action::FitPage => self.effects.push(Effect::Fit(Fit::Page)),
            // View mode: Ctrl+A selects the page's text, Tab goes from field to field
            Action::SelectAll if self.shell.mode() == Mode::View => self.shell.text_select_all(),
            Action::NextObject if self.shell.mode() == Mode::View => self.shell.form_step(false),
            Action::PreviousObject if self.shell.mode() == Mode::View => {
                self.shell.form_step(true);
            }
            Action::Deselect if self.shell.mode() == Mode::View => {
                self.shell.form_cancel();
                self.shell.text_clear();
                self.effects.push(Effect::CancelPointer);
            }
            Action::SelectAll => self.shell.select_all(),
            Action::NextObject => self.shell.step_selection(1),
            Action::PreviousObject => self.shell.step_selection(-1),
            Action::Deselect => {
                self.shell.deselect();
                self.effects.push(Effect::CancelPointer);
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
            Action::Copy if self.shell.mode() == Mode::View => {
                let outcome = self.shell.copy_text();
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
            Action::Ocr | Action::OcrInvisible => {
                let outcome = self.shell.ocr_selected(action == Action::OcrInvisible);
                self.shell.report(outcome);
            }
            Action::FillColor | Action::StrokeColor => {
                let fill = action == Action::FillColor;
                let start = self
                    .shell
                    .selected_color(fill)
                    .unwrap_or(Rgb::new(0.0, 0.0, 0.0));
                let [r, g, b] = array_of(start);
                let byte = |value: f32| (value * 255.0).round() as u8;
                self.dialog = Some(Dialog::Color(ColorState {
                    fill,
                    color: [byte(r), byte(g), byte(b)],
                }));
            }
            Action::SelectTool => self.pick_tool(Tool::Select),
            Action::AddText => self.pick_tool(Tool::Text),
            Action::AddLine => self.pick_tool(Tool::Line),
            Action::AddRectangle => self.pick_tool(Tool::Rectangle),
            Action::Filter(kind) => self.shell.toggle_kind(kind),
            Action::MakeAllSelectable => self.shell.show_all_kinds(),
            Action::FullScreen => self.effects.push(Effect::ToggleFullScreen),
            Action::NextDocument => self.shell.cycle(true),
            Action::PreviousDocument => self.shell.cycle(false),
            Action::Theme(kind) => self.set_theme(kind),
            Action::PropertyList => self.show_props = !self.show_props,
            Action::EditMode => {
                let next = match self.shell.mode() {
                    Mode::View => Mode::Edit,
                    Mode::Edit => Mode::View,
                };
                self.shell.set_mode(next);
                self.effects.push(Effect::CancelPointer);
            }
            Action::Find => {
                self.find_seed = self.shell.find_seed();
                self.focus_find = true;
            }
            Action::FindNext => self.shell.find_step(1),
            Action::FindPrevious => self.shell.find_step(-1),
            Action::HighlightFields => self.shell.toggle_highlight_fields(),
            Action::ResetForm => {
                let outcome = self.shell.reset_form();
                self.shell.report(outcome);
            }
            Action::PageThumbnails => {
                self.show_thumbs = !self.show_thumbs;
                let on = self.show_thumbs;
                self.shell.store_mut().put_flag(Setting::Thumbnails, on);
            }
            Action::ContinuousScrolling => {
                self.continuous = !self.continuous;
                let on = self.continuous;
                self.shell.store_mut().put_flag(Setting::Continuous, on);
            }
            Action::AiAccess => {
                self.ai_access = !self.ai_access;
                let on = self.ai_access;
                self.shell.store_mut().put_flag(Setting::AiAccess, on);
            }
            Action::ForgetAiAllowed => {
                self.ai_allowed.clear();
                self.shell
                    .store_mut()
                    .put_list(Setting::AiAllowed, Vec::new());
                self.shell
                    .say("AI permissions forgotten: assistants are asked again.");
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
            Action::PrintNow => self.print_now(),
            Action::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Action::About => self.dialog = Some(Dialog::About),
        }
    }

    /// Take a tool, and drop whatever the pointer was doing.
    pub fn pick_tool(&mut self, tool: Tool) {
        self.effects.push(Effect::CancelPointer);
        self.shell.set_tool(tool);
    }

    // ------------------------------------------------------------------ windows

    /// File > New: ask for a PDF page or a picture (the clipboard's picture is offered first).
    pub fn open_new_dialog(&mut self) {
        let clip = self.shell.clipboard_picture();
        self.dialog = Some(Dialog::New(Box::new(NewDocument::new(clip))));
    }

    /// A new, empty A4 document without asking anything: what a program (and a test) wants
    /// where File > New asks the person.
    pub fn new_blank(&mut self) {
        let outcome = self.shell.new_document(PageSize::A4);
        self.shell.report(outcome);
    }

    /// Open one of the Document menu's page windows.
    pub fn open_page_dialog(&mut self, kind: PageKind) {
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

    /// Windows that open by themselves: the text a click of the Text tool asked for, the
    /// object a double click wants to edit, the next locked file's password.
    pub fn open_wanted_dialogs(&mut self) {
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
        if self.printing.is_none() && self.dialog.is_none() && !self.locked.is_empty() {
            let path = self.locked.remove(0);
            let dialog = PasswordDialog::new(path, Purpose::Open);
            self.dialog = Some(Dialog::Password(Box::new(dialog)));
        }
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
    pub fn open_add_text(&mut self, at: PagePoint) {
        let faces: Vec<(FaceId, String)> = self
            .shell
            .font_faces()
            .iter()
            .map(|face| (FaceId::of(face), face.label()))
            .collect();
        let style = self.shell.text_style().clone();
        let face = self.shell.default_face();
        let color = array_of(style.color);
        self.dialog = Some(Dialog::AddText(Box::new(AddText {
            at,
            text: String::new(),
            faces,
            face,
            size: style.size,
            color,
        })));
    }

    /// What the Add Text window complains about, if anything: letters the font lacks, or a
    /// font that cannot be read.
    pub fn add_text_problem(&mut self, state: &AddText) -> Option<String> {
        let missing = match &state.face {
            Some(face) => self.shell.missing_chars(face, &state.text),
            None => Err("No font is available.".to_owned()),
        };
        match &missing {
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
        }
    }

    /// The Add Text window was answered; `None` while it is still open.
    pub fn answer_add_text(&mut self, mut state: Box<AddText>, answer: Option<AddTextAnswer>) {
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

    /// Open the Edit Object window for the selected object.
    pub fn open_edit_object(&mut self, info: ObjectInfo) {
        self.dialog = Some(Dialog::EditObject(Box::new(EditObjectState {
            text: info.text.clone().unwrap_or_default(),
            size: info.font_size.unwrap_or(12.0),
            fill: info.fill.map(array_of),
            stroke: info.stroke.map(array_of),
            width: info.line_width.unwrap_or(1.0),
            opacity: (info.opacity * 100.0).round(),
            info,
        })));
    }

    /// The Edit Object window was answered (`Some(true)` is OK); `None` while it is open.
    pub fn answer_edit_object(&mut self, state: Box<EditObjectState>, answer: Option<bool>) {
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

    /// The colour window was answered (`Some(true)` is OK); `None` while it is open.
    pub fn answer_color(&mut self, state: ColorState, answer: Option<bool>) {
        match answer {
            None => self.dialog = Some(Dialog::Color(state)),
            Some(false) => {}
            Some(true) => {
                let [r, g, b] = state.color;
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

    /// The names the unsaved-changes question lists.
    pub fn unsaved_names(&self, target: CloseTarget) -> Vec<String> {
        match target {
            CloseTarget::Document(index) => self
                .shell
                .docs()
                .get(index)
                .map(|open| vec![open.name()])
                .unwrap_or_default(),
            CloseTarget::All | CloseTarget::Quit => self.shell.unsaved(),
        }
    }

    /// The words of the unsaved-changes question: one name is asked about in a line, several
    /// are listed.
    pub fn unsaved_question(&self, target: CloseTarget) -> String {
        let names = self.unsaved_names(target);
        match names.as_slice() {
            [one] => format!("Save the changes to \"{one}\"?"),
            _ => {
                let list: Vec<String> = names.iter().map(|name| format!("• {name}")).collect();
                format!(
                    "Save the changes to these documents?
{}",
                    list.join(
                        "
"
                    )
                )
            }
        }
    }

    /// What the unsaved-changes question was answered with.
    pub fn answer_unsaved(&mut self, target: CloseTarget, answer: Answer) {
        self.dialog = None;
        match answer {
            Answer::Cancel => {}
            Answer::Save => {
                let indices: Vec<usize> = match target {
                    CloseTarget::Document(index) => vec![index],
                    CloseTarget::All | CloseTarget::Quit => self
                        .shell
                        .docs()
                        .iter()
                        .enumerate()
                        .filter(|(_, doc)| doc.document.dirty())
                        .map(|(index, _)| index)
                        .collect(),
                };
                for index in indices {
                    self.shell.switch_to(index);
                    let outcome = self.save_outcome(false);
                    let failed = outcome.is_err();
                    self.shell.report(outcome);
                    let still_dirty = self
                        .shell
                        .docs()
                        .get(index)
                        .is_none_or(|open| open.document.dirty());
                    if failed || still_dirty {
                        return; // the save was cancelled or failed: nothing is closed
                    }
                }
                self.finish_close(target);
            }
            Answer::Discard => self.finish_close(target),
        }
    }

    /// Close what the question was about, now that it is answered.
    fn finish_close(&mut self, target: CloseTarget) {
        match target {
            CloseTarget::Document(index) => self.shell.close(index),
            CloseTarget::All => self.shell.close_all(),
            CloseTarget::Quit => {
                self.shell.close_all();
                self.allow_close = true;
                self.effects.push(Effect::CloseWindow);
            }
        }
    }

    /// The window was asked to close. `true` when it is not to: there are unsaved changes
    /// to ask about first.
    pub fn close_requested(&mut self) -> bool {
        if self.allow_close {
            return false;
        }
        if self.shell.unsaved().is_empty() {
            self.allow_close = true;
            return false;
        }
        self.dialog = Some(Dialog::Unsaved(CloseTarget::Quit));
        true
    }

    // ------------------------------------------------------------------ printing

    /// File > Print / Print Setup & Preview.
    fn open_print(&mut self, setup: bool) {
        if let Some(dialog) = PrintDialog::new(&mut self.shell, setup) {
            self.dialog = Some(Dialog::Print(Box::new(dialog)));
        }
    }

    /// File > Print: every page once with the settings of last time, without a window.
    fn print_now(&mut self) {
        let Some(mut dialog) = PrintDialog::new(&mut self.shell, false) else {
            return;
        };
        let frame = dialog.begin_frame();
        if let Some(why) = dialog.print_refusal(&frame) {
            self.shell.say(why);
            return;
        }
        let ended = dialog.request(&frame.sheets);
        dialog.finish(&mut self.shell, &ended);
        match ended {
            Ended::Print(request) => self.start_print(*request),
            _ => self.shell.say(
                dialog
                    .message()
                    .unwrap_or("The document cannot be printed.")
                    .to_owned(),
            ),
        }
    }

    /// Begin a job; a printer that refuses it is told in the status bar.
    pub fn start_print(&mut self, request: PrintRequest) {
        let total = request.sheets.len();
        match PrintRun::start(request, None) {
            Ok(run) => self.printing = Some((run, 0, total)),
            Err(error) => self.shell.say(error),
        }
    }

    /// Stop the job under way.
    pub fn cancel_print(&mut self) {
        if let Some((run, _, _)) = self.printing.take() {
            run.cancel();
            self.shell.say("Printing was cancelled.");
        }
    }

    /// Print one more sheet of the job under way. `true` while there are more to come.
    pub fn step_print(&mut self) -> bool {
        let Some((run, _, _)) = self.printing.take() else {
            return false;
        };
        match run.step(&mut self.shell) {
            (Step::More(done, total), Some(run)) => {
                self.printing = Some((run, done, total));
                true
            }
            (Step::Failed(error), _) => {
                self.shell.say(error);
                false
            }
            (Step::Done(total), _) => {
                self.shell.say(if total == 1 {
                    "Printed 1 sheet.".to_owned()
                } else {
                    format!("Printed {total} sheets.")
                });
                false
            }
            (Step::More(..), None) => false,
        }
    }

    // ------------------------------------------------------------------ settings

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
            theme: self.theme.kind,
            error: None,
        }));
    }

    /// The Settings window was pressed: OK writes the registry when a box was changed.
    pub fn answer_settings(&mut self, mut state: SettingsState, ok: bool, cancel: bool) {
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
        self.set_theme(state.theme);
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

    // ------------------------------------------------------------------ window

    /// Write the window's size down, for the next run. `size` is the last one it had while
    /// not maximized (logical pixels).
    pub fn keep_window(&mut self, size: (f32, f32), maximized: bool) {
        let window = WindowState {
            width: size.0.clamp(WindowState::MIN.0, WindowState::MAX),
            height: size.1.clamp(WindowState::MIN.1, WindowState::MAX),
            maximized,
        };
        self.shell.store_mut().put_window(window);
    }

    /// Remember a caller the person allowed.
    pub fn allow_ai(&mut self, key: &str) {
        if !self.ai_allowed.iter().any(|known| known == key) {
            self.ai_allowed.push(key.to_owned());
            let list = self.ai_allowed.clone();
            self.shell.store_mut().put_list(Setting::AiAllowed, list);
        }
    }

    /// Store the `AI Access` switch (the window turns it off when the gate cannot start).
    pub fn set_flag_ai_access(&mut self, on: bool) {
        self.shell.store_mut().put_flag(Setting::AiAccess, on);
    }

    /// The title the window is to have (the document's, marked while an assistant is connected).
    pub fn window_title(&self) -> String {
        let mut title = self.shell.title();
        if self.ai_connected {
            title.push_str(" - AI connected");
        }
        title
    }

    /// The title the window is to have, when it is not the one it has.
    pub fn new_title(&mut self) -> Option<String> {
        let title = self.window_title();
        if title == self.title {
            return None;
        }
        self.title = title.clone();
        Some(title)
    }
}
