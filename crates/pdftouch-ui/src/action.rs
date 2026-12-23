//! Every command the interface can carry out, as data.
//!
//! An action knows its label, its tooltip, the keys that reach it and — until the whole
//! interface is written — which stage brings its code. Nothing here draws anything, so
//! the menu bar, the shortcut table and the Help > Shortcuts window are all read off the
//! same list and cannot drift apart.
//!
//! The labels are the Python original's, with the `&` mnemonics taken out: the menu bar
//! marks its titles' letters itself (`menu::mnemonic`).

use pdftouch_core::kinds::Kind;

use crate::theme::ThemeKind;

/// A command of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    // ---- File
    /// A new, empty document.
    New,
    /// Open a PDF from disk.
    Open,
    /// Forget the files opened before.
    ClearRecent,
    /// Close the current document.
    Close,
    /// Close every open document.
    CloseAll,
    /// Write the document back to its file.
    Save,
    /// Write the document to a file of another name.
    SaveAs,
    /// Choose the print settings and see how the pages fall on the paper.
    PrintSetup,
    /// Open the Print window: the settings and the preview.
    Print,
    /// Print at once with the settings of last time, no window.
    PrintNow,
    /// The program's settings.
    Settings,
    /// Leave the program.
    Exit,

    // ---- Edit
    /// Take back the last change.
    Undo,
    /// Do the change that was taken back again.
    Redo,
    /// Cut the selected objects.
    Cut,
    /// Copy the selected objects.
    Copy,
    /// Paste what was cut or copied.
    Paste,
    /// Delete the selected objects.
    DeleteObject,
    /// Select every object of the page.
    SelectAll,
    /// Select the object after the selected one.
    NextObject,
    /// Select the object before the selected one.
    PreviousObject,
    /// Select nothing.
    Deselect,

    // ---- Object
    /// Stop adding objects and select instead.
    SelectTool,
    /// Add text where the page is clicked.
    AddText,
    /// Draw a line.
    AddLine,
    /// Draw a rectangle.
    AddRectangle,
    /// Add an image from a file.
    AddImageFile,
    /// Add the image on the clipboard.
    AddImageClipboard,
    /// Edit the selected object in the properties panel.
    EditObject,
    /// Set the fill colour of the selected objects.
    FillColor,
    /// Set the stroke colour of the selected objects.
    StrokeColor,
    /// Draw the selected object behind everything else.
    SetToBackground,
    /// Draw the selected object on top of everything else.
    SetToForeground,
    /// Read the text in the selected image and write it on the page where it is.
    Ocr,
    /// Read the text in the selected image and put it under the image, unseen but searchable.
    OcrInvisible,

    // ---- Document
    /// Go to the first page.
    FirstPage,
    /// Go to the page before this one.
    PreviousPage,
    /// Go to the page after this one.
    NextPage,
    /// Go to the last page.
    LastPage,
    /// Type a page number to go to.
    GoToPage,
    /// Put an empty page after this one.
    InsertPage,
    /// Delete the current page.
    DeletePage,
    /// Take pages out of another PDF.
    ImportPages,
    /// Save the chosen pages as a new PDF file.
    ExportPages,
    /// Page size, orientation and rotation.
    Layout,
    /// Delete a range of pages.
    DeletePages,
    /// Put a copy of the current page after it.
    DuplicatePage,
    /// Move the current page somewhere else.
    MovePage,
    /// Turn the current page a quarter clockwise.
    RotateRight,
    /// Turn the current page a quarter counterclockwise.
    RotateLeft,
    /// Turn a range of pages.
    RotatePages,

    // ---- View
    /// Show the page larger.
    ZoomIn,
    /// Show the page smaller.
    ZoomOut,
    /// Show the page at its own size.
    ActualSize,
    /// Fit the page's width into the window.
    FitWidth,
    /// Fit the whole page into the window.
    FitPage,
    /// Let the pages follow each other while scrolling.
    ContinuousScrolling,
    /// Let an assistant in a browser or another program use the open documents (a local HTTP
    /// gate on this computer, protected by a token).
    AiAccess,
    /// Forget which assistants were allowed; each is asked again the next time.
    ForgetAiAllowed,
    /// Show or hide the properties panel.
    PropertyList,
    /// Show or hide the page thumbnails.
    PageThumbnails,
    /// Switch between reading (View mode) and editing (Edit mode).
    EditMode,
    /// Go to the search box.
    Find,
    /// Show the next place the searched text is.
    FindNext,
    /// Show the previous place the searched text is.
    FindPrevious,
    /// Paint the form fields pale blue (a red edge on the required ones still empty).
    HighlightFields,
    /// Give every form field its first value back.
    ResetForm,
    /// Give the window this look.
    Theme(ThemeKind),

    // ---- Filter
    /// Whether this kind of object can be selected.
    Filter(Kind),
    /// Open this one of the recent files again (counted from the newest).
    OpenRecent(usize),
    /// Let every kind of object be selected again.
    MakeAllSelectable,

    // ---- Window
    /// Fill the screen with the window.
    FullScreen,
    /// Show the next open document's tab (the first after the last).
    NextDocument,
    /// Show the previous open document's tab (the last before the first).
    PreviousDocument,

    // ---- Help
    /// The list of keyboard shortcuts.
    Shortcuts,
    /// What this program is, and whose icons it uses.
    About,
}

/// Where a command's code lives.
///
/// The interface is written in stages, and a stage ends with a program that really does
/// what it offers. A command whose code is still to come is shown greyed out, saying in
/// its tooltip which stage brings it, rather than being left out of the menu: the menu is
/// the plan of the program, and a greyed entry that says when it will work is better than
/// an entry that looks ready and does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Availability {
    /// The command works now.
    Ready,
    /// The command arrives with this stage.
    Stage(Stage),
}

/// A stage of the interface still to be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stage {
    /// B2 — the page view: drawing, zoom, selection.
    PageView,
    /// B3 — the panels: properties, thumbnails.
    Panels,
    /// B4 — editing and its dialogs.
    Editing,
    /// B5 — the settings.
    Settings,
}

impl Stage {
    /// The stage's name, as the documents call it.
    pub fn name(self) -> &'static str {
        match self {
            Self::PageView => "B2",
            Self::Panels => "B3",
            Self::Editing => "B4",
            Self::Settings => "B5",
        }
    }

    /// What the stage brings, for the tooltip of a command that is not here yet.
    pub fn what(self) -> &'static str {
        match self {
            Self::PageView => "the page view",
            Self::Panels => "the panels",
            Self::Editing => "editing",
            Self::Settings => "the settings",
        }
    }
}

/// A key on the keyboard, as far as a shortcut is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// The letter A.
    A,
    /// The letter C.
    C,
    /// The letter D.
    D,
    /// The letter E.
    E,
    /// The letter F.
    F,
    /// The letter G.
    G,
    /// The letter I.
    I,
    /// The letter K.
    K,
    /// The letter L.
    L,
    /// The letter M.
    M,
    /// The letter N.
    N,
    /// The letter O.
    O,
    /// The letter P.
    P,
    /// The letter Q.
    Q,
    /// The letter R.
    R,
    /// The letter S.
    S,
    /// The letter T.
    T,
    /// The letter V.
    V,
    /// The letter W.
    W,
    /// The letter X.
    X,
    /// The letter Y.
    Y,
    /// The letter Z.
    Z,
    /// The digit 0.
    Num0,
    /// The digit 1.
    Num1,
    /// The digit 2.
    Num2,
    /// The plus key.
    Plus,
    /// The minus key.
    Minus,
    /// The Delete key.
    Delete,
    /// The Home key.
    Home,
    /// The End key.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// The Tab key.
    Tab,
    /// The Escape key.
    Escape,
    /// F1.
    F1,
    /// F2.
    F2,
    /// F3.
    F3,
    /// F4.
    F4,
    /// F11.
    F11,
}

impl Key {
    /// How the key is written in a shortcut.
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::I => "I",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Num0 => "0",
            Self::Num1 => "1",
            Self::Num2 => "2",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Delete => "Del",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PgUp",
            Self::PageDown => "PgDn",
            Self::Tab => "Tab",
            Self::Escape => "Esc",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F11 => "F11",
        }
    }
}

/// A key with the modifiers held with it.
///
/// Named fields rather than three loose booleans: the sixth invariant asks for it, and
/// the constructors read as what they are at the call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    /// Whether Ctrl is held.
    pub ctrl: bool,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether Alt is held.
    pub alt: bool,
    /// The key itself.
    pub key: Key,
}

impl Chord {
    /// The key on its own.
    pub const fn plain(key: Key) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        }
    }

    /// Ctrl and the key.
    pub const fn ctrl(key: Key) -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            key,
        }
    }

    /// Ctrl, Shift and the key.
    pub const fn ctrl_shift(key: Key) -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            key,
        }
    }

    /// Shift and the key.
    pub const fn shift(key: Key) -> Self {
        Self {
            ctrl: false,
            shift: true,
            alt: false,
            key,
        }
    }

    /// Ctrl, Alt and the key.
    pub const fn ctrl_alt(key: Key) -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: true,
            key,
        }
    }

    /// Alt and the key.
    pub const fn alt(key: Key) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: true,
            key,
        }
    }

    /// How the shortcut is written next to a menu entry, as in `Ctrl+Shift+S`.
    pub fn label(self) -> String {
        let mut text = String::new();
        if self.ctrl {
            text.push_str("Ctrl+");
        }
        if self.alt {
            text.push_str("Alt+");
        }
        if self.shift {
            text.push_str("Shift+");
        }
        text.push_str(self.key.label());
        text
    }
}

/// The kinds of object the filter menu lists, in the Python original's order.
pub const FILTER_KINDS: [Kind; 5] = [
    Kind::Text,
    Kind::Image,
    Kind::Path,
    Kind::Shading,
    Kind::Form,
];

impl Action {
    /// Every action the menu bar holds, each one once.
    pub fn all() -> Vec<Action> {
        let mut all: Vec<Action> = crate::menu::Menu::ALL
            .iter()
            .flat_map(|menu| menu.commands())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The text the menu entry shows.
    pub fn label(self) -> String {
        match self {
            Self::Filter(kind) => kind.label().to_owned(),
            Self::Theme(kind) => kind.label().to_owned(),
            other => other.plain_label().to_owned(),
        }
    }

    /// The label of every action but [`Action::Filter`], whose label is its kind's.
    fn plain_label(self) -> &'static str {
        match self {
            Self::New => "New…",
            Self::Open => "Open…",
            Self::ClearRecent => "Clear Recent Files",
            Self::Close => "Close",
            Self::CloseAll => "Close All",
            Self::Save => "Save",
            Self::SaveAs => "Save As…",
            Self::PrintSetup => "Print Setup…",
            Self::Print => "Print Preview…",
            Self::PrintNow => "Print",
            Self::Settings => "Settings…",
            Self::Exit => "Exit",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::DeleteObject => "Delete Object",
            Self::SelectAll => "Select All Objects",
            Self::NextObject => "Next Object",
            Self::PreviousObject => "Previous Object",
            Self::Deselect => "Deselect",
            Self::SelectTool => "Select Tool",
            Self::AddText => "Add Text",
            Self::AddLine => "Line",
            Self::AddRectangle => "Rectangle",
            Self::AddImageFile => "From File…",
            Self::AddImageClipboard => "From Clipboard",
            Self::EditObject => "Edit Object",
            Self::FillColor => "Fill Color…",
            Self::StrokeColor => "Stroke Color…",
            Self::SetToBackground => "Set to Background",
            Self::SetToForeground => "Set to Foreground",
            Self::Ocr => "OCR",
            Self::OcrInvisible => "OCR (invisible text)",
            Self::FirstPage => "First Page",
            Self::PreviousPage => "Previous Page",
            Self::NextPage => "Next Page",
            Self::LastPage => "Last Page",
            Self::GoToPage => "Go to Page…",
            Self::InsertPage => "Insert Page",
            Self::DeletePage => "Delete Page",
            Self::ImportPages => "Import Page(s)",
            Self::ExportPages => "Export Page(s)",
            Self::Layout => "Layout",
            Self::DeletePages => "Delete Pages…",
            Self::DuplicatePage => "Duplicate Page",
            Self::MovePage => "Move Page…",
            Self::RotateRight => "Rotate Right",
            Self::RotateLeft => "Rotate Left",
            Self::RotatePages => "Rotate Pages…",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::ActualSize => "Actual Size",
            Self::FitWidth => "Fit Width",
            Self::FitPage => "Fit Page",
            Self::ContinuousScrolling => "Continuous Scrolling",
            Self::AiAccess => "AI Access",
            Self::ForgetAiAllowed => "Forget AI Permissions",
            Self::PropertyList => "Property List",
            Self::PageThumbnails => "Page Thumbnails",
            Self::EditMode => "Edit Mode",
            Self::Find => "Find…",
            Self::FindNext => "Find Next",
            Self::FindPrevious => "Find Previous",
            Self::HighlightFields => "Highlight Fields",
            Self::ResetForm => "Reset Form",
            Self::Filter(_) => "Filter",
            Self::OpenRecent(_) => "Recent file",
            Self::Theme(_) => "Theme",
            Self::MakeAllSelectable => "Make All Selectable",
            Self::FullScreen => "Full Screen",
            Self::NextDocument => "Next Document",
            Self::PreviousDocument => "Previous Document",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }

    /// The short text a toolbar button shows.
    ///
    /// The toolbar is drawn with text until the FatCow icon files are in
    /// `assets/icons/`; a button then shows its icon and keeps this as its tooltip.
    pub fn short_label(self) -> String {
        match self {
            Self::SaveAs => "Save as".to_owned(),
            Self::AddImageFile => "Image".to_owned(),
            Self::AddImageClipboard => "Paste image".to_owned(),
            Self::AddText => "Text".to_owned(),
            Self::AddLine => "Line".to_owned(),
            Self::AddRectangle => "Rect".to_owned(),
            Self::SelectTool => "Select".to_owned(),
            Self::EditObject => "Edit".to_owned(),
            Self::FillColor => "Fill".to_owned(),
            Self::StrokeColor => "Stroke".to_owned(),
            Self::DeleteObject => "Delete".to_owned(),
            Self::ZoomIn => "Zoom +".to_owned(),
            Self::ZoomOut => "Zoom −".to_owned(),
            Self::ActualSize => "100%".to_owned(),
            Self::FitPage => "Fit page".to_owned(),
            Self::FitWidth => "Fit width".to_owned(),
            Self::InsertPage => "Insert".to_owned(),
            Self::DeletePage => "Del page".to_owned(),
            Self::ImportPages => "Import".to_owned(),
            Self::ExportPages => "Export".to_owned(),
            Self::DuplicatePage => "Duplicate".to_owned(),
            Self::MovePage => "Move".to_owned(),
            Self::RotateLeft => "Rotate ↺".to_owned(),
            Self::RotateRight => "Rotate ↻".to_owned(),
            Self::PropertyList => "Props".to_owned(),
            Self::PageThumbnails => "Thumbs".to_owned(),
            Self::HighlightFields => "Highlight".to_owned(),
            Self::ResetForm => "Reset form".to_owned(),
            other => other.label().trim_end_matches('…').to_owned(),
        }
    }

    /// The line shown while the mouse rests on the entry.
    pub fn tip(self) -> String {
        match self {
            Self::New => "New PDF page or image".to_owned(),
            Self::Open => "Open a PDF file".to_owned(),
            Self::Save => "Write the document back to its file".to_owned(),
            Self::SaveAs => "Write the document to another file".to_owned(),
            Self::InsertPage => "Put an empty page of this size after the current one".to_owned(),
            Self::DeletePage => "Delete the current page".to_owned(),
            Self::DuplicatePage => "Put a copy of the current page after it".to_owned(),
            Self::RotateRight => "Rotate the current page 90° clockwise".to_owned(),
            Self::RotateLeft => "Rotate the current page 90° counterclockwise".to_owned(),
            Self::GoToPage => "Type a page number in the status bar".to_owned(),
            Self::SetToBackground => "Draw the selected objects behind everything else".to_owned(),
            Self::SetToForeground => {
                "Draw the selected objects on top of everything else".to_owned()
            }
            Self::Filter(kind) => format!("Whether a {} may be selected", kind.label()),
            Self::OpenRecent(_) => "Open this file again".to_owned(),
            Self::ClearRecent => "Forget the recent files".to_owned(),
            Self::Theme(kind) => format!("Use the {} theme", kind.label().to_lowercase()),
            Self::EditMode => {
                "Switch between reading (View mode) and editing (Edit mode)".to_owned()
            }
            Self::Ocr => "Read the text in the selected image".to_owned(),
            Self::OcrInvisible => {
                "Read the text in the selected image and keep it as invisible, searchable text"
                    .to_owned()
            }
            Self::Find => "Search the document's text".to_owned(),
            Self::FindNext => "Show the next place the text is".to_owned(),
            Self::FindPrevious => "Show the previous place the text is".to_owned(),
            Self::HighlightFields => {
                "Paint the fields of the form pale blue; required empty fields get a red edge"
                    .to_owned()
            }
            Self::ResetForm => {
                "Give every field of the form its first value back (Undo takes it back)".to_owned()
            }
            Self::NextDocument => "Show the next open document".to_owned(),
            Self::PreviousDocument => "Show the previous open document".to_owned(),
            Self::PrintNow => "Print all pages at once with the last settings".to_owned(),
            Self::PrintSetup => {
                "Choose the print settings and see how the pages fall on the paper".to_owned()
            }
            other => other.label(),
        }
    }

    /// What the mouse resting on a command shows: what it does, or which stage brings it.
    pub fn hover_tip(self) -> String {
        match self.availability() {
            Availability::Ready => self.tip(),
            Availability::Stage(stage) => format!(
                "{} — comes with stage {} ({})",
                self.tip(),
                stage.name(),
                stage.what()
            ),
        }
    }

    /// The arrow a page button is drawn with.
    pub fn arrow(self) -> &'static str {
        match self {
            Self::FirstPage => "|<",
            Self::PreviousPage => "<",
            Self::NextPage => ">",
            Self::LastPage => ">|",
            _ => "",
        }
    }

    /// The keys that reach the command; the first one is the one menus show.
    pub fn shortcuts(self) -> &'static [Chord] {
        match self {
            Self::New => const { &[Chord::ctrl(Key::N)] },
            Self::Open => const { &[Chord::ctrl(Key::O)] },
            Self::Close => const { &[Chord::ctrl(Key::F4), Chord::ctrl(Key::W)] },
            Self::CloseAll => const { &[Chord::ctrl_shift(Key::W)] },
            Self::Save => const { &[Chord::ctrl(Key::S)] },
            Self::SaveAs => const { &[Chord::ctrl_shift(Key::S)] },
            Self::Print => const { &[Chord::ctrl(Key::P)] },
            Self::Exit => const { &[Chord::ctrl(Key::Q)] },
            Self::Undo => const { &[Chord::ctrl(Key::Z)] },
            Self::Redo => const { &[Chord::ctrl(Key::Y), Chord::ctrl_shift(Key::Z)] },
            Self::Cut => const { &[Chord::ctrl(Key::X)] },
            Self::Copy => const { &[Chord::ctrl(Key::C)] },
            Self::Paste => const { &[Chord::ctrl(Key::V)] },
            Self::DeleteObject => const { &[Chord::plain(Key::Delete)] },
            Self::SelectAll => const { &[Chord::ctrl(Key::A)] },
            Self::NextObject => const { &[Chord::plain(Key::Tab)] },
            Self::PreviousObject => const { &[Chord::shift(Key::Tab)] },
            Self::Deselect => const { &[Chord::plain(Key::Escape)] },
            Self::EditObject => const { &[Chord::ctrl(Key::M), Chord::ctrl(Key::E)] },
            Self::AddText => const { &[Chord::ctrl(Key::T)] },
            Self::SetToBackground => const { &[Chord::alt(Key::Num1)] },
            Self::SetToForeground => const { &[Chord::alt(Key::Num2)] },
            Self::FirstPage => const { &[Chord::alt(Key::T), Chord::ctrl(Key::Home)] },
            Self::PreviousPage => const { &[Chord::alt(Key::P), Chord::ctrl(Key::PageUp)] },
            Self::NextPage => const { &[Chord::alt(Key::N), Chord::ctrl(Key::PageDown)] },
            Self::LastPage => const { &[Chord::alt(Key::L), Chord::ctrl(Key::End)] },
            Self::GoToPage => const { &[Chord::ctrl(Key::G)] },
            Self::InsertPage => const { &[Chord::ctrl_shift(Key::N)] },
            Self::DeletePage => const { &[Chord::alt(Key::Delete)] },
            Self::ImportPages => const { &[Chord::ctrl_shift(Key::I)] },
            Self::Layout => const { &[Chord::ctrl_shift(Key::P)] },
            Self::DeletePages => const { &[Chord::ctrl_shift(Key::D)] },
            Self::RotateRight => const { &[Chord::ctrl(Key::R)] },
            Self::RotateLeft => const { &[Chord::ctrl_shift(Key::R)] },
            Self::ZoomIn => const { &[Chord::ctrl(Key::Plus)] },
            Self::ZoomOut => const { &[Chord::ctrl(Key::Minus)] },
            Self::ActualSize => const { &[Chord::ctrl(Key::Num0)] },
            Self::FitPage => const { &[Chord::ctrl(Key::Num1)] },
            Self::FitWidth => const { &[Chord::ctrl(Key::Num2)] },
            Self::PropertyList => const { &[Chord::plain(Key::F4)] },
            Self::PageThumbnails => const { &[Chord::plain(Key::F3)] },
            Self::EditMode => const { &[Chord::plain(Key::F2)] },
            Self::Find => const { &[Chord::ctrl(Key::F)] },
            Self::FindNext => const { &[Chord::ctrl_shift(Key::G), Chord::ctrl(Key::K)] },
            Self::FindPrevious => const { &[Chord::ctrl_alt(Key::G), Chord::ctrl_shift(Key::K)] },
            Self::FullScreen => const { &[Chord::plain(Key::F11)] },
            Self::NextDocument => const { &[Chord::ctrl(Key::Tab)] },
            Self::PreviousDocument => const { &[Chord::ctrl_shift(Key::Tab)] },
            Self::Shortcuts => const { &[Chord::plain(Key::F1)] },
            _ => &[],
        }
    }

    /// Which stage brings the command, or that it is here.
    pub fn availability(self) -> Availability {
        use Availability::Ready;
        match self {
            Self::New
            | Self::Open
            | Self::Close
            | Self::CloseAll
            | Self::Save
            | Self::SaveAs
            | Self::Exit
            | Self::Undo
            | Self::Redo
            | Self::FirstPage
            | Self::PreviousPage
            | Self::NextPage
            | Self::LastPage
            | Self::GoToPage
            | Self::InsertPage
            | Self::DeletePage
            | Self::DuplicatePage
            | Self::RotateRight
            | Self::RotateLeft
            | Self::FullScreen
            | Self::NextDocument
            | Self::PreviousDocument
            | Self::Shortcuts
            | Self::About
            | Self::ZoomIn
            | Self::ZoomOut
            | Self::ActualSize
            | Self::FitWidth
            | Self::FitPage
            | Self::SelectAll
            | Self::NextObject
            | Self::PreviousObject
            | Self::Deselect
            | Self::Filter(_)
            | Self::OpenRecent(_)
            | Self::ClearRecent
            | Self::Settings
            | Self::Theme(_)
            | Self::SelectTool
            | Self::AddText
            | Self::AddLine
            | Self::AddRectangle
            | Self::DeleteObject
            | Self::Cut
            | Self::Copy
            | Self::Paste
            | Self::AddImageFile
            | Self::AddImageClipboard
            | Self::DeletePages
            | Self::RotatePages
            | Self::MovePage
            | Self::ImportPages
            | Self::ExportPages
            | Self::Layout
            | Self::EditObject
            | Self::FillColor
            | Self::StrokeColor
            | Self::SetToBackground
            | Self::SetToForeground
            | Self::Ocr
            | Self::OcrInvisible
            | Self::PropertyList
            | Self::PageThumbnails
            | Self::ContinuousScrolling
            | Self::AiAccess
            | Self::ForgetAiAllowed
            | Self::EditMode
            | Self::Find
            | Self::FindNext
            | Self::FindPrevious
            | Self::HighlightFields
            | Self::ResetForm
            | Self::PrintSetup
            | Self::Print
            | Self::PrintNow
            | Self::MakeAllSelectable => Ready,
        }
    }

    /// Whether the command changes the document or its objects. View mode switches these
    /// off; reading, searching, moving through the pages and printing stay.
    pub fn edits(self) -> bool {
        matches!(
            self,
            Self::Undo
                | Self::Redo
                | Self::Cut
                | Self::Paste
                | Self::DeleteObject
                | Self::SelectTool
                | Self::AddText
                | Self::AddLine
                | Self::AddRectangle
                | Self::AddImageFile
                | Self::AddImageClipboard
                | Self::EditObject
                | Self::FillColor
                | Self::StrokeColor
                | Self::SetToBackground
                | Self::SetToForeground
                | Self::Ocr
                | Self::OcrInvisible
                | Self::InsertPage
                | Self::DeletePage
                | Self::ImportPages
                | Self::Layout
                | Self::DeletePages
                | Self::DuplicatePage
                | Self::MovePage
                | Self::RotateRight
                | Self::RotateLeft
                | Self::RotatePages
        )
    }

    /// The command's name for the MCP tool `run_action`: its variant in `snake_case`, with the
    /// value it carries (`zoom_in`, `theme_dark`, `filter_text`, `open_recent_0`). An outside
    /// format, read back by [`Self::from_mcp_name`] and nowhere kept as a key.
    pub fn mcp_name(self) -> String {
        let debug = format!("{self:?}");
        let mut name = String::with_capacity(debug.len() + 4);
        let mut last = '_';
        for character in debug.chars() {
            let character = if character.is_alphanumeric() {
                character
            } else {
                '_'
            };
            if character.is_uppercase() && last != '_' {
                name.push('_');
            }
            if character == '_' && last == '_' {
                continue;
            }
            name.extend(character.to_lowercase());
            last = character;
        }
        name.trim_end_matches('_').to_owned()
    }

    /// The command of an MCP name, among the menu's commands.
    pub fn from_mcp_name(name: &str) -> Option<Action> {
        Self::all()
            .into_iter()
            .find(|action| action.mcp_name() == name)
    }

    /// Why the command cannot be run by the assistant through `run_action`, when it cannot: it
    /// opens a window that waits for an answer, writes a file, or ends the program. The MCP
    /// tools do these with arguments instead (principle 6).
    pub fn live_refusal(self) -> Option<&'static str> {
        Some(match self {
            Self::Open | Self::OpenRecent(_) => "it opens a file chooser; use open_document",
            Self::New => "use new_document",
            Self::Save | Self::SaveAs => "it writes a file; use save or save_as",
            Self::ExportPages => "it writes a file; use export_pages",
            Self::ImportPages => "it opens a window; use import_pages",
            Self::InsertPage => "it opens a window; use insert_pages",
            Self::Close | Self::CloseAll | Self::Exit => {
                "it may ask about unsaved changes; use close_document"
            }
            Self::Print | Self::PrintSetup => "printing opens a window; ask the user to print",
            Self::PrintNow => "it prints on paper; ask the user to print",
            Self::Settings | Self::Shortcuts | Self::About => "it opens a window",
            Self::Layout
            | Self::DeletePages
            | Self::RotatePages
            | Self::MovePage
            | Self::GoToPage => "it opens a window; use the page tools",
            Self::AddImageFile => "it opens a file chooser; use add_image",
            Self::EditObject | Self::FillColor | Self::StrokeColor => {
                "it opens a window; use edit_text, set_style or set_opacity"
            }
            _ => return None,
        })
    }

    /// Whether the command's code is here.
    pub fn ready(self) -> bool {
        self.availability() == Availability::Ready
    }

    /// The FatCow icon this command is drawn with, in the toolbar and in the menus.
    ///
    /// The names are the Python original's, which are the file names of the Farm-Fresh
    /// set in `assets/icons/` (`<name>-16.png` and `<name>-24.png`, compiled in by
    /// `icons_data.rs`). A command without one is drawn as text.
    pub fn icon(self) -> Option<&'static str> {
        Some(match self {
            Self::New => "page_white",
            Self::Open => "folder",
            Self::Save => "diskette",
            Self::SaveAs => "disk_multiple",
            Self::Print | Self::PrintNow => "printer",
            Self::Undo => "arrow_undo",
            Self::Redo => "arrow_redo",
            Self::Cut => "cut",
            Self::Copy => "page_copy",
            Self::Paste => "paste_plain",
            Self::DeleteObject => "cross",
            Self::SelectTool => "cursor",
            Self::AddText => "text_add",
            Self::AddImageFile => "picture_add",
            Self::AddImageClipboard => "paste_plain",
            Self::AddLine => "draw_line",
            Self::AddRectangle => "shape_square",
            Self::EditObject => "text_edit",
            Self::FillColor => "paintcan",
            Self::StrokeColor => "paintbrush",
            Self::Layout => "page_size",
            Self::InsertPage => "page_white_add",
            Self::ImportPages => "page_white_acrobat",
            Self::DeletePage => "page_delete",
            Self::DuplicatePage => "page_white_copy",
            Self::MovePage => "page_go",
            Self::ExportPages => "document_export",
            Self::RotateRight => "shape_rotate_clockwise",
            Self::RotateLeft => "shape_rotate_anticlockwise",
            Self::ZoomIn => "zoom_in",
            Self::ZoomOut => "zoom_out",
            Self::ActualSize => "zoom_actual",
            Self::FitWidth => "zoom_extend",
            Self::FitPage => "zoom_fit",
            Self::FirstPage => "resultset_first",
            Self::PreviousPage => "resultset_previous",
            Self::NextPage => "resultset_next",
            Self::LastPage => "resultset_last",
            Self::PropertyList => "application_side_tree",
            Self::PageThumbnails => "application_view_tile",
            Self::EditMode => "text_edit",
            Self::MakeAllSelectable => "filter",
            Self::Shortcuts => "keyboard",
            _ => return None,
        })
    }
}
