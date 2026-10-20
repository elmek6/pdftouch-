//! The look of the window: every colour and measure in one place.
//!
//! The colour table ([`Palette`]) and the measures ([`Metrics`]) are plain data and need
//! no window, so they are tested on their own. Only [`Theme::apply`] and [`paint`] turn
//! them into `egui` styles and colours. The light theme is the Python original's: the
//! `STYLE` sheet of its main window on top of the Fusion style (page area #a0a0a0, hover
//! #e5f1fb with a #3399ff edge, selection #cce4f7).

use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Shadow, Stroke, TextStyle, vec2};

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

    /// The colours and measures of the look.
    pub fn theme(self) -> Theme {
        Theme {
            kind: self,
            colors: match self {
                Self::Light => Palette::LIGHT,
                Self::Dark => Palette::DARK,
            },
            metrics: Metrics::STANDARD,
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
        accent: Rgb::hex(0x0078d7),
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

/// Every size of the window, in points unless it says otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// The rounding of buttons, menus and boxes.
    pub corner: u8,
    /// The gap between two toolbar buttons.
    pub tool_gap: f32,
    /// The space around an icon inside its button.
    pub tool_pad: f32,
    /// The room a toolbar separator takes.
    pub tool_separator: f32,
    /// How much of an icon shows while its command cannot be used (0–255).
    pub disabled_icon_alpha: u8,
    /// The size of ordinary text.
    pub body: f32,
    /// The size of small print.
    pub small: f32,
    /// The size of headings.
    pub heading: f32,
}

impl Metrics {
    /// A little smaller and tighter than egui's own, in the mood of Windows 7.
    pub const STANDARD: Metrics = Metrics {
        corner: 2,
        tool_gap: 1.0,
        tool_pad: 3.0,
        tool_separator: 9.0,
        disabled_icon_alpha: 80,
        body: 12.5,
        small: 10.5,
        heading: 17.0,
    };
}

/// A look: its colours and its measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// Which look this is.
    pub kind: ThemeKind,
    /// Its colours.
    pub colors: Palette,
    /// Its measures.
    pub metrics: Metrics,
}

/// A colour as `egui` holds it.
pub fn paint(color: Rgb) -> Color32 {
    Color32::from_rgb(color.r, color.g, color.b)
}

impl Theme {
    /// Give the window this look.
    pub fn apply(&self, ctx: &egui::Context) {
        let which = match self.kind {
            ThemeKind::Light => egui::Theme::Light,
            ThemeKind::Dark => egui::Theme::Dark,
        };
        ctx.set_theme(match self.kind {
            ThemeKind::Light => egui::ThemePreference::Light,
            ThemeKind::Dark => egui::ThemePreference::Dark,
        });
        ctx.set_style_of(which, self.style(which));
    }

    /// How the titles of the menu bar look: flat, with a frame under the mouse and while
    /// their menu is open.
    pub fn bar_style(&self) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
        let c = self.colors;
        move |style: &mut egui::Style| {
            egui::containers::menu::menu_style(style);
            let line = Stroke::new(1.0_f32, paint(c.hover_edge));
            let widgets = &mut style.visuals.widgets;
            widgets.hovered.bg_stroke = line;
            widgets.open.bg_stroke = line;
            widgets.open.weak_bg_fill = paint(c.selected);
        }
    }

    /// How the lines of a menu look: flat, and the line under the mouse is lit and edged.
    pub fn popup_style(&self) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
        let c = self.colors;
        move |style: &mut egui::Style| {
            egui::containers::menu::menu_style(style);
            let widgets = &mut style.visuals.widgets;
            widgets.hovered.weak_bg_fill = paint(c.selected);
            widgets.hovered.bg_stroke = Stroke::new(1.0_f32, paint(c.hover_edge));
            widgets.active.weak_bg_fill = paint(c.pressed);
            widgets.active.bg_stroke = Stroke::new(1.0_f32, paint(c.hover_edge));
        }
    }

    /// The `egui` style that goes with the look.
    fn style(&self, which: egui::Theme) -> egui::Style {
        let (c, m) = (&self.colors, &self.metrics);
        let mut style = egui::Style {
            visuals: match which {
                egui::Theme::Light => egui::Visuals::light(),
                egui::Theme::Dark => egui::Visuals::dark(),
            },
            ..egui::Style::default()
        };

        style.text_styles = [
            (TextStyle::Heading, FontId::proportional(m.heading)),
            (TextStyle::Body, FontId::proportional(m.body)),
            (TextStyle::Button, FontId::proportional(m.body)),
            (TextStyle::Small, FontId::proportional(m.small)),
            (TextStyle::Monospace, FontId::monospace(m.body - 0.5)),
        ]
        .into();

        let spacing = &mut style.spacing;
        spacing.item_spacing = vec2(6.0, 3.0);
        spacing.button_padding = vec2(6.0, 2.0);
        spacing.interact_size = vec2(24.0, 20.0);
        spacing.menu_margin = Margin::same(2);
        spacing.window_margin = Margin::same(8);
        spacing.menu_spacing = 0.0;

        let corner = CornerRadius::same(m.corner);
        let line = |color: Rgb| Stroke::new(1.0_f32, paint(color));
        let visuals = &mut style.visuals;
        visuals.dark_mode = which == egui::Theme::Dark;
        visuals.panel_fill = paint(c.window);
        visuals.window_fill = paint(c.menu);
        visuals.window_stroke = line(c.button_edge);
        visuals.window_corner_radius = corner;
        visuals.menu_corner_radius = corner;
        visuals.extreme_bg_color = paint(c.input);
        visuals.text_edit_bg_color = Some(paint(c.input));
        visuals.faint_bg_color = paint(c.window);
        visuals.hyperlink_color = paint(c.accent);
        visuals.error_fg_color = paint(c.error);
        visuals.weak_text_color = Some(paint(c.text_weak));
        visuals.window_shadow = Shadow {
            offset: [2, 3],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(60),
        };
        visuals.popup_shadow = visuals.window_shadow;
        visuals.selection.bg_fill = paint(c.selected);
        visuals.selection.stroke = Stroke::new(1.0_f32, paint(c.text));

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = paint(c.window);
        widgets.noninteractive.weak_bg_fill = paint(c.window);
        widgets.noninteractive.bg_stroke = line(c.separator);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, paint(c.text));
        widgets.inactive.bg_fill = paint(c.button);
        widgets.inactive.weak_bg_fill = paint(c.button);
        widgets.inactive.bg_stroke = line(c.button_edge);
        widgets.inactive.fg_stroke = Stroke::new(1.0_f32, paint(c.text));
        widgets.hovered.bg_fill = paint(c.hover);
        widgets.hovered.weak_bg_fill = paint(c.hover);
        widgets.hovered.bg_stroke = line(c.hover_edge);
        widgets.hovered.fg_stroke = Stroke::new(1.0_f32, paint(c.text));
        widgets.active.bg_fill = paint(c.pressed);
        widgets.active.weak_bg_fill = paint(c.pressed);
        widgets.active.bg_stroke = line(c.hover_edge);
        widgets.active.fg_stroke = Stroke::new(1.0_f32, paint(c.text));
        widgets.open.bg_fill = paint(c.selected);
        widgets.open.weak_bg_fill = paint(c.selected);
        widgets.open.bg_stroke = line(c.hover_edge);
        widgets.open.fg_stroke = Stroke::new(1.0_f32, paint(c.text));
        for state in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.corner_radius = corner;
            state.expansion = 0.0;
        }
        style
    }
}
