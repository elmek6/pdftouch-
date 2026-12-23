//! The toolbar: View mode has one row, Edit mode two (as in the Python original); the search
//! box with its three switches ends the first row. Every button is a command of the Action
//! list, so a button, a menu line and a shortcut cannot disagree.

use iced::widget::{
    Space, button, column, container, image, mouse_area, row, text, text_input, tooltip,
};
use iced::{Alignment, Color, Element, Length};
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::menu::{EDIT_BAR, Entry, FORM_BAR, STANDARD_BAR, VIEW_BAR};
use pdftouch_ui::theme::{Palette, ThemeKind};

use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::Snapshot;
use crate::{FIND_ID, Message};

/// The Open button with its arrow: the list of recent files hangs under it.
pub const OPEN_ID: iced::widget::Id = iced::widget::Id::new("open-button");

/// The height of one toolbar row.
pub const ROW_HEIGHT: f32 = 38.0;

/// The search box's three switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindSwitch {
    /// `.*`: the text is a regular expression.
    Regex,
    /// `Aa`: capitals matter.
    Case,
    /// `ab`: whole words only.
    Word,
}

/// The toolbar rows, tinted as Python tints them (pale green for reading, pale amber for
/// editing; the dark look keeps the window colour).
pub fn view<'a>(
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    kind: ThemeKind,
    lift: u8,
    find: &FindBox<'a>,
) -> Element<'a, Message> {
    // a form that can be filled in turns the reading bar pale blue
    let tint = match (kind, snapshot.edit) {
        (ThemeKind::Dark, _) => None,
        (ThemeKind::Light, true) => Some(Color::from_rgb8(0xff, 0xf1, 0xcf)),
        (ThemeKind::Light, false) if snapshot.fillable => Some(Color::from_rgb8(0xe0, 0xec, 0xfc)),
        (ThemeKind::Light, false) => Some(Color::from_rgb8(0xe4, 0xf6, 0xe4)),
    };
    let mut top = buttons(
        if snapshot.edit {
            STANDARD_BAR
        } else {
            VIEW_BAR
        },
        snapshot,
        icons,
        p,
        lift,
    );
    top = top.push(Space::new().width(8));
    top = top.push(find_box(snapshot, icons, p, lift, find));
    // a form's own buttons close the View row, behind a separator
    if !snapshot.edit && snapshot.fillable {
        top = top.push(Space::new().width(8));
        top = top.push(
            container(Space::new())
                .width(1)
                .height(26)
                .style(look::panel(p, Some(p.separator))),
        );
        for entry in FORM_BAR {
            if let Entry::Command(action) = entry {
                top = top.push(button_of(*action, snapshot, icons, p, lift));
            }
        }
    }
    let mut rows = column![row_box(top)];
    if snapshot.edit {
        let mut edit = buttons(EDIT_BAR, snapshot, icons, p, lift);
        edit = edit.push(Space::new().width(4));
        edit = edit.push(button_of(
            Action::MakeAllSelectable,
            snapshot,
            icons,
            p,
            lift,
        ));
        rows = rows.push(row_box(edit));
    }
    container(rows)
        .width(Length::Fill)
        .style(move |theme| {
            let mut style = look::panel(p, None)(theme);
            if let Some(tint) = tint {
                style.background = Some(iced::Background::Color(tint));
            }
            style
        })
        .into()
}

fn row_box<'a>(content: iced::widget::Row<'a, Message>) -> Element<'a, Message> {
    container(content.align_y(Alignment::Center))
        .padding([0, 4])
        .height(ROW_HEIGHT)
        .center_y(ROW_HEIGHT)
        .width(Length::Fill)
        .into()
}

/// One row of buttons from a toolbar list.
fn buttons<'a>(
    entries: &[Entry],
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> iced::widget::Row<'a, Message> {
    let mut items = row![].spacing(2).align_y(Alignment::Center);
    for entry in entries {
        match entry {
            Entry::Command(action) if *action == Action::Open => {
                // pointing at Open (or its arrow) lists the recent files at once
                let arrow = button(text("\u{25bc}").size(8))
                    .padding([8, 2])
                    .style(look::flat(p, false))
                    .on_press(Message::OpenHover);
                let both = row![button_of(*action, snapshot, icons, p, lift), arrow]
                    .spacing(2)
                    .align_y(Alignment::Center);
                items = items
                    .push(mouse_area(container(both).id(OPEN_ID)).on_enter(Message::OpenHover));
            }
            Entry::Command(action) => {
                items = items.push(button_of(*action, snapshot, icons, p, lift));
            }
            Entry::Separator => {
                items = items.push(
                    container(Space::new())
                        .width(1)
                        .height(26)
                        .style(look::panel(p, Some(p.separator))),
                );
            }
            Entry::Submenu(_) => {}
        }
    }
    items
}

/// A toolbar button: the icon (or the short name), greyed when the command is not available,
/// pressed-looking when its tool or panel is on. The mode button names the mode a click goes
/// to, in green (View) or amber (Edit).
fn button_of<'a>(
    action: Action,
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let Some(line) = snapshot.line(action) else {
        return Space::new().into();
    };
    let message = line.enabled.then_some(Message::Perform(action));
    let content: Element<'a, Message> = if action == Action::EditMode {
        let (name, ground, ink) = if snapshot.edit {
            ("View", Color::from_rgb8(0x2e, 0x9e, 0x4f), Color::WHITE)
        } else {
            ("Edit", Color::from_rgb8(0xf5, 0xa3, 0x00), Color::BLACK)
        };
        let face = button(text(name).size(TEXT).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..crate::FONT
        }))
        .padding([4, 10])
        .style(look::tinted(ground, ink))
        .on_press_maybe(message);
        face.into()
    } else {
        let face: Element<'a, Message> = match icons.get(action, IconSize::Tool, lift) {
            Some(handle) => image(handle).width(24).height(24).into(),
            None => text(line.short.clone()).size(TEXT).into(),
        };
        let on = line.on;
        button(face)
            .padding(3)
            .style(look::flat(p, on))
            .on_press_maybe(message)
            .into()
    };
    // no tooltip under Open: the list of recent files appears there
    if action == Action::Open {
        return content;
    }
    tooltip(
        content,
        text(line.tip.clone()).size(12),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .style(look::framed(p, p.menu))
    .into()
}

/// What the search box needs from the window.
pub struct FindBox<'a> {
    /// The typed text.
    pub text: &'a str,
    /// The three switches.
    pub options: [bool; 3],
}

/// The search box: text, `.*` `Aa` `ab`, previous / next, and "3 of 12" or "No matches".
fn find_box<'a>(
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
    find: &FindBox<'a>,
) -> Element<'a, Message> {
    let input = text_input("Find...", find.text)
        .id(FIND_ID)
        .on_input(Message::FindText)
        .on_submit(Message::FindSubmit)
        .size(TEXT)
        .padding(4)
        .width(220);
    let switch = |label: &'static str, which: FindSwitch, on: bool| {
        button(text(label).size(12))
            .padding([3, 5])
            .style(look::flat(p, on))
            .on_press(Message::FindSwitch(which))
    };
    let step = |action: Action, look_of: Action| {
        let enabled = snapshot.enabled(action);
        let face: Element<'a, Message> = match icons.get(look_of, IconSize::Menu, lift) {
            Some(handle) => image(handle).width(16).height(16).into(),
            None => text("<>").size(TEXT).into(),
        };
        button(face)
            .padding(3)
            .style(look::flat(p, false))
            .on_press_maybe(enabled.then_some(Message::Perform(action)))
    };
    let (progress, missed) = match snapshot.find {
        None => (String::new(), false),
        Some((_, 0)) => ("No matches".to_owned(), true),
        Some((at, total)) => (format!("{at} of {total}"), false),
    };
    let progress =
        text(progress)
            .size(TEXT)
            .color(look::color(if missed { p.error } else { p.text_weak }));
    row![
        input,
        switch(".*", FindSwitch::Regex, find.options[0]),
        switch("Aa", FindSwitch::Case, find.options[1]),
        switch("ab", FindSwitch::Word, find.options[2]),
        step(Action::FindPrevious, Action::PreviousPage),
        step(Action::FindNext, Action::NextPage),
        progress,
    ]
    .spacing(3)
    .align_y(Alignment::Center)
    .into()
}
