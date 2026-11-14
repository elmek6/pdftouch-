//! The menu bar of the Slint window as text, written from the menu lists:
//! [`Menu`] and [`Submenu`].
//!
//! Slint wants the shape of a native menu bar written in its own language, in the window. That
//! shape — the order of the menus, the lines, the dividers, the submenus — must not be a second
//! copy that can drift from [`crate::menu`], so it is not written by hand: [`skeleton`] writes it
//! and a test compares it with `ui/main.slint`. Everything that can change while the program
//! runs (a line's text, whether it is greyed out, its icon) is not in the text; each command line
//! reads its own *slot* of the window's `items` model, and [`slots`] says which command each slot
//! is. Recent files and the open documents are lists of their own.
//!
//! No window library is known here: it is text and data.

use std::fmt::Write as _;

use crate::action::Action;
use crate::menu::{Entry, Menu, Submenu};

/// The commands of the menu bar, one per line it has, in the order the lines come: the slot of
/// a command line is its place in this list. A command that is in two menus has two slots.
pub fn slots() -> Vec<Action> {
    let mut slots = Vec::new();
    for menu in Menu::ALL {
        collect(menu.entries(), &mut slots);
    }
    slots
}

fn collect(entries: &[Entry], slots: &mut Vec<Action>) {
    for entry in entries {
        match entry {
            Entry::Command(action) => slots.push(*action),
            Entry::Separator => {}
            Entry::Submenu(submenu) => collect(submenu.entries(), slots),
        }
    }
}

/// The titles of the menu bar, in order: the window draws them itself (its frame is its own,
/// so there is no system menu bar) and each opens the menu of the same place in [`skeleton`].
pub fn titles() -> Vec<&'static str> {
    Menu::ALL.iter().map(|menu| menu.label()).collect()
}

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

/// The menus of the window: one invisible `ContextMenuArea` per menu of the bar, and the
/// function that opens one of them at a place.
pub fn skeleton() -> String {
    let mut out = String::new();
    let mut slot = 0;
    for (index, menu) in Menu::ALL.into_iter().enumerate() {
        let _ = writeln!(out, "menu-{index} := ContextMenuArea {{");
        let _ = writeln!(out, "    x: 0px;");
        let _ = writeln!(out, "    y: 0px;");
        let _ = writeln!(out, "    width: 0px;");
        let _ = writeln!(out, "    height: 0px;");
        let _ = writeln!(out, "    Menu {{");
        lines(&mut out, menu.entries(), &mut slot, 2);
        if menu == Menu::Window {
            out.push_str(
                "        for document[index] in root.documents: MenuItem {
                             title: document.title;
                             enabled: document.enabled;
                             activated => { root.switch-document(index); }
                         }
",
            );
        }
        out.push_str(
            "    }
}
",
        );
    }
    out.push_str(
        "public function close-menus() {
",
    );
    for index in 0..Menu::ALL.len() {
        let _ = writeln!(out, "    menu-{index}.close();");
    }
    out.push_str(
        "}
public function open-menu(index: int, at: Point) {
    root.close-menus();
",
    );
    for index in 0..Menu::ALL.len() {
        let _ = writeln!(
            out,
            "    if (index == {index}) {{ menu-{index}.show(at); }}"
        );
    }
    out.push_str(
        "}
",
    );
    out
}

/// The lines of one menu, `depth` levels in.
fn lines(out: &mut String, entries: &[Entry], slot: &mut usize, depth: usize) {
    let pad = "    ".repeat(depth);
    for entry in entries {
        match entry {
            Entry::Separator => {
                let _ = writeln!(out, "{pad}MenuSeparator {{}}");
            }
            Entry::Command(_) => {
                command(out, *slot, &pad);
                *slot += 1;
            }
            Entry::Submenu(submenu) => {
                let _ = writeln!(out, "{pad}Menu {{");
                let _ = writeln!(out, "{pad}    title: \"{}\";", submenu.label());
                if *submenu == Submenu::Recent {
                    let _ = writeln!(
                        out,
                        "{pad}    for file[index] in root.recent: MenuItem {{\n\
                         {pad}        title: file.title;\n\
                         {pad}        enabled: file.enabled;\n\
                         {pad}        activated => {{ root.open-recent(index); }}\n\
                         {pad}    }}\n\
                         {pad}    MenuSeparator {{}}"
                    );
                }
                lines(out, submenu.entries(), slot, depth + 1);
                let _ = writeln!(out, "{pad}}}");
            }
        }
    }
}

fn command(out: &mut String, slot: usize, pad: &str) {
    let _ = writeln!(
        out,
        "{pad}MenuItem {{\n\
         {pad}    title: root.items[{slot}].title;\n\
         {pad}    enabled: root.items[{slot}].enabled;\n\
         {pad}    icon: root.items[{slot}].icon;\n\
         {pad}    activated => {{ root.command({slot}); }}\n\
         {pad}}}"
    );
}

/// The `ContextMenuArea { … }` block of the page: the right-click menu of
/// [`crate::menu::CONTEXT_MENU`]. Its lines read the same `items` slots as the menu bar (the
/// first line of the bar that holds the command), so the two cannot disagree on a name, an
/// icon or whether a command is available.
pub fn context_skeleton() -> String {
    let slots = slots();
    let mut out = String::from("context-area := ContextMenuArea {\n    Menu {\n");
    context_lines(&mut out, crate::menu::CONTEXT_MENU, &slots, 2);
    out.push_str("    }\n}\n");
    out
}

fn context_lines(out: &mut String, entries: &[Entry], slots: &[Action], depth: usize) {
    let pad = "    ".repeat(depth);
    for entry in entries {
        match entry {
            Entry::Separator => {
                let _ = writeln!(out, "{pad}MenuSeparator {{}}");
            }
            Entry::Command(action) => {
                // every command of the context menu is also in the menu bar
                if let Some(slot) = slots.iter().position(|slotted| slotted == action) {
                    command(out, slot, &pad);
                }
            }
            Entry::Submenu(submenu) => {
                let _ = writeln!(out, "{pad}Menu {{");
                let _ = writeln!(out, "{pad}    title: \"{}\";", submenu.label());
                context_lines(out, submenu.entries(), slots, depth + 1);
                let _ = writeln!(out, "{pad}}}");
            }
        }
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
