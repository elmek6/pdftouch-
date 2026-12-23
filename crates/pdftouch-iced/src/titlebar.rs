//! The window's own title bar (the system's is switched off): the program's name, the tabs of
//! the open documents, a place to drag the window by and the three window buttons. Also the
//! thin edges a window without a system frame is resized by.

use iced::widget::{Space, button, container, image, mouse_area, row, stack, text};
use iced::window::Direction;
use iced::{Alignment, Color, Element, Length, mouse};
use pdftouch_ui::theme::Palette;

use crate::icons::Icons;
use crate::look::{self, TEXT};
use crate::snapshot::Snapshot;
use crate::{Message, appicon, tabs};

/// The height of the title bar.
pub const HEIGHT: f32 = 32.0;
/// The width of one window button.
const BUTTON: f32 = 46.0;
/// The room of the program's icon and name (longer while an assistant is connected).
const BRAND: f32 = 130.0;
const BRAND_AI: f32 = 240.0;
/// The room between the name and the first tab.
const GAP: f32 = 24.0;
/// What always stays free of tabs, to drag the window by.
const GRIP: f32 = 48.0;
/// How thick the edges are and how long the corner pieces.
const EDGE: f32 = 4.0;
const CORNER: f32 = 8.0;

/// What a window button or the bar does.
#[derive(Debug, Clone, Copy)]
pub enum Frame {
    Drag,
    Minimize,
    Maximize,
    Resize(Direction),
}

/// How the window is just now.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub width: f32,
    pub maximized: bool,
    pub ai_connected: bool,
    /// A dialog waits: the window can still be moved and closed, the tabs wait.
    pub blocked: bool,
}

/// The title bar.
pub fn view<'a>(
    snapshot: &'a Snapshot,
    state: State,
    icons: &Icons,
    p: Palette,
    lift: u8,
) -> Element<'a, Message> {
    let brand_width = if state.ai_connected { BRAND_AI } else { BRAND };
    let name = if state.ai_connected {
        "PDFTouch - AI connected"
    } else {
        "PDFTouch"
    };
    let face: Element<'a, Message> = match appicon::title_handle() {
        Some(handle) => image(handle).width(16).height(16).into(),
        None => Space::new().width(16).into(),
    };
    let brand = drag_area(
        container(
            row![face, text(name).size(TEXT)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([0, 10])
        .width(brand_width)
        .center_y(HEIGHT),
    );
    let mut bar = row![brand, drag_area(Space::new().width(GAP).height(HEIGHT))]
        .height(HEIGHT)
        .align_y(Alignment::End);
    if !snapshot.tabs_vertical && !snapshot.tabs.is_empty() {
        let room = state.width - brand_width - GAP - GRIP - 3.0 * BUTTON;
        bar = bar.push(tabs::strip(snapshot, room.max(0.0), icons, p, lift));
    }
    bar = bar.push(drag_area(Space::new().width(Length::Fill).height(HEIGHT)));
    let middle = if state.maximized { "❐" } else { "□" };
    bar = bar
        .push(window_button(
            "—",
            p,
            false,
            Message::Frame(Frame::Minimize),
        ))
        .push(window_button(
            middle,
            p,
            false,
            Message::Frame(Frame::Maximize),
        ))
        .push(window_button("×", p, true, Message::CloseRequested));
    let bar = container(bar)
        .width(Length::Fill)
        .height(HEIGHT)
        .style(look::panel(p, Some(p.button)));
    if state.blocked {
        // the tabs are covered by a sheet that only takes the press
        let room = state.width - brand_width - GAP - 3.0 * BUTTON;
        let cover = container(drag_area(Space::new().width(room.max(0.0)).height(HEIGHT)))
            .padding(iced::Padding::default().left(brand_width + GAP));
        stack![bar, cover].into()
    } else {
        bar.into()
    }
}

/// A part of the bar the window is dragged by; a double click maximizes it or puts it back.
fn drag_area<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    mouse_area(content)
        .on_press(Message::Frame(Frame::Drag))
        .on_double_click(Message::Frame(Frame::Maximize))
        .into()
}

fn window_button<'a>(
    glyph: &'a str,
    p: Palette,
    closes: bool,
    message: Message,
) -> Element<'a, Message> {
    button(
        container(text(glyph).size(TEXT))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(BUTTON)
    .height(HEIGHT)
    .padding(0)
    .style(move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (ground, ink) = match (hovered, closes) {
            (true, true) => (Some(Color::from_rgb8(0xe8, 0x11, 0x23)), Color::WHITE),
            (true, false) => (Some(look::color(p.selected)), look::color(p.text)),
            (false, _) => (None, look::color(p.text)),
        };
        button::Style {
            background: ground.map(iced::Background::Color),
            text_color: ink,
            ..button::Style::default()
        }
    })
    .on_press(message)
    .into()
}

/// The edges and corners the window is resized by, to lie over everything.
pub fn resize_edges<'a>() -> Element<'a, Message> {
    use Alignment::{Center, End, Start};
    use Length::{Fill, Fixed};
    use mouse::Interaction::{
        ResizingDiagonallyDown as Down, ResizingDiagonallyUp as Up, ResizingHorizontally as Across,
        ResizingVertically as Along,
    };
    let parts = [
        (Direction::North, Along, Fill, Fixed(EDGE), Center, Start),
        (Direction::South, Along, Fill, Fixed(EDGE), Center, End),
        (Direction::West, Across, Fixed(EDGE), Fill, Start, Center),
        (Direction::East, Across, Fixed(EDGE), Fill, End, Center),
        (
            Direction::NorthWest,
            Down,
            Fixed(CORNER),
            Fixed(CORNER),
            Start,
            Start,
        ),
        (
            Direction::NorthEast,
            Up,
            Fixed(CORNER),
            Fixed(CORNER),
            End,
            Start,
        ),
        (
            Direction::SouthWest,
            Up,
            Fixed(CORNER),
            Fixed(CORNER),
            Start,
            End,
        ),
        (
            Direction::SouthEast,
            Down,
            Fixed(CORNER),
            Fixed(CORNER),
            End,
            End,
        ),
    ];
    stack(parts.map(|(direction, pointer, width, height, x, y)| {
        container(
            mouse_area(Space::new().width(width).height(height))
                .interaction(pointer)
                .on_press(Message::Frame(Frame::Resize(direction))),
        )
        .width(Fill)
        .height(Fill)
        .align_x(x)
        .align_y(y)
        .into()
    }))
    .into()
}
