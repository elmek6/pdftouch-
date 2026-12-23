//! The menu bar and the toolbars as data, in Foxit's order.
//!
//! The window draws what is written here and nothing else, so the order of the menus —
//! File, Edit, Object, Document, View, Filter, Window, Help — is one list in one place.
//! The document list of the Window menu is not here: it is built from the open documents
//! while the menu is drawn.

use crate::action::{Action, FILTER_KINDS};

/// One line of a menu or one place in a toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// A command.
    Command(Action),
    /// A dividing line.
    Separator,
    /// A menu inside a menu.
    Submenu(Submenu),
}

/// A menu that hangs under a menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Submenu {
    /// Object > Add Graphics.
    AddGraphics,
    /// Object > Add Image.
    AddImage,
    /// File > Recent Files: the files themselves are listed by the window.
    Recent,
}

impl Submenu {
    /// The text the entry shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::AddGraphics => "Add Graphics",
            Self::AddImage => "Add Image",
            Self::Recent => "Recent Files",
        }
    }

    /// What hangs under it.
    pub fn entries(self) -> &'static [Entry] {
        match self {
            Self::AddGraphics => &[
                Entry::Command(Action::AddLine),
                Entry::Command(Action::AddRectangle),
            ],
            Self::AddImage => &[
                Entry::Command(Action::AddImageFile),
                Entry::Command(Action::AddImageClipboard),
            ],
            Self::Recent => &[Entry::Command(Action::ClearRecent)],
        }
    }
}

/// A menu of the menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// File.
    File,
    /// Edit.
    Edit,
    /// Object.
    Object,
    /// Document.
    Document,
    /// View.
    View,
    /// Filter: which kinds of object may be selected.
    Filter,
    /// Window.
    Window,
    /// Help.
    Help,
}

impl Menu {
    /// Every menu, in Foxit's order.
    pub const ALL: [Menu; 8] = [
        Menu::File,
        Menu::Edit,
        Menu::Object,
        Menu::Document,
        Menu::View,
        Menu::Filter,
        Menu::Window,
        Menu::Help,
    ];

    /// The text the menu bar shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Object => "Object",
            Self::Document => "Document",
            Self::View => "View",
            Self::Filter => "Filter",
            Self::Window => "Window",
            Self::Help => "Help",
        }
    }

    /// What hangs under the menu, in order.
    pub fn entries(self) -> &'static [Entry] {
        use Action as A;
        use Entry::{Command as C, Separator as S, Submenu as M};
        match self {
            Self::File => &[
                C(A::New),
                C(A::Open),
                M(Submenu::Recent),
                C(A::Close),
                C(A::CloseAll),
                S,
                C(A::Save),
                C(A::SaveAs),
                S,
                C(A::PrintSetup),
                C(A::Print),
                C(A::PrintNow),
                S,
                C(A::Settings),
                S,
                C(A::Exit),
            ],
            Self::Edit => &[
                C(A::Undo),
                C(A::Redo),
                S,
                C(A::Cut),
                C(A::Copy),
                C(A::Paste),
                C(A::DeleteObject),
                S,
                C(A::SelectAll),
                C(A::NextObject),
                C(A::PreviousObject),
                C(A::Deselect),
                S,
                C(A::Find),
                C(A::FindNext),
                C(A::FindPrevious),
            ],
            Self::Object => &[
                C(A::SelectTool),
                C(A::AddText),
                M(Submenu::AddGraphics),
                M(Submenu::AddImage),
                S,
                C(A::EditObject),
                C(A::FillColor),
                C(A::StrokeColor),
                S,
                C(A::Ocr),
                C(A::OcrInvisible),
                S,
                C(A::Cut),
                C(A::Copy),
                C(A::Paste),
                C(A::DeleteObject),
                S,
                C(A::SetToBackground),
                C(A::SetToForeground),
            ],
            Self::Document => &[
                C(A::FirstPage),
                C(A::PreviousPage),
                C(A::NextPage),
                C(A::LastPage),
                S,
                C(A::GoToPage),
                S,
                C(A::InsertPage),
                C(A::DeletePage),
                S,
                C(A::ImportPages),
                C(A::ExportPages),
                S,
                C(A::Layout),
                S,
                C(A::DeletePages),
                C(A::DuplicatePage),
                C(A::MovePage),
                C(A::RotateRight),
                C(A::RotateLeft),
                C(A::RotatePages),
            ],
            Self::View => &[
                C(A::EditMode),
                S,
                C(A::ZoomOut),
                C(A::ZoomIn),
                C(A::ActualSize),
                C(A::FitPage),
                C(A::FitWidth),
                S,
                C(A::ContinuousScrolling),
                C(A::AiAccess),
                C(A::ForgetAiAllowed),
                C(A::PropertyList),
                C(A::PageThumbnails),
                S,
                C(A::HighlightFields),
                C(A::ResetForm),
            ],
            Self::Filter => FILTER_MENU,
            Self::Window => &[
                C(A::FullScreen),
                C(A::CloseAll),
                S,
                C(A::NextDocument),
                C(A::PreviousDocument),
                S,
            ],
            Self::Help => &[C(A::Shortcuts), C(A::About)],
        }
    }

    /// The commands of the menu, the ones in its submenus included.
    pub fn commands(self) -> Vec<Action> {
        self.entries()
            .iter()
            .flat_map(|entry| match entry {
                Entry::Command(action) => vec![*action],
                Entry::Separator => Vec::new(),
                Entry::Submenu(submenu) => submenu
                    .entries()
                    .iter()
                    .filter_map(|entry| match entry {
                        Entry::Command(action) => Some(*action),
                        _ => None,
                    })
                    .collect(),
            })
            .collect()
    }
}

/// The Filter menu: one switch per kind, then the command that turns them all back on.
const FILTER_MENU: &[Entry] = &[
    Entry::Command(Action::Filter(FILTER_KINDS[0])),
    Entry::Command(Action::Filter(FILTER_KINDS[1])),
    Entry::Command(Action::Filter(FILTER_KINDS[2])),
    Entry::Command(Action::Filter(FILTER_KINDS[3])),
    Entry::Command(Action::Filter(FILTER_KINDS[4])),
    Entry::Separator,
    Entry::Command(Action::MakeAllSelectable),
];

/// The page's right-click menu, in the order of Foxit's.
pub const CONTEXT_MENU: &[Entry] = &[
    Entry::Command(Action::SetToBackground),
    Entry::Command(Action::SetToForeground),
    Entry::Separator,
    Entry::Command(Action::PropertyList),
    Entry::Separator,
    Entry::Command(Action::Cut),
    Entry::Command(Action::Copy),
    Entry::Command(Action::Paste),
    Entry::Separator,
    Entry::Command(Action::EditObject),
    Entry::Separator,
    Entry::Command(Action::DeleteObject),
    Entry::Separator,
    Entry::Command(Action::AddText),
    Entry::Submenu(Submenu::AddGraphics),
    Entry::Submenu(Submenu::AddImage),
    Entry::Separator,
    Entry::Command(Action::GoToPage),
];

/// The toolbar of View mode: reading, moving through the pages, zoom. The page box and the
/// search box are drawn after it by the window.
pub const VIEW_BAR: &[Entry] = &[
    Entry::Command(Action::EditMode),
    Entry::Separator,
    Entry::Command(Action::Open),
    Entry::Command(Action::Print),
    Entry::Separator,
    Entry::Command(Action::PreviousPage),
    Entry::Command(Action::NextPage),
    Entry::Separator,
    Entry::Command(Action::FitWidth),
    Entry::Command(Action::FitPage),
    Entry::Command(Action::ActualSize),
    Entry::Command(Action::ZoomOut),
    Entry::Command(Action::ZoomIn),
    Entry::Separator,
    Entry::Command(Action::PageThumbnails),
];

/// The buttons View mode adds when the document is a form that can be filled in.
/// (The highlight switch is the `Fillable form` button of the status bar.)
pub const FORM_BAR: &[Entry] = &[Entry::Command(Action::ResetForm)];

/// The first toolbar row of Edit mode, as the Python original has it.
pub const STANDARD_BAR: &[Entry] = &[
    Entry::Command(Action::EditMode),
    Entry::Separator,
    Entry::Command(Action::New),
    Entry::Command(Action::Open),
    Entry::Command(Action::Save),
    Entry::Separator,
    Entry::Command(Action::Print),
    Entry::Separator,
    Entry::Command(Action::Cut),
    Entry::Command(Action::Copy),
    Entry::Command(Action::Paste),
    Entry::Separator,
    Entry::Command(Action::Undo),
    Entry::Command(Action::Redo),
    Entry::Separator,
    Entry::Command(Action::ZoomOut),
    Entry::Command(Action::ZoomIn),
    Entry::Separator,
    Entry::Command(Action::InsertPage),
    Entry::Command(Action::DeletePage),
    Entry::Command(Action::ImportPages),
    Entry::Separator,
    Entry::Command(Action::FitPage),
    Entry::Command(Action::FitWidth),
    Entry::Command(Action::ActualSize),
    Entry::Separator,
    Entry::Command(Action::PropertyList),
    Entry::Command(Action::PageThumbnails),
];

/// The second toolbar row: the editing tools.
pub const EDIT_BAR: &[Entry] = &[
    Entry::Command(Action::SelectTool),
    Entry::Command(Action::AddText),
    Entry::Command(Action::AddImageFile),
    Entry::Command(Action::AddLine),
    Entry::Command(Action::AddRectangle),
    Entry::Separator,
    Entry::Command(Action::EditObject),
    Entry::Command(Action::FillColor),
    Entry::Command(Action::StrokeColor),
    Entry::Separator,
    Entry::Command(Action::DeleteObject),
    Entry::Separator,
    Entry::Command(Action::RotateLeft),
    Entry::Command(Action::RotateRight),
    Entry::Separator,
    Entry::Command(Action::DuplicatePage),
    Entry::Command(Action::MovePage),
    Entry::Command(Action::ExportPages),
];

/// The letter that opens a menu together with Alt, the underlined one: the first, except that
/// File already has the F of Filter.
pub fn mnemonic(menu: Menu) -> char {
    match menu {
        Menu::Filter => 'l',
        other => other
            .label()
            .chars()
            .next()
            .map_or(' ', |first| first.to_ascii_lowercase()),
    }
}

/// The place in the bar of the menu that Alt and `letter` open.
pub fn menu_for_mnemonic(letter: char) -> Option<usize> {
    let letter = letter.to_ascii_lowercase();
    Menu::ALL.iter().position(|menu| mnemonic(*menu) == letter)
}

/// The title split round its underlined letter: before, the letter, after.
pub fn title_parts(menu: Menu) -> [String; 3] {
    let label = menu.label();
    let letter = mnemonic(menu);
    match label
        .char_indices()
        .find(|(_, c)| c.to_ascii_lowercase() == letter)
    {
        Some((at, c)) => [
            label[..at].to_owned(),
            c.to_string(),
            label[at + c.len_utf8()..].to_owned(),
        ],
        None => [label.to_owned(), String::new(), String::new()],
    }
}

#[cfg(test)]
mod mnemonic_tests {
    use super::*;

    #[test]
    fn every_menu_has_its_own_letter_in_its_title() {
        let mut seen = Vec::new();
        for (index, menu) in Menu::ALL.into_iter().enumerate() {
            let letter = mnemonic(menu);
            assert!(!seen.contains(&letter));
            seen.push(letter);
            assert_eq!(menu_for_mnemonic(letter), Some(index));
            let [before, mark, after] = title_parts(menu);
            assert_eq!(format!("{before}{mark}{after}"), menu.label());
            assert!(!mark.is_empty());
        }
        assert_eq!(menu_for_mnemonic('x'), None);
    }
}
