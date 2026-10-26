//! The look of the window: the colour table.

use pdftouch_app::theme::{Rgb, ThemeKind};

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
