//! The menu bar as data: order, labels, shortcuts and what is ready.
//!
//! None of this needs a window, so none of these tests opens one.

use std::collections::BTreeMap;

use pdftouch_core::kinds::Kind;
use pdftouch_ui::action::{Action, Availability, Chord, FILTER_KINDS, Key};
use pdftouch_ui::menu::{EDIT_BAR, Entry, FORM_BAR, Menu, STANDARD_BAR, VIEW_BAR};
use pdftouch_ui::theme::ThemeKind;

#[test]
fn the_menus_follow_foxit() {
    let labels: Vec<&str> = Menu::ALL.iter().map(|menu| menu.label()).collect();
    assert_eq!(
        labels,
        [
            "File", "Edit", "Object", "Document", "View", "Filter", "Window", "Help"
        ]
    );
}

#[test]
fn every_menu_has_entries_and_every_entry_a_label() {
    for menu in Menu::ALL {
        assert!(!menu.entries().is_empty(), "{} is empty", menu.label());
        for action in menu.commands() {
            assert!(
                !action.label().is_empty(),
                "{action:?} has no label in {}",
                menu.label()
            );
            assert!(!action.tip().is_empty(), "{action:?} has no tip");
            assert!(
                !action.short_label().is_empty(),
                "{action:?} has no short label"
            );
        }
    }
}

#[test]
fn the_filter_menu_lists_every_kind_the_python_version_lists() {
    let kinds: Vec<Action> = Menu::Filter
        .commands()
        .into_iter()
        .filter(|action| matches!(action, Action::Filter(_)))
        .collect();
    let wanted: Vec<Action> = FILTER_KINDS.into_iter().map(Action::Filter).collect();
    assert_eq!(kinds, wanted);
}

#[test]
fn no_two_commands_want_the_same_keys() {
    let mut taken: BTreeMap<Chord, Action> = BTreeMap::new();
    for action in Action::all() {
        for chord in action.shortcuts() {
            if let Some(other) = taken.insert(*chord, action) {
                panic!(
                    "{} and {} both want {}",
                    other.label(),
                    action.label(),
                    chord.label()
                );
            }
        }
    }
}

#[test]
fn a_shortcut_reads_the_way_a_menu_writes_it() {
    assert_eq!(Chord::ctrl(Key::S).label(), "Ctrl+S");
    assert_eq!(Chord::ctrl_shift(Key::S).label(), "Ctrl+Shift+S");
    assert_eq!(Chord::alt(Key::Delete).label(), "Alt+Del");
    assert_eq!(Chord::plain(Key::F11).label(), "F11");
}

#[test]
fn every_toolbar_button_is_in_a_menu_as_well() {
    let in_menus = Action::all();
    for row in [STANDARD_BAR, EDIT_BAR, VIEW_BAR, FORM_BAR] {
        for entry in row {
            if let Entry::Command(action) = entry {
                assert!(
                    in_menus.contains(action),
                    "{action:?} is in a toolbar but in no menu"
                );
            }
        }
    }
}

#[test]
fn what_this_stage_carries_out_is_what_it_says_it_does() {
    // The commands B1 to B7 bring. Anything else has to name the stage it comes with, so a
    // greyed entry can always say when it will work.
    let ready: Vec<Action> = Action::all()
        .into_iter()
        .filter(|action| action.ready())
        .collect();
    assert_eq!(
        ready,
        vec![
            Action::New,
            Action::Open,
            Action::ClearRecent,
            Action::Close,
            Action::CloseAll,
            Action::Save,
            Action::SaveAs,
            Action::PrintSetup,
            Action::Print,
            Action::PrintNow,
            Action::Settings,
            Action::Exit,
            Action::Undo,
            Action::Redo,
            Action::Cut,
            Action::Copy,
            Action::Paste,
            Action::DeleteObject,
            Action::SelectAll,
            Action::NextObject,
            Action::PreviousObject,
            Action::Deselect,
            Action::SelectTool,
            Action::AddText,
            Action::AddLine,
            Action::AddRectangle,
            Action::AddImageFile,
            Action::AddImageClipboard,
            Action::EditObject,
            Action::FillColor,
            Action::StrokeColor,
            Action::SetToBackground,
            Action::SetToForeground,
            Action::Ocr,
            Action::OcrInvisible,
            Action::FirstPage,
            Action::PreviousPage,
            Action::NextPage,
            Action::LastPage,
            Action::GoToPage,
            Action::InsertPage,
            Action::DeletePage,
            Action::ImportPages,
            Action::ExportPages,
            Action::Layout,
            Action::DeletePages,
            Action::DuplicatePage,
            Action::MovePage,
            Action::RotateRight,
            Action::RotateLeft,
            Action::RotatePages,
            Action::ZoomIn,
            Action::ZoomOut,
            Action::ActualSize,
            Action::FitWidth,
            Action::FitPage,
            Action::ContinuousScrolling,
            Action::AiAccess,
            Action::ForgetAiAllowed,
            Action::PropertyList,
            Action::PageThumbnails,
            Action::EditMode,
            Action::Find,
            Action::FindNext,
            Action::FindPrevious,
            Action::HighlightFields,
            Action::ResetForm,
            Action::Filter(Kind::Text),
            Action::Filter(Kind::Path),
            Action::Filter(Kind::Image),
            Action::Filter(Kind::Shading),
            Action::Filter(Kind::Form),
            Action::MakeAllSelectable,
            Action::FullScreen,
            Action::NextDocument,
            Action::PreviousDocument,
            Action::Shortcuts,
            Action::About,
        ]
    );
    for action in Action::all().into_iter().filter(|action| !action.ready()) {
        let Availability::Stage(stage) = action.availability() else {
            unreachable!("the action is not ready");
        };
        assert!(stage.name().starts_with('B'), "{action:?}");
        assert!(!stage.what().is_empty(), "{action:?}");
    }
}

#[test]
fn an_icon_name_is_the_one_the_python_version_uses() {
    assert_eq!(Action::Open.icon(), Some("folder"));
    assert_eq!(Action::RotateRight.icon(), Some("shape_rotate_clockwise"));
    assert_eq!(Action::Exit.icon(), None);
}

#[test]
fn the_theme_is_chosen_in_settings_not_in_the_view_menu() {
    assert!(
        Menu::View
            .commands()
            .iter()
            .all(|action| !matches!(action, Action::Theme(_)))
    );
    for action in ThemeKind::ALL.into_iter().map(Action::Theme) {
        assert!(action.ready(), "{action:?}");
        assert!(action.shortcuts().is_empty(), "{action:?}");
        assert_eq!(action.icon(), None, "{action:?}");
    }
}

#[test]
fn every_command_has_its_own_mcp_name_and_is_found_by_it() {
    let all = Action::all();
    let mut names: Vec<String> = all.iter().map(|action| action.mcp_name()).collect();
    for (action, name) in all.iter().zip(&names) {
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{name}"
        );
        assert_eq!(Action::from_mcp_name(name), Some(*action), "{name}");
    }
    names.sort();
    names.dedup();
    assert_eq!(names.len(), all.len());
    assert_eq!(Action::ZoomIn.mcp_name(), "zoom_in");
    assert_eq!(
        Action::Filter(pdftouch_core::kinds::Kind::Text).mcp_name(),
        "filter_text"
    );
}
