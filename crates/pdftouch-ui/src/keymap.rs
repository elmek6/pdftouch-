//! From a key press as a window library reports it (the text of the key and the modifiers held)
//! to the command whose shortcut it is. No window library in here.
//!
//! The libraries agree on one thing: a key that prints a letter reports the letter, with or
//! without Ctrl; the keys that print nothing report a code of their own in the Unicode private
//! use area. [`key_of`] knows the ones the commands use.

use crate::action::{Action, Chord, Key};

/// A key and the modifiers that were held with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pressed {
    /// The key.
    pub key: Key,
    /// Whether Ctrl (or Command) was held.
    pub ctrl: bool,
    /// Whether Shift was held.
    pub shift: bool,
    /// Whether Alt was held.
    pub alt: bool,
}

/// The key a press of `text` is, or `None` for a key no command uses.
pub fn key_of(text: &str) -> Option<Key> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(match first.to_ascii_lowercase() {
        'a' => Key::A,
        'c' => Key::C,
        'd' => Key::D,
        'e' => Key::E,
        'f' => Key::F,
        'g' => Key::G,
        'i' => Key::I,
        'k' => Key::K,
        'l' => Key::L,
        'm' => Key::M,
        'n' => Key::N,
        'o' => Key::O,
        'p' => Key::P,
        'q' => Key::Q,
        'r' => Key::R,
        's' => Key::S,
        't' => Key::T,
        'v' => Key::V,
        'w' => Key::W,
        'x' => Key::X,
        'y' => Key::Y,
        'z' => Key::Z,
        '0' => Key::Num0,
        '1' => Key::Num1,
        '2' => Key::Num2,
        // the plus key is the equals key on most keyboards
        '+' | '=' => Key::Plus,
        '-' => Key::Minus,
        '\u{7f}' => Key::Delete,
        '\u{F729}' => Key::Home,
        '\u{F72B}' => Key::End,
        '\u{F72C}' => Key::PageUp,
        '\u{F72D}' => Key::PageDown,
        // some window libraries (Slint did) report Shift+Tab as the back-tab character
        '\t' | '\u{19}' => Key::Tab,
        '\u{1b}' => Key::Escape,
        '\u{F704}' => Key::F1,
        '\u{F705}' => Key::F2,
        '\u{F706}' => Key::F3,
        '\u{F707}' => Key::F4,
        '\u{F70E}' => Key::F11,
        _ => return None,
    })
}

/// The press of the key `text` with these modifiers, if a command could use it.
pub fn pressed(text: &str, ctrl: bool, shift: bool, alt: bool) -> Option<Pressed> {
    Some(Pressed {
        key: key_of(text)?,
        ctrl,
        shift,
        alt,
    })
}

/// Whether the press is the chord. Shift does not count against the plus key, which many
/// keyboards only reach with it.
pub fn matches(chord: Chord, press: Pressed) -> bool {
    chord.key == press.key
        && chord.ctrl == press.ctrl
        && chord.alt == press.alt
        && (chord.shift == press.shift || chord.key == Key::Plus)
}

/// The commands, in their usual order, whose shortcut the press is.
pub fn actions_for(press: Pressed) -> Vec<Action> {
    Action::all()
        .into_iter()
        .filter(|action| {
            action
                .shortcuts()
                .iter()
                .any(|chord| matches(*chord, press))
        })
        .collect()
}
