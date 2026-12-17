//! The menu bar and its drop-downs, drawn from `pdftouch_ui::menu`: greyed-out lines, ticks for
//! switches, shortcut text, icons, submenus that open to the right, the recent files and the
//! open documents.
//!
//! Every title and every line has a fixed size, so where a drop-down goes (under its title,
//! a submenu beside its line) is arithmetic, not a measurement.

use iced::widget::{Space, button, column, container, image, mouse_area, row, stack, text};
use iced::{Element, Length, Padding};
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::menu::{Entry, Menu, Submenu};
use pdftouch_ui::theme::Palette;

use crate::Message;
use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::{Snapshot, Tab};

/// The height of the menu bar.
pub const BAR_HEIGHT: f32 = 28.0;
/// The height of a line of a drop-down.
const ROW: f32 = 24.0;
/// The height of a dividing line.
const DIVIDER: f32 = 9.0;
/// The width of a drop-down.
const WIDTH: f32 = 280.0;
/// The room round the lines of a drop-down.
const PAD: f32 = 3.0;
/// The room left of the first title.
const BAR_LEFT: f32 = 4.0;

/// Which menu is open, and which of its submenus.
#[derive(Debug, Default, Clone, Copy)]
pub struct MenuState {
    /// The open menu, by its place in the bar.
    pub open: Option<usize>,
    /// The open submenu.
    pub sub: Option<Submenu>,
}

/// One line of a drop-down.
enum Item {
    Command(Action),
    Divider,
    Submenu(Submenu),
    Recent(usize, String),
    Document(usize, String, bool),
    Note(&'static str),
}

impl Item {
    fn height(&self) -> f32 {
        if matches!(self, Item::Divider) {
            DIVIDER
        } else {
            ROW
        }
    }
}

/// The width of a title: its letters and the room round them.
fn title_width(label: &str) -> f32 {
    label.chars().count() as f32 * 7.6 + 22.0
}

/// How far from the window's left edge a title starts.
fn title_left(index: usize) -> f32 {
    BAR_LEFT
        + Menu::ALL
            .iter()
            .take(index)
            .map(|menu| title_width(menu.label()))
            .sum::<f32>()
}

/// The lines under a title or a submenu.
fn items(entries: &[Entry], recent: Option<&Snapshot>, documents: Option<&[Tab]>) -> Vec<Item> {
    let mut lines: Vec<Item> = entries
        .iter()
        .map(|entry| match entry {
            Entry::Command(action) => Item::Command(*action),
            Entry::Separator => Item::Divider,
            Entry::Submenu(submenu) => Item::Submenu(*submenu),
        })
        .collect();
    if let Some(snapshot) = recent {
        // Recent Files: the files, then the command that forgets them
        let mut files: Vec<Item> = snapshot
            .recent
            .iter()
            .enumerate()
            .map(|(slot, name)| Item::Recent(slot, format!("{} {name}", slot + 1)))
            .collect();
        if files.is_empty() {
            files.push(Item::Note("(empty)"));
        }
        files.push(Item::Divider);
        files.append(&mut lines);
        lines = files;
    }
    if let Some(tabs) = documents {
        if tabs.is_empty() {
            lines.push(Item::Note("(no document)"));
        }
        for (index, tab) in tabs.iter().enumerate() {
            lines.push(Item::Document(
                index,
                format!("{} {}", index + 1, tab.name),
                tab.current,
            ));
        }
    }
    lines
}

/// The menu bar.
pub fn bar<'a>(state: MenuState, p: Palette) -> Element<'a, Message> {
    let titles = Menu::ALL.iter().enumerate().map(|(index, menu)| {
        let title = button(text(menu.label()).size(TEXT))
            .padding([4, 10])
            .width(Length::Fixed(title_width(menu.label())))
            .style(look::flat(p, state.open == Some(index)))
            .on_press(Message::ToggleMenu(index));
        mouse_area(title).on_enter(Message::HoverMenu(index)).into()
    });
    container(row(titles))
        .padding(Padding::default().left(BAR_LEFT))
        .width(Length::Fill)
        .height(BAR_HEIGHT)
        .style(look::panel(p, Some(p.menu)))
        .into()
}

/// The open drop-down (and submenu) over the whole window, or nothing when no menu is open.
/// `top` is how far down the window the bar's bottom edge is.
pub fn layer<'a>(
    snapshot: &'a Snapshot,
    state: MenuState,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Option<Element<'a, Message>> {
    let index = state.open?;
    let menu = *Menu::ALL.get(index)?;
    let documents = (menu == Menu::Window).then_some(snapshot.tabs.as_slice());
    let lines = items(menu.entries(), None, documents);
    let left = title_left(index);
    let mut at = PAD;
    let mut flyout = None;
    for line in &lines {
        if let Item::Submenu(submenu) = line
            && state.sub == Some(*submenu)
        {
            flyout = Some((*submenu, at));
        }
        at += line.height();
    }
    let dropdown = pane(&lines, snapshot, icons, p, lift);
    let mut parts: Vec<Element<'a, Message>> = vec![
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::CloseMenu)
            .into(),
        place(dropdown, left, BAR_HEIGHT),
    ];
    if let Some((submenu, y)) = flyout {
        let recent = (submenu == Submenu::Recent).then_some(snapshot);
        let lines = items(submenu.entries(), recent, None);
        let pane = pane(&lines, snapshot, icons, p, lift);
        parts.push(place(pane, left + WIDTH - 2.0, BAR_HEIGHT + y));
    }
    Some(stack(parts).into())
}

/// Put `content` at a place in the window.
fn place<'a>(content: Element<'a, Message>, left: f32, top: f32) -> Element<'a, Message> {
    container(content)
        .padding(Padding::default().left(left).top(top))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A drop-down: its lines in a box.
fn pane<'a>(
    lines: &[Item],
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let rows = lines
        .iter()
        .map(|line| line_view(line, snapshot, icons, p, lift));
    container(column(rows))
        .padding(PAD)
        .width(Length::Fixed(WIDTH))
        .style(look::framed(p, p.menu))
        .into()
}

/// One line: a tick or icon, the name, the keys.
fn line_view<'a>(
    item: &Item,
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let cell = |content: Element<'a, Message>| {
        container(content)
            .width(24)
            .center_y(Length::Fill)
            .center_x(24)
    };
    let tick = |on: bool| -> Element<'a, Message> {
        cell(if on {
            text("✔").size(TEXT).into()
        } else {
            Space::new().into()
        })
        .into()
    };
    let name = |label: String, grey: bool| {
        text(label)
            .size(TEXT)
            .color(look::color(if grey { p.text_disabled } else { p.text }))
            .width(Length::Fill)
    };
    let entry = |content: Element<'a, Message>, message: Option<Message>, hover: Message| {
        mouse_area(
            button(content)
                .padding([0, 4])
                .width(Length::Fill)
                .height(ROW)
                .style(look::flat(p, false))
                .on_press_maybe(message),
        )
        .on_enter(hover)
        .into()
    };
    match item {
        Item::Divider => container(
            container(Space::new())
                .width(Length::Fill)
                .height(1)
                .style(look::panel(p, Some(p.separator))),
        )
        .padding([4, 6])
        .height(DIVIDER)
        .into(),
        Item::Command(action) => {
            let Some(line) = snapshot.line(*action) else {
                return Space::new().into();
            };
            let lead: Element<'a, Message> =
                match (line.checked, icons.get(*action, IconSize::Menu, lift)) {
                    (Some(on), _) => tick(on),
                    (None, Some(handle)) => cell(image(handle).into()).into(),
                    (None, None) => tick(false),
                };
            let keys = text(line.chord.clone().unwrap_or_default())
                .size(TEXT)
                .color(look::color(if line.enabled {
                    p.text_weak
                } else {
                    p.text_disabled
                }));
            entry(
                row![lead, name(line.label.clone(), !line.enabled), keys]
                    .align_y(iced::Alignment::Center)
                    .into(),
                line.enabled.then_some(Message::Perform(*action)),
                Message::OpenSub(None),
            )
        }
        Item::Submenu(submenu) => entry(
            row![
                tick(false),
                name(submenu.label().to_owned(), false),
                text("▸").size(TEXT)
            ]
            .align_y(iced::Alignment::Center)
            .into(),
            Some(Message::OpenSub(Some(*submenu))),
            Message::OpenSub(Some(*submenu)),
        ),
        Item::Recent(slot, label) => entry(
            row![tick(false), name(label.clone(), false)].into(),
            Some(Message::OpenRecent(*slot)),
            Message::OpenSub(Some(Submenu::Recent)),
        ),
        Item::Document(index, label, current) => entry(
            row![tick(*current), name(label.clone(), false)].into(),
            Some(Message::SwitchDoc(*index)),
            Message::OpenSub(None),
        ),
        Item::Note(label) => entry(
            row![tick(false), name((*label).to_owned(), true)].into(),
            None,
            Message::OpenSub(Some(Submenu::Recent)),
        ),
    }
}
