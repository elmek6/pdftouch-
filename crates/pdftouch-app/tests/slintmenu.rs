//! The Slint window's menu bar against the lists it is made from.
//!
//! `ui/main.slint` holds a generated `MenuBar` between two marker comments. If the menus in
//! `menu.rs` change, this test fails until the block is written again:
//! `UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1` (two blocks
//! are written, so the tests must not run side by side).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use pdftouch_app::action::{Action, Availability};
use pdftouch_app::controller::Controller;
use pdftouch_app::keymap;
use pdftouch_app::menu::{EDIT_BAR, Entry, Menu, STANDARD_BAR, VIEW_BAR};
use pdftouch_app::slintmenu::{skeleton, slots};
use pdftouch_app::store::Store;

const OPEN: &str = "    // <menubar>\n";
const CLOSE: &str = "    // </menubar>\n";

fn window_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("ui")
        .join("main.slint")
}

/// The block as it must stand in the window file: indented one level.
fn expected() -> String {
    let body: String = skeleton()
        .lines()
        .map(|line| format!("    {line}\n"))
        .collect();
    format!("{OPEN}{body}{CLOSE}")
}

#[test]
fn the_menu_bar_of_the_window_is_the_one_written_from_the_menu_lists() {
    let path = window_file();
    let text = fs::read_to_string(&path)
        .expect("the window file is there")
        .replace("\r\n", "\n");
    let start = text.find(OPEN).expect("the opening marker is there");
    let end = text.find(CLOSE).expect("the closing marker is there") + CLOSE.len();
    let wanted = expected();
    if std::env::var_os("UPDATE_SLINT_MENU").is_some() {
        let new = format!("{}{wanted}{}", &text[..start], &text[end..]);
        fs::write(&path, new).expect("the window file can be written");
        return;
    }
    assert_eq!(
        &text[start..end],
        wanted,
        "ui/main.slint is out of date: UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1"
    );
}

#[test]
fn every_command_line_of_the_menus_has_a_slot_and_the_slots_follow_the_menus() {
    let all = slots();
    let mut expected = Vec::new();
    for menu in Menu::ALL {
        expected.extend(menu.commands());
    }
    assert_eq!(all, expected);
    let text = skeleton();
    for slot in 0..all.len() {
        assert_eq!(
            text.matches(&format!("root.command({slot});")).count(),
            1,
            "slot {slot} is wired once"
        );
    }
    assert_eq!(text.matches("root.command(").count(), all.len());
}

#[test]
fn every_command_that_is_ready_can_be_reached_from_a_menu_or_a_toolbar() {
    let mut reachable: HashSet<Action> = slots().into_iter().collect();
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
    ctl.perform(Action::New);
    assert!(ctl.shortcut_wanted(Action::Save, true));
    assert!(!ctl.shortcut_wanted(Action::DeleteObject, true));
    ctl.perform(Action::About);
    assert!(!ctl.shortcut_wanted(Action::Save, false));
}

const CONTEXT_OPEN: &str = "                            // <contextmenu>\n";
const CONTEXT_CLOSE: &str = "                            // </contextmenu>\n";

#[test]
fn the_right_click_menu_of_the_page_is_the_one_written_from_the_context_list() {
    let path = window_file();
    let text = fs::read_to_string(&path)
        .expect("the window file is there")
        .replace("\r\n", "\n");
    let start = text
        .find(CONTEXT_OPEN)
        .expect("the opening marker is there");
    let end = text
        .find(CONTEXT_CLOSE)
        .expect("the closing marker is there")
        + CONTEXT_CLOSE.len();
    let body: String = pdftouch_app::slintmenu::context_skeleton()
        .lines()
        .map(|line| format!("                            {line}\n"))
        .collect();
    let wanted = format!("{CONTEXT_OPEN}{body}{CONTEXT_CLOSE}");
    if std::env::var_os("UPDATE_SLINT_MENU").is_some() {
        let new = format!("{}{wanted}{}", &text[..start], &text[end..]);
        fs::write(&path, new).expect("the window file can be written");
        return;
    }
    assert_eq!(
        &text[start..end],
        wanted,
        "ui/main.slint is out of date: UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1"
    );
}

#[test]
fn every_line_of_the_right_click_menu_is_a_line_of_the_menu_bar() {
    use pdftouch_app::menu::CONTEXT_MENU;
    let bar = slots();
    for entry in CONTEXT_MENU {
        if let Entry::Command(action) = entry {
            assert!(bar.contains(action), "{action:?} is not in the menu bar");
        }
    }
}
