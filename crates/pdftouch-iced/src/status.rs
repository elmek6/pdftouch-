//! The status bar: what was last said and where the pointer is, then the continuous-scrolling
//! switch, the page steps and box, and the zoom list.

use iced::widget::{Space, button, checkbox, container, image, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};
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
        text(status).size(TEXT),
        Space::new().width(Length::Fill),
        text(coord).size(TEXT).color(look::color(p.text_weak)),
        Space::new().width(16),
    ]
    .align_y(Alignment::Center);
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
