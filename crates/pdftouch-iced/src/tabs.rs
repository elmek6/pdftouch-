//! The strip of open documents: a row of tabs in the title bar that share the width (and the
//! row scrolls when they cannot shrink more), or a list down the left side, as Settings says.

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, image, mouse_area, row, scrollable, text};
use iced::{Alignment, Color, Element, Length};
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::tabs::tab_width;
use pdftouch_ui::theme::Palette;

use crate::Message;
use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::{Snapshot, Tab};

/// The height of a tab.
const HEIGHT: f32 = 28.0;
/// The line over the current tab.
const MARK: f32 = 2.0;
/// The width of the vertical list.
pub const LIST_WIDTH: f32 = 170.0;

/// One tab: the picture or PDF icon, the name (with a dot when unsaved) and a close button.
fn tab_view<'a>(
    index: usize,
    tab: &'a Tab,
    width: f32,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let kind = if tab.picture {
        Action::AddImageFile
    } else {
        Action::ImportPages
    };
    let face: Element<'a, Message> = match icons.get(kind, IconSize::Menu, lift) {
        Some(handle) => image(handle).width(16).height(16).into(),
        None => Space::new().width(16).into(),
    };
    let name = if tab.dirty {
        format!("● {}", tab.name)
    } else {
        tab.name.clone()
    };
    let label = iced::widget::tooltip(
        row![face, text(name).size(TEXT).wrapping(Wrapping::None)]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(Length::Fill),
        text(tab.tip.clone()).size(12),
        iced::widget::tooltip::Position::Bottom,
    )
    .style(look::framed(p, p.menu));
    let current = tab.current;
    let close = button(text("\u{d7}").size(TEXT))
        .padding([0, 5])
        .style(move |theme, status| {
            // the current tab's button is red, as Qt draws it
            let mut style = look::flat(p, false)(theme, status);
            if current {
                style.background = Some(iced::Background::Color(look::color(p.error)));
                style.text_color = Color::WHITE;
            }
            style
        })
        .on_press(Message::CloseTab(index));
    let ground = if current { p.menu } else { p.button };
    let mark = container(Space::new())
        .width(Length::Fill)
        .height(MARK)
        .style(look::panel(
            p,
            Some(if current { p.accent } else { ground }),
        ));
    let body = row![label, close]
        .align_y(Alignment::Center)
        .padding([0, 6])
        .height(HEIGHT - MARK);
    // the whole tab takes the press (the close button takes its own first), so that none of it
    // drags the window
    mouse_area(
        container(column![mark, body])
            .width(Length::Fixed(width))
            .height(HEIGHT)
            .clip(true)
            .style(look::framed(p, ground)),
    )
    .on_press(Message::SwitchDoc(index))
    .into()
}

/// The horizontal strip, at most `room` pixels wide.
pub fn strip<'a>(
    snapshot: &'a Snapshot,
    room: f32,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let count = snapshot.tabs.len();
    let width = tab_width(room, count);
    let wanted = count as f32 * (width + 2.0);
    let tabs = row(snapshot
        .tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| tab_view(index, tab, width, icons, p, lift)))
    .spacing(2);
    container(
        scrollable(tabs).direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        )),
    )
    .width(wanted.min(room))
    .height(HEIGHT)
    .into()
}

/// The vertical list.
pub fn list<'a>(
    snapshot: &'a Snapshot,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let tabs = column(
        snapshot
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| tab_view(index, tab, LIST_WIDTH - 8.0, icons, p, lift)),
    )
    .spacing(2);
    container(scrollable(tabs))
        .padding(4)
        .width(LIST_WIDTH)
        .height(Length::Fill)
        .style(look::panel(p, Some(p.bar_line)))
        .into()
}
