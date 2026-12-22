//! The status bar: what was last said and where the pointer is, then the continuous-scrolling
//! switch, the page steps and box, and the zoom list.

use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, checkbox, container, image, pick_list, row, text, text_input, tooltip,
};
use iced::{Alignment, Color, Element, Length};
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::ZOOM_STEPS;
use pdftouch_ui::icons::IconSize;
use pdftouch_ui::theme::Palette;
use pdftouch_ui::view::Fit;

use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::Snapshot;
use crate::{Message, PAGE_BOX_ID};

/// The height of the status bar.
pub const HEIGHT: f32 = 30.0;

/// The entries of the zoom list: the fits, then the percentages.
fn zoom_choices() -> Vec<String> {
    Fit::ALL
        .iter()
        .map(|fit| fit.label().to_owned())
        .chain(ZOOM_STEPS.iter().map(|percent| format!("{percent}%")))
        .collect()
}

/// The MCP switch: `MCP:Off` while off; grey while the gate listens, green while an assistant is
/// connected, red while its write waits for an answer. Its tip says where the gate is (or why it
/// cannot start).
fn ai_switch<'a>(snapshot: &'a Snapshot, p: Palette) -> Element<'a, Message> {
    let grey = look::color(p.separator);
    let dark = look::color(p.text);
    let (label, ground, text_color, tip) = if snapshot.ai_write {
        (
            "MCP",
            Color::from_rgb8(200, 40, 40),
            Color::WHITE,
            "An assistant asks to write a file.",
        )
    } else if snapshot.ai_connected {
        (
            "MCP",
            Color::from_rgb8(40, 150, 60),
            Color::WHITE,
            "An assistant is connected. Click to stop letting assistants in.",
        )
    } else if snapshot.ai_access {
        (
            "MCP",
            grey,
            dark,
            "Assistants may ask to connect. Click to stop.",
        )
    } else {
        (
            "MCP:Off",
            grey,
            dark,
            "MCP is off. Click to let assistants ask to connect.",
        )
    };
    let tip = if snapshot.ai_gate.is_empty() {
        tip.to_owned()
    } else {
        format!("{tip}\n{}", snapshot.ai_gate)
    };
    tooltip(
        button(text(label).size(TEXT))
            .padding([1, 8])
            .style(look::tinted(ground, text_color))
            .on_press(Message::Perform(Action::AiAccess)),
        container(text(tip).size(TEXT))
            .padding(4)
            .style(look::framed(p, p.menu)),
        tooltip::Position::Top,
    )
    .into()
}

/// The status bar.
pub fn view<'a>(
    snapshot: &'a Snapshot,
    status: &'a str,
    coord: &'a str,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let step = |action: Action| {
        let face: Element<'a, Message> = match icons.get(action, IconSize::Menu, lift) {
            Some(handle) => image(handle).width(16).height(16).into(),
            None => text(action.arrow()).size(TEXT).into(),
        };
        button(face)
            .padding(3)
            .style(look::flat(p, false))
            .on_press_maybe(snapshot.enabled(action).then_some(Message::Perform(action)))
    };
    let mut bar = row![
        // a long message (a saved file's path) is cut, the boxes on the right keep their place
        container(text(status).size(TEXT).wrapping(Wrapping::None))
            .width(Length::Fill)
            .clip(true),
        text(coord).size(TEXT).color(look::color(p.text_weak)),
        Space::new().width(16),
    ]
    .align_y(Alignment::Center);
    if snapshot.fillable {
        bar = bar
            .push(tooltip(
                button(text("Fillable form").size(TEXT))
                    .padding([1, 8])
                    .style(look::tinted(
                        Color::from_rgb8(0xc8, 0xdc, 0xfa),
                        Color::from_rgb8(0x10, 0x30, 0x70),
                    ))
                    .on_press(Message::Perform(Action::HighlightFields)),
                container(
                    text(
                        "This document has fields to fill in. Click to switch the blue highlight.",
                    )
                    .size(TEXT),
                )
                .padding(4)
                .style(look::framed(p, p.menu)),
                tooltip::Position::Top,
            ))
            .push(Space::new().width(10));
    }
    bar = bar
        .push(ai_switch(snapshot, p))
        .push(Space::new().width(10));
    if snapshot.has_doc {
        bar = bar
            .push(
                checkbox(snapshot.continuous)
                    .label("Continuous scrolling")
                    .size(16)
                    .text_size(TEXT)
                    .on_toggle(|_| Message::Perform(Action::ContinuousScrolling)),
            )
            .push(Space::new().width(10))
            .push(step(Action::FirstPage))
            .push(step(Action::PreviousPage))
            .push(
                text_input("", &snapshot.page_box)
                    .id(PAGE_BOX_ID)
                    .on_input(Message::PageBox)
                    .on_submit(Message::PageSubmit)
                    .size(TEXT)
                    .padding(2)
                    .width(48)
                    .align_x(Alignment::Center),
            )
            .push(text(format!(" / {}", snapshot.pages)).size(TEXT))
            .push(step(Action::NextPage))
            .push(step(Action::LastPage))
            .push(Space::new().width(10))
            .push(
                pick_list(
                    zoom_choices(),
                    Some(snapshot.zoom.clone()),
                    Message::ZoomPicked,
                )
                .text_size(TEXT)
                .menu_style(look::list_menu)
                .padding(2)
                .width(110),
            );
    }
    container(bar.spacing(2))
        .padding([0, 8])
        .width(Length::Fill)
        .height(HEIGHT)
        .center_y(HEIGHT)
        .style(look::panel(p, None))
        .into()
}
