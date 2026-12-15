//! Live mode: the pure arithmetic behind the assistant's pictures and virtual input on the Win32
//! window. Nothing here touches a window; `live.rs` turns these numbers into Win32 calls.

use pdftouch_mcp::{At, KeyChord, KeyName};

/// The most pixels a picture of the window may have (a 16 megapixel window is far beyond any
/// screen of the program; the picture is cut down to `max_px` afterwards).
pub const MAX_SHOT_PIXELS: i64 = 16_000_000;
/// The longest side a picture of the window may have, in pixels.
pub const MAX_SHOT_SIDE: i32 = 16_384;
/// The steps of a drag between the two points.
pub const DRAG_STEPS: i32 = 8;

/// Virtual key codes that are not letters or digits.
const VK_BACK: u16 = 0x08;
const VK_TAB: u16 = 0x09;
const VK_RETURN: u16 = 0x0D;
const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_PRIOR: u16 = 0x21;
const VK_NEXT: u16 = 0x22;
const VK_END: u16 = 0x23;
const VK_HOME: u16 = 0x24;
const VK_LEFT: u16 = 0x25;
const VK_UP: u16 = 0x26;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_DELETE: u16 = 0x2E;
const VK_F1: u16 = 0x70;
const VK_OEM_PLUS: u16 = 0xBB;
const VK_OEM_MINUS: u16 = 0xBD;

/// One key event of the virtual keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    /// A virtual key going down or up; `extended` keys (arrows, Home...) need the flag.
    Key { vk: u16, up: bool, extended: bool },
    /// One UTF-16 unit of typed text going down or up.
    Unicode { unit: u16, up: bool },
}

/// Why a point cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointError {
    /// The number is not finite.
    NotFinite,
    /// The point is outside the window's client area.
    Outside,
}

/// A point of the mouse in logical window pixels (96 to the inch), as a pixel of the client
/// area on a screen of `dpi`. `client` is the client area's size in pixels.
pub fn client_point(at: At, client: (i32, i32), dpi: u32) -> Result<(i32, i32), PointError> {
    if !at.x.is_finite() || !at.y.is_finite() {
        return Err(PointError::NotFinite);
    }
    let scale = f64::from(dpi.max(1)) / 96.0;
    let (x, y) = ((at.x * scale).round(), (at.y * scale).round());
    let inside = |value: f64, size: i32| value >= 0.0 && value < f64::from(size);
    if inside(x, client.0) && inside(y, client.1) {
        Ok((x as i32, y as i32))
    } else {
        Err(PointError::Outside)
    }
}

/// The points of a drag from `from` to `to`, `DRAG_STEPS` of them, the last one being `to`.
pub fn drag_path(from: (i32, i32), to: (i32, i32)) -> Vec<(i32, i32)> {
    (1..=DRAG_STEPS)
        .map(|step| {
            let along = |a: i32, b: i32| {
                let delta = i64::from(b) - i64::from(a);
                a + (delta * i64::from(step) / i64::from(DRAG_STEPS)) as i32
            };
            (along(from.0, to.0), along(from.1, to.1))
        })
        .collect()
}

/// A screen pixel as the 0..=65535 coordinate `SendInput` takes for the virtual screen that
/// starts at `origin` and is `extent` pixels across.
pub fn normalized(pixel: i32, origin: i32, extent: i32) -> i32 {
    let span = i64::from(extent.max(2) - 1);
    let from_origin = (i64::from(pixel) - i64::from(origin)).clamp(0, span);
    // rounded up from the middle of the pixel, so that it lands on this pixel and not the last
    ((from_origin * 65_535 + span / 2) / span) as i32
}

/// Whether a picture of `width` x `height` pixels is of a size the bridge takes.
pub fn shot_size_ok(width: i32, height: i32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_SHOT_SIDE
        && height <= MAX_SHOT_SIDE
        && i64::from(width) * i64::from(height) <= MAX_SHOT_PIXELS
}

/// The virtual key of a key of the bridge's list.
pub fn virtual_key(key: KeyName) -> u16 {
    if let Some(letter @ ('a'..='z' | '0'..='9')) = key.printed() {
        return u16::from(letter.to_ascii_uppercase() as u8);
    }
    let function = |number: u16| VK_F1 + number;
    match key {
        KeyName::Plus => VK_OEM_PLUS,
        KeyName::Minus => VK_OEM_MINUS,
        KeyName::Enter => VK_RETURN,
        KeyName::Escape => VK_ESCAPE,
        KeyName::Tab => VK_TAB,
        KeyName::Backspace => VK_BACK,
        KeyName::Delete => VK_DELETE,
        KeyName::Home => VK_HOME,
        KeyName::End => VK_END,
        KeyName::PageUp => VK_PRIOR,
        KeyName::PageDown => VK_NEXT,
        KeyName::Left => VK_LEFT,
        KeyName::Right => VK_RIGHT,
        KeyName::Up => VK_UP,
        KeyName::Down => VK_DOWN,
        KeyName::F1 => function(0),
        KeyName::F2 => function(1),
        KeyName::F3 => function(2),
        KeyName::F4 => function(3),
        KeyName::F5 => function(4),
        KeyName::F6 => function(5),
        KeyName::F7 => function(6),
        KeyName::F8 => function(7),
        KeyName::F9 => function(8),
        KeyName::F10 => function(9),
        KeyName::F11 => function(10),
        KeyName::F12 => function(11),
        _ => VK_SPACE,
    }
}

/// Whether a key needs the extended-key flag of `SendInput`.
fn is_extended(vk: u16) -> bool {
    matches!(
        vk,
        VK_PRIOR | VK_NEXT | VK_END | VK_HOME | VK_LEFT | VK_UP | VK_RIGHT | VK_DOWN | VK_DELETE
    )
}

/// The events of one key press: the modifiers down, the key down and up, the modifiers up.
pub fn chord_strokes(chord: KeyChord) -> Vec<Stroke> {
    let modifiers: Vec<u16> = [
        (chord.ctrl, VK_CONTROL),
        (chord.shift, VK_SHIFT),
        (chord.alt, VK_MENU),
    ]
    .into_iter()
    .filter_map(|(held, vk)| held.then_some(vk))
    .collect();
    let vk = virtual_key(chord.key);
    let key = |up: bool| Stroke::Key {
        vk,
        up,
        extended: is_extended(vk),
    };
    let modifier = |vk: u16, up: bool| Stroke::Key {
        vk,
        up,
        extended: false,
    };
    let mut strokes: Vec<Stroke> = modifiers.iter().map(|vk| modifier(*vk, false)).collect();
    strokes.push(key(false));
    strokes.push(key(true));
    strokes.extend(modifiers.iter().rev().map(|vk| modifier(*vk, true)));
    strokes
}

/// The events that type `text`: each UTF-16 unit down and up; a new line is the Enter key.
pub fn text_strokes(text: &str) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    for letter in text.chars() {
        if letter == '\n' {
            for up in [false, true] {
                strokes.push(Stroke::Key {
                    vk: VK_RETURN,
                    up,
                    extended: false,
                });
            }
            continue;
        }
        let mut units = [0u16; 2];
        for unit in letter.encode_utf16(&mut units) {
            strokes.push(Stroke::Unicode {
                unit: *unit,
                up: false,
            });
            strokes.push(Stroke::Unicode {
                unit: *unit,
                up: true,
            });
        }
    }
    strokes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> At {
        At { x, y }
    }

    #[test]
    fn a_logical_point_becomes_a_client_pixel_at_the_screens_dpi() {
        assert_eq!(client_point(at(10.0, 20.0), (800, 600), 96), Ok((10, 20)));
        assert_eq!(client_point(at(10.0, 20.0), (800, 600), 144), Ok((15, 30)));
    }

    #[test]
    fn a_point_outside_the_client_area_or_not_a_number_is_refused() {
        assert_eq!(
            client_point(at(800.0, 0.0), (800, 600), 96),
            Err(PointError::Outside)
        );
        assert_eq!(
            client_point(at(-1.0, 0.0), (800, 600), 96),
            Err(PointError::Outside)
        );
        assert_eq!(
            client_point(at(f64::NAN, 0.0), (800, 600), 96),
            Err(PointError::NotFinite)
        );
        assert_eq!(
            client_point(at(0.0, f64::INFINITY), (800, 600), 96),
            Err(PointError::NotFinite)
        );
        assert_eq!(
            client_point(at(1e300, 0.0), (800, 600), 96),
            Err(PointError::Outside)
        );
    }

    #[test]
    fn a_drag_ends_at_its_end_point() {
        let path = drag_path((0, 0), (80, -40));
        assert_eq!(path.len(), 8);
        assert_eq!(path.first(), Some(&(10, -5)));
        assert_eq!(path.last(), Some(&(80, -40)));
    }

    #[test]
    fn screen_pixels_are_spread_over_the_absolute_range() {
        assert_eq!(normalized(0, 0, 1920), 0);
        assert_eq!(normalized(1919, 0, 1920), 65_535);
        assert_eq!(normalized(-1920, -1920, 3840), 0);
        assert_eq!(normalized(5000, 0, 1920), 65_535, "clamped");
        assert!(
            normalized(5, 0, 0) >= 0,
            "a zero extent does not divide by zero"
        );
    }

    #[test]
    fn a_picture_has_a_limited_size() {
        assert!(shot_size_ok(1920, 1080));
        assert!(!shot_size_ok(0, 100));
        assert!(!shot_size_ok(20_000, 10));
        assert!(!shot_size_ok(16_000, 16_000));
    }

    #[test]
    fn keys_map_to_virtual_keys() {
        assert_eq!(virtual_key(KeyName::A), 0x41);
        assert_eq!(virtual_key(KeyName::Digit7), 0x37);
        assert_eq!(virtual_key(KeyName::F12), 0x7B);
        assert_eq!(virtual_key(KeyName::PageDown), 0x22);
        assert_eq!(virtual_key(KeyName::Plus), 0xBB);
        for key in KeyName::ALL {
            assert_ne!(virtual_key(*key), 0, "{key:?}");
        }
    }

    #[test]
    fn a_chord_holds_its_modifiers_round_the_key() {
        let strokes = chord_strokes(KeyChord {
            key: KeyName::Left,
            ctrl: true,
            shift: false,
            alt: true,
        });
        let key = |vk, up, extended| Stroke::Key { vk, up, extended };
        assert_eq!(
            strokes,
            vec![
                key(VK_CONTROL, false, false),
                key(VK_MENU, false, false),
                key(VK_LEFT, false, true),
                key(VK_LEFT, true, true),
                key(VK_MENU, true, false),
                key(VK_CONTROL, true, false),
            ]
        );
    }

    #[test]
    fn typed_text_is_utf16_units_and_a_new_line_is_enter() {
        let strokes = text_strokes("a\u{1F600}\n");
        // a (2) + a surrogate pair (4) + Enter (2)
        assert_eq!(strokes.len(), 8);
        assert_eq!(
            strokes[0],
            Stroke::Unicode {
                unit: u16::from(b'a'),
                up: false
            }
        );
        assert!(matches!(
            strokes[6],
            Stroke::Key {
                vk: VK_RETURN,
                up: false,
                ..
            }
        ));
        assert!(text_strokes("").is_empty());
    }
}
