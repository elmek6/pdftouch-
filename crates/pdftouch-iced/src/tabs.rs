//! The strip of open documents: a row of tabs that share the width (and the row scrolls when
//! they cannot shrink more), or a list down the left side, as Settings says.

use iced::widget::text::Wrapping;
use iced::widget::{Space, button, column, container, image, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length};
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::tabs::tab_width;
use pdftouch_ui::theme::Palette;

use crate::Message;
use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::{Snapshot, Tab};

/// The height of the horizontal strip.
pub const HEIGHT: f32 = 30.0;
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
        mouse_area(
            row![face, text(name).size(TEXT).wrapping(Wrapping::None)]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        )
        .on_press(Message::SwitchDoc(index)),
        text(tab.tip.clone()).size(12),
        iced::widget::tooltip::Position::Bottom,
    )
    .style(look::framed(p, p.menu));
    let close = button(text("×").size(TEXT))
        .padding([0, 5])
        .style(look::flat(p, false))
        .on_press(Message::CloseTab(index));
    let ground = if tab.current { p.window } else { p.button };
    container(
        row![label, close]
            .align_y(Alignment::Center)
            .padding([0, 6]),
    )
    .width(Length::Fixed(width))
    .height(HEIGHT - 3.0)
    .center_y(HEIGHT - 3.0)
    .clip(true)
    .style(move |theme| {
        let mut style = look::framed(p, ground)(theme);
        if tab.current {
            style.border.color = look::color(p.accent);
        }
        style
    })
    .into()
}

/// The horizontal strip, `room` pixels wide.
pub fn strip<'a>(
    snapshot: &'a Snapshot,
    room: f32,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let width = tab_width(room - 8.0, snapshot.tabs.len());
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
    .padding(iced::Padding::default().top(3).left(4).right(4))
    .width(Length::Fill)
    .height(HEIGHT)
    .style(look::panel(p, Some(p.bar_line)))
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
