//! The menu bar and its drop-downs, drawn from `pdftouch_ui::menu`: greyed-out lines, ticks for
//! switches, shortcut text, icons, submenus that open to the right, the recent files and the
//! open documents.
//!
//! Every title and every line has a fixed size, so where a drop-down goes (under its title,
//! a submenu beside its line) is arithmetic, not a measurement.

use iced::widget::{Space, button, column, container, image, mouse_area, row, stack, text};
use iced::{Element, Length, Padding, Point, Rectangle, Size};
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::menu::{CONTEXT_MENU, Entry, Menu, Submenu};
use pdftouch_ui::theme::Palette;

use crate::Message;
use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::{Snapshot, Tab};
use crate::titlebar;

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
    /// The right-click menu of the page, open at this place of the window.
    pub context: Option<(f32, f32)>,
    /// The recent files under the Open button, which is at this place of the window.
    pub recent: Option<Rectangle>,
}

impl MenuState {
    /// Whether any menu is open.
    pub fn any_open(&self) -> bool {
        self.open.is_some() || self.context.is_some() || self.recent.is_some()
    }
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
        // the letter that opens it with Alt is underlined, as in the earlier Slint window
        let [before, mark, after] = pdftouch_ui::menu::title_parts(*menu);
        let face = iced::widget::rich_text::<'_, (), _, _, _>([
            iced::widget::span(before),
            iced::widget::span(mark).underline(true),
            iced::widget::span(after),
        ])
        .size(TEXT)
        .color(look::color(p.text));
        let title = button(face)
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
        place(dropdown, left, titlebar::HEIGHT + BAR_HEIGHT),
    ];
    if let Some((submenu, y)) = flyout {
        let recent = (submenu == Submenu::Recent).then_some(snapshot);
        let lines = items(submenu.entries(), recent, None);
        let pane = pane(&lines, snapshot, icons, p, lift);
        parts.push(place(
            pane,
            left + WIDTH - 2.0,
            titlebar::HEIGHT + BAR_HEIGHT + y,
        ));
    }
    Some(stack(parts).into())
}

/// The height of the lines before a submenu's line.
fn offset_of(lines: &[Item], submenu: Submenu) -> f32 {
    let mut at = PAD;
    for line in lines {
        if matches!(line, Item::Submenu(s) if *s == submenu) {
            break;
        }
        at += line.height();
    }
    at
}

/// The page's right-click menu at `at`, kept inside a window of `window`'s size; its open
/// submenu hangs beside it (on the left when the right has no room).
pub fn context_layer<'a>(
    snapshot: &'a Snapshot,
    state: MenuState,
    window: Size,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Option<Element<'a, Message>> {
    let (x, y) = state.context?;
    let lines = items(CONTEXT_MENU, None, None);
    let height = lines.iter().map(Item::height).sum::<f32>() + 2.0 * PAD;
    let left = x.min(window.width - WIDTH).max(0.0);
    let top = y.min(window.height - height).max(0.0);
    let mut parts: Vec<Element<'a, Message>> = vec![
        mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Message::CloseMenu)
            .on_right_press(Message::CloseMenu)
            .into(),
        place(pane(&lines, snapshot, icons, p, lift), left, top),
    ];
    if let Some(submenu) = state.sub {
        let sub_lines = items(submenu.entries(), None, None);
        let beside = if left + 2.0 * WIDTH - 2.0 <= window.width {
            left + WIDTH - 2.0
        } else {
            (left - WIDTH + 2.0).max(0.0)
        };
        let sub_top = top + offset_of(&lines, submenu);
        parts.push(place(
            pane(&sub_lines, snapshot, icons, p, lift),
            beside,
            sub_top,
        ));
    }
    Some(stack(parts).into())
}

/// Where the list of recent files lies under the Open button at `open`: kept inside the
/// window's width, joined to the button so that the pointer can go from one to the other.
fn recent_place(snapshot: &Snapshot, open: Rectangle, window: Size) -> Rectangle {
    let lines = items(Submenu::Recent.entries(), Some(snapshot), None);
    Rectangle {
        x: open.x.min(window.width - WIDTH).max(0.0),
        y: open.y + open.height - 1.0,
        width: WIDTH,
        height: lines.iter().map(Item::height).sum::<f32>() + 2.0 * PAD,
    }
}

/// Whether the pointer at `at` still holds the list of recent files open: it is over the
/// Open button or over the list.
pub fn recent_holds(snapshot: &Snapshot, open: Rectangle, window: Size, at: Point) -> bool {
    open.contains(at) || recent_place(snapshot, open, window).contains(at)
}

/// The recent files under the Open button. Nothing covers the rest of the window: the list
/// goes away when the pointer leaves it, and Open itself stays clickable.
pub fn recent_layer<'a>(
    snapshot: &'a Snapshot,
    state: MenuState,
    window: Size,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Option<Element<'a, Message>> {
    let open = state.recent?;
    let lines = items(Submenu::Recent.entries(), Some(snapshot), None);
    let at = recent_place(snapshot, open, window);
    Some(place(pane(&lines, snapshot, icons, p, lift), at.x, at.y))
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

#[cfg(test)]
mod tests {
    use super::*;
    use pdftouch_ui::controller::Controller;
    use pdftouch_ui::store::Store;

    #[test]
    fn every_line_of_the_context_menu_is_in_the_snapshot() {
        let mut ctl = Controller::new(Store::in_memory());
        let snapshot = Snapshot::take(&mut ctl, false);
        for entry in CONTEXT_MENU {
            if let Entry::Command(action) = entry {
                assert!(snapshot.line(*action).is_some(), "{action:?}");
            }
        }
    }

    #[test]
    fn a_submenu_hangs_beside_its_own_line() {
        let lines = items(CONTEXT_MENU, None, None);
        let graphics = offset_of(&lines, Submenu::AddGraphics);
        let image = offset_of(&lines, Submenu::AddImage);
        assert_eq!(image - graphics, ROW);
        assert!(graphics > PAD);
    }
}
