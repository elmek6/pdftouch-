//! The look of the window: the colour table, and that `egui` takes it.

use eframe::egui;
use pdftouch_app::theme::{Rgb, ThemeKind, paint};

#[test]
fn the_light_theme_has_the_python_versions_colours() {
    let light = ThemeKind::Light.theme().colors;
    assert_eq!(light.window, Rgb::hex(0xf0f0f0));
    assert_eq!(light.page_area, Rgb::hex(0xa0a0a0));
    assert_eq!(light.separator, Rgb::hex(0xc8c8c8));
    assert_eq!(light.bar_line, Rgb::hex(0xd4d4d4));
    assert_eq!(light.selected, Rgb::hex(0xcce4f7));
    assert_eq!(light.hover, Rgb::hex(0xe5f1fb));
    assert_eq!(light.hover_edge, Rgb::hex(0x3399ff));
    assert_eq!(
        light.icon_lift, 0,
        "the icons were drawn for a light ground"
    );
}

#[test]
fn a_hex_number_is_split_into_its_three_channels() {
    assert_eq!(
        Rgb::hex(0x3399ff),
        Rgb {
            r: 0x33,
            g: 0x99,
            b: 0xff
        }
    );
}

/// The brightness of a colour, 0 to 255.
fn luma(c: Rgb) -> f32 {
    0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b)
}

#[test]
fn text_reads_on_every_ground_in_both_themes() {
    for kind in ThemeKind::ALL {
        let c = kind.theme().colors;
        for ground in [c.window, c.page_area, c.menu, c.input, c.hover, c.selected] {
            assert!(
                (luma(c.text) - luma(ground)).abs() > 110.0,
                "{kind:?}: text {:?} on {ground:?}",
                c.text
            );
        }
        // a pressed button is a little darker than a hovered one in the light theme
        // and a little lighter in the dark one — either way, different
        assert_ne!(c.pressed, c.hover, "{kind:?}");
    }
}

#[test]
fn the_dark_theme_lifts_the_icons_and_the_light_one_does_not() {
    let (dark, light) = (
        ThemeKind::Dark.theme().colors,
        ThemeKind::Light.theme().colors,
    );
    assert!(dark.icon_lift > 0);
    assert_eq!(light.icon_lift, 0);
    assert!(luma(dark.window) < 80.0);
    assert!(luma(light.window) > 200.0);
}

#[test]
fn both_themes_have_a_name_and_a_theme_of_their_own() {
    assert_eq!(ThemeKind::ALL, [ThemeKind::Light, ThemeKind::Dark]);
    assert_eq!(ThemeKind::Light.label(), "Light");
    assert_eq!(ThemeKind::Dark.label(), "Dark");
    for kind in ThemeKind::ALL {
        assert_eq!(kind.theme().kind, kind);
    }
}

#[test]
fn egui_takes_both_themes_and_the_text_it_must_show_has_glyphs() {
    let ctx = egui::Context::default();
    for kind in ThemeKind::ALL {
        let theme = kind.theme();
        theme.apply(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let visuals = ctx.style().visuals.clone();
            assert_eq!(visuals.panel_fill, paint(theme.colors.window), "{kind:?}");
            assert_eq!(visuals.dark_mode, kind == ThemeKind::Dark);
            assert_eq!(
                visuals.widgets.hovered.bg_stroke.color,
                paint(theme.colors.hover_edge)
            );
            let body = egui::TextStyle::Body.resolve(&ctx.style());
            assert_eq!(body.size, theme.metrics.body);
            // Turkish letters, and the marks the menus and the toolbar use
            let text = "ğüşıöçĞÜŞİÖÇ âîû é ✔ … − ↺ ↻ « »";
            let missing: Vec<char> = text
                .chars()
                .filter(|c| !c.is_whitespace())
                .filter(|c| !ctx.fonts_mut(|fonts| fonts.has_glyph(&body, *c)))
                .collect();
            assert!(missing.is_empty(), "no glyph for {missing:?}");
        });
    }
}
