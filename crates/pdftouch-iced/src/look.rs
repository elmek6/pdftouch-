//! The colours and widget styles of the window, from the palette of `pdftouch_ui::theme`.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};
use pdftouch_ui::theme::{Palette, Rgb};

/// The size of the text in bars and panels.
pub const TEXT: f32 = 14.0;

/// A palette colour as an iced colour.
pub fn color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.r, rgb.g, rgb.b)
}

/// A flat panel of this colour (`None`: the palette's window colour).
pub fn panel(p: Palette, ground: Option<Rgb>) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color(ground.unwrap_or(p.window)))),
        text_color: Some(color(p.text)),
        ..container::Style::default()
    }
}

/// A panel with a thin edge all round.
pub fn framed(p: Palette, ground: Rgb) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color(ground))),
        text_color: Some(color(p.text)),
        border: Border {
            color: color(p.separator),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// A button that is flat until the pointer is over it; `on` keeps it pressed-looking.
pub fn flat(p: Palette, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let disabled = status == button::Status::Disabled;
        let ground = if on {
            Some(p.selected)
        } else if hovered {
            Some(p.hover)
        } else {
            None
        };
        button::Style {
            background: ground.map(|rgb| Background::Color(color(rgb))),
            text_color: color(if disabled { p.text_disabled } else { p.text }),
            border: Border {
                color: if hovered || on {
                    color(p.hover_edge)
                } else {
                    Color::TRANSPARENT
                },
                width: if hovered || on { 1.0 } else { 0.0 },
                radius: 2.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// A button of one fixed colour (the mode switch).
pub fn tinted(ground: Color, text: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: Some(Background::Color(ground)),
        text_color: text,
        border: Border {
            radius: 2.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}
