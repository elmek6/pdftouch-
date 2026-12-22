//! The colours and widget styles of the window, from the palette of `pdftouch_ui::theme`.

use iced::overlay::menu;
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

/// A dialog's push button, as the earlier Slint `CompactButton`: `primary` is the default answer.
pub fn compact(p: Palette, primary: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = status == button::Status::Disabled;
        let hovered = status == button::Status::Hovered;
        let ground = match status {
            button::Status::Pressed => p.pressed,
            _ if (hovered || primary) && !disabled => p.hover,
            _ => p.button,
        };
        let edge = if disabled {
            p.separator
        } else if primary || hovered {
            p.hover_edge
        } else {
            p.button_edge
        };
        button::Style {
            background: Some(Background::Color(color(ground))),
            text_color: color(if disabled { p.text_disabled } else { p.text }),
            border: Border {
                color: color(edge),
                width: 1.0,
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

/// The open list of a `pick_list`: a pale blue under the pointer's row, with black text
/// (iced's own dark accent cannot be read).
pub fn list_menu(theme: &Theme) -> menu::Style {
    menu::Style {
        selected_background: Color::from_rgb8(0xcc, 0xe4, 0xff).into(),
        selected_text_color: Color::BLACK,
        ..menu::default(theme)
    }
}

/// iced's theme made from the window's palette, so that the widgets drawn with iced's own
/// styles (text boxes, lists, check boxes, scroll bars, dialog buttons) match the rest in the
/// light and the dark theme alike.
pub fn theme(kind: pdftouch_ui::theme::ThemeKind, p: Palette) -> Theme {
    let name = match kind {
        pdftouch_ui::theme::ThemeKind::Light => "PDF Touch+ Light",
        pdftouch_ui::theme::ThemeKind::Dark => "PDF Touch+ Dark",
    };
    Theme::custom(
        name,
        iced::theme::Palette {
            background: color(p.input),
            text: color(p.text),
            // a pale blue: iced fills its buttons and check boxes with it, under dark text
            primary: match kind {
                pdftouch_ui::theme::ThemeKind::Light => Color::from_rgb8(0xb3, 0xd7, 0xff),
                pdftouch_ui::theme::ThemeKind::Dark => color(p.accent),
            },
            success: Color::from_rgb8(0x2e, 0x9e, 0x44),
            warning: Color::from_rgb8(0xe0, 0xa0, 0x00),
            danger: color(p.error),
        },
    )
}
