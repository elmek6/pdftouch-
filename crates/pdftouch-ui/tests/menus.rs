//! The menu bar, the toolbars and the shortcut table reach every command; the right-click menu
//! of the page holds only lines of the menu bar. (Moved from the Slint front end's tests in
//! step I8 of the iced migration.)

use std::collections::HashSet;

use pdftouch_ui::action::{Action, Availability};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::keymap;
use pdftouch_ui::menu::{CONTEXT_MENU, EDIT_BAR, Entry, Menu, STANDARD_BAR, VIEW_BAR};
use pdftouch_ui::store::Store;

/// Every command line of the menu bar, menu after menu.
fn menu_bar_commands() -> Vec<Action> {
    let mut all = Vec::new();
    for menu in Menu::ALL {
        all.extend(menu.commands());
    }
    all
}

#[test]
fn every_command_that_is_ready_can_be_reached_from_a_menu_or_a_toolbar() {
    let mut reachable: HashSet<Action> = menu_bar_commands().into_iter().collect();
    for bar in [VIEW_BAR, STANDARD_BAR, EDIT_BAR] {
        for entry in bar {
            if let Entry::Command(action) = entry {
                reachable.insert(*action);
            }
        }
    }
    // reached by the window's own boxes and lists, not by a line
    let elsewhere = |action: Action| {
        matches!(
            action,
            Action::OpenRecent(_)
                | Action::Find
                | Action::FindNext
                | Action::FindPrevious
                | Action::GoToPage
        )
    };
    for action in Action::all() {
        if action.availability() == Availability::Ready && !elsewhere(action) {
            assert!(reachable.contains(&action), "{action:?} is in no menu");
        }
    }
}

#[test]
fn a_shortcut_press_finds_its_command_and_a_text_box_keeps_the_keys_it_needs() {
    let press = |text: &str, ctrl, shift, alt| keymap::pressed(text, ctrl, shift, alt);
    let open = press("o", true, false, false).expect("Ctrl+O is a key");
    assert_eq!(keymap::actions_for(open), [Action::Open]);
    // Shift makes the text capital on some keyboards
    let save_as = press("S", true, true, false).expect("Ctrl+Shift+S is a key");
    assert_eq!(keymap::actions_for(save_as), [Action::SaveAs]);
    let delete = press("\u{7f}", false, false, false).expect("Delete is a key");
    assert_eq!(keymap::actions_for(delete), [Action::DeleteObject]);
    // the plus key is often reached with Shift
    let zoom_in = press("+", true, true, false).expect("Ctrl+Plus is a key");
    assert_eq!(keymap::actions_for(zoom_in), [Action::ZoomIn]);
    assert!(press("ß", true, false, false).is_none());
    assert!(press("ab", true, false, false).is_none());

    // the second chord of a command works too
    let page_down = press("\u{F72D}", true, false, false).expect("Ctrl+PgDn is a key");
    assert_eq!(keymap::actions_for(page_down), [Action::NextPage]);

    // with a window open no command's keys are looked at; typing keeps the selection keys
    let mut ctl = Controller::new(Store::in_memory());
    ctl.new_blank();
    assert!(ctl.shortcut_wanted(Action::Save, true));
    assert!(!ctl.shortcut_wanted(Action::DeleteObject, true));
    ctl.perform(Action::About);
    assert!(!ctl.shortcut_wanted(Action::Save, false));
}

#[test]
fn every_line_of_the_right_click_menu_is_a_line_of_the_menu_bar() {
    let bar = menu_bar_commands();
    for entry in CONTEXT_MENU {
        if let Entry::Command(action) = entry {
            assert!(bar.contains(action), "{action:?} is not in the menu bar");
        }
    }
}
