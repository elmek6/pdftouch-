//! The look of the window: every colour in one place.
//!
//! The colour table ([`Palette`]) is plain data and needs no window, so it is tested on its
//! own; the iced front end hands it to the window. The light theme is the Python original's: the
//! `STYLE` sheet of its main window on top of the Fusion style (page area #a0a0a0, hover
//! #e5f1fb with a #3399ff edge, selection #cce4f7).

/// Which of the two looks the window has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ThemeKind {
    /// Dark text on light grey, as in the Python version.
    Light,
    /// Light text on dark grey.
    Dark,
}

impl ThemeKind {
    /// Both looks, in the order the View > Theme menu lists them.
    pub const ALL: [ThemeKind; 2] = [ThemeKind::Light, ThemeKind::Dark];

    /// The name the menu shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// The colours of the look.
    pub fn theme(self) -> Theme {
        Theme {
            kind: self,
            colors: match self {
                Self::Light => Palette::LIGHT,
                Self::Dark => Palette::DARK,
            },
        }
    }
}

/// An opaque colour, kept free of any drawing library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// A colour from a `0xRRGGBB` number.
    pub const fn hex(rgb: u32) -> Self {
        Self {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        }
    }
}

/// Every colour of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The ground of the window, the menu bar, the toolbars and the status bar.
    pub window: Rgb,
    /// The area the page lies on.
    pub page_area: Rgb,
    /// The background of menus and pop-up lists.
    pub menu: Rgb,
    /// The background of text boxes.
    pub input: Rgb,
    /// Dividing lines: toolbar separators, menu separators.
    pub separator: Rgb,
    /// The line under the toolbars and over the status bar.
    pub bar_line: Rgb,
    /// The face of a push button.
    pub button: Rgb,
    /// The edge of a push button and of a menu.
    pub button_edge: Rgb,
    /// A selected line.
    pub selected: Rgb,
    /// Under the mouse.
    pub hover: Rgb,
    /// The edge of what is under the mouse.
    pub hover_edge: Rgb,
    /// While the mouse button is down: a little darker than `hover`.
    pub pressed: Rgb,
    /// Text.
    pub text: Rgb,
    /// Secondary text.
    pub text_weak: Rgb,
    /// The text of a command that cannot be used.
    pub text_disabled: Rgb,
    /// Links and the cursor.
    pub accent: Rgb,
    /// Error messages.
    pub error: Rgb,
    /// How far, in percent, icons are lifted towards white. The FatCow icons have dark
    /// outlines that vanish on a dark ground; lifting them keeps the outline visible
    /// without a plate behind each button.
    pub icon_lift: u8,
}

impl Palette {
    /// The Python version's colours.
    pub const LIGHT: Palette = Palette {
        window: Rgb::hex(0xf0f0f0),
        page_area: Rgb::hex(0xa0a0a0),
        menu: Rgb::hex(0xfcfcfc),
        input: Rgb::hex(0xffffff),
        separator: Rgb::hex(0xc8c8c8),
        bar_line: Rgb::hex(0xd4d4d4),
        button: Rgb::hex(0xe6e6e6),
        button_edge: Rgb::hex(0xbcbcbc),
        selected: Rgb::hex(0xcce4f7),
        hover: Rgb::hex(0xe5f1fb),
        hover_edge: Rgb::hex(0x3399ff),
        pressed: Rgb::hex(0xcce4f7),
        text: Rgb::hex(0x000000),
        text_weak: Rgb::hex(0x606060),
        text_disabled: Rgb::hex(0x9a9a9a),
        // check boxes, radio buttons, the current tab: a light blue (user request 2026-12-18)
        accent: Rgb::hex(0x3399ff),
        error: Rgb::hex(0xaa3c3c),
        icon_lift: 0,
    };

    /// The dark counterpart.
    pub const DARK: Palette = Palette {
        window: Rgb::hex(0x2b2b2b),
        page_area: Rgb::hex(0x1c1c1c),
        menu: Rgb::hex(0x333333),
        input: Rgb::hex(0x1e1e1e),
        separator: Rgb::hex(0x4a4a4a),
        bar_line: Rgb::hex(0x3c3c3c),
        button: Rgb::hex(0x3c3c3c),
        button_edge: Rgb::hex(0x5a5a5a),
        selected: Rgb::hex(0x1f4e79),
        hover: Rgb::hex(0x36485a),
        hover_edge: Rgb::hex(0x3399ff),
        pressed: Rgb::hex(0x2b5f8f),
        text: Rgb::hex(0xe6e6e6),
        text_weak: Rgb::hex(0xa0a0a0),
        text_disabled: Rgb::hex(0x707070),
        accent: Rgb::hex(0x4cc2ff),
        error: Rgb::hex(0xff7b7b),
        icon_lift: 55,
    };
}

/// A look: which one it is and its colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// Which look this is.
    pub kind: ThemeKind,
    /// Its colours.
    pub colors: Palette,
}
