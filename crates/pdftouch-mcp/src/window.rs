//! Live mode, M6b (`docs/MCP.md`): the tools that only the window can answer — a picture of
//! the window (`screenshot`), virtual input (`mouse`, `key`, `type_text`) and `ui_state`.
//!
//! Here are only their typed arguments, the answer of `ui_state` and the picture's encoding;
//! the window (`pdftouch-iced`) carries them out. Without a window they are `unavailable`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::image::{Pixel, encode};
use crate::{ErrorCode, MAX_RENDER_PX, MAX_REPLY_BYTES, ToolError, ToolOutput};

/// The most characters `type_text` takes at once.
pub const MAX_TYPE_TEXT: usize = 1000;

/// What `screenshot` takes a picture of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotTarget {
    /// The whole window of the program.
    #[default]
    Window,
    /// The open dialog only (`not_found` without one).
    Dialog,
    /// The area where the pages are shown.
    PageArea,
}

impl ShotTarget {
    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &["window", "dialog", "page_area"];
}

/// Arguments of `screenshot`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotArgs {
    /// What to take.
    #[serde(default)]
    pub target: ShotTarget,
    /// The longest side at most (default and limit 4096).
    #[serde(default)]
    pub max_px: Option<u32>,
}

/// What the virtual mouse does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    /// Move the pointer there (hover).
    Move,
    /// Left click.
    Click,
    /// Left double click.
    Double,
    /// Right click.
    Right,
    /// Press at `at`, move to `to`, release there.
    Drag,
}

impl MouseAction {
    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &["move", "click", "double", "right", "drag"];
}

/// What the mouse's points are measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coords {
    /// Logical pixels of the window, from its top left corner.
    #[default]
    WindowPx,
    /// Points of the current page (PDF space, y up), at the zoom and scroll of the moment.
    PagePt,
}

impl Coords {
    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &["window_px", "page_pt"];
}

/// A point of the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct At {
    /// Across.
    pub x: f64,
    /// Down (window_px) or up (page_pt).
    pub y: f64,
}

/// Arguments of `mouse`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MouseArgs {
    /// What to do.
    pub action: MouseAction,
    /// Where.
    pub at: At,
    /// Where a drag ends.
    #[serde(default)]
    pub to: Option<At>,
    /// The unit of `at` and `to`.
    #[serde(default)]
    pub coords: Coords,
}

/// A key of the virtual keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum KeyName {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Plus,
    Minus,
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl KeyName {
    /// Every key, in the order of the schema.
    pub const ALL: &[KeyName] = &[
        Self::A,
        Self::B,
        Self::C,
        Self::D,
        Self::E,
        Self::F,
        Self::G,
        Self::H,
        Self::I,
        Self::J,
        Self::K,
        Self::L,
        Self::M,
        Self::N,
        Self::O,
        Self::P,
        Self::Q,
        Self::R,
        Self::S,
        Self::T,
        Self::U,
        Self::V,
        Self::W,
        Self::X,
        Self::Y,
        Self::Z,
        Self::Digit0,
        Self::Digit1,
        Self::Digit2,
        Self::Digit3,
        Self::Digit4,
        Self::Digit5,
        Self::Digit6,
        Self::Digit7,
        Self::Digit8,
        Self::Digit9,
        Self::Plus,
        Self::Minus,
        Self::Space,
        Self::Enter,
        Self::Escape,
        Self::Tab,
        Self::Backspace,
        Self::Delete,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::F1,
        Self::F2,
        Self::F3,
        Self::F4,
        Self::F5,
        Self::F6,
        Self::F7,
        Self::F8,
        Self::F9,
        Self::F10,
        Self::F11,
        Self::F12,
    ];

    /// The printed character of a key that prints one (lower case).
    pub fn printed(self) -> Option<char> {
        Some(match self {
            Self::A => 'a',
            Self::B => 'b',
            Self::C => 'c',
            Self::D => 'd',
            Self::E => 'e',
            Self::F => 'f',
            Self::G => 'g',
            Self::H => 'h',
            Self::I => 'i',
            Self::J => 'j',
            Self::K => 'k',
            Self::L => 'l',
            Self::M => 'm',
            Self::N => 'n',
            Self::O => 'o',
            Self::P => 'p',
            Self::Q => 'q',
            Self::R => 'r',
            Self::S => 's',
            Self::T => 't',
            Self::U => 'u',
            Self::V => 'v',
            Self::W => 'w',
            Self::X => 'x',
            Self::Y => 'y',
            Self::Z => 'z',
            Self::Digit0 => '0',
            Self::Digit1 => '1',
            Self::Digit2 => '2',
            Self::Digit3 => '3',
            Self::Digit4 => '4',
            Self::Digit5 => '5',
            Self::Digit6 => '6',
            Self::Digit7 => '7',
            Self::Digit8 => '8',
            Self::Digit9 => '9',
            Self::Plus => '+',
            Self::Minus => '-',
            Self::Space => ' ',
            _ => return None,
        })
    }

    /// The wire name.
    pub fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}

/// A key with the modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyChord {
    /// The key.
    pub key: KeyName,
    /// Ctrl held.
    #[serde(default)]
    pub ctrl: bool,
    /// Shift held.
    #[serde(default)]
    pub shift: bool,
    /// Alt held.
    #[serde(default)]
    pub alt: bool,
}

/// Arguments of `key`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyArgs {
    /// The key press, e.g. `{key: "z", ctrl: true}`.
    pub keys: KeyChord,
}

/// Arguments of `type_text`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeTextArgs {
    /// The text, at most [`MAX_TYPE_TEXT`] characters.
    pub text: String,
}

/// A call only the window answers.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowCall {
    /// `run_action(action)`.
    RunAction(String),
    /// `screenshot`.
    Screenshot(ScreenshotArgs),
    /// `mouse`.
    Mouse(MouseArgs),
    /// `key`.
    Key(KeyArgs),
    /// `type_text`.
    TypeText(TypeTextArgs),
    /// `ui_state`.
    UiState,
}

/// The program's mode, as `ui_state` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[allow(missing_docs)]
pub enum UiMode {
    View,
    Edit,
}

/// The text box that has the keyboard, as `ui_state` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FocusedField {
    FindBox,
    PageBox,
    ZoomBox,
    PropertyEdit,
    DialogField,
}

/// The answer of `ui_state`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UiState {
    /// The open dialog (its kind), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dialog: Option<String>,
    /// The text box that has the keyboard, if one does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<FocusedField>,
    /// View or Edit.
    pub mode: UiMode,
    /// The tool in hand.
    pub tool: String,
    /// The document shown (its `doc` id).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_doc: Option<u64>,
    /// The page shown, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u64>,
    /// The zoom in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom_percent: Option<u32>,
    /// The selected objects' indices (as in `list_objects`).
    pub selection: Vec<usize>,
    /// Whether the window is minimized.
    pub minimized: bool,
}

impl UiState {
    /// The tool's answer.
    pub fn output(&self) -> ToolOutput {
        ToolOutput::Data(serde_json::to_value(self).unwrap_or(Value::Null))
    }
}

/// The picture of `screenshot`: RGBA rows, cut down so that the longest side is at most
/// `max_px` (4096 at most), as a PNG.
pub fn picture(
    width: usize,
    height: usize,
    rgba: &[u8],
    max_px: Option<u32>,
    target: ShotTarget,
) -> Result<ToolOutput, ToolError> {
    let limit = max_px
        .map_or(MAX_RENDER_PX, |px| {
            usize::try_from(px).unwrap_or(MAX_RENDER_PX)
        })
        .clamp(16, MAX_RENDER_PX);
    let longest = width.max(height).max(1);
    let (out_w, out_h) = if longest > limit {
        (
            (width.saturating_mul(limit) / longest).max(1),
            (height.saturating_mul(limit) / longest).max(1),
        )
    } else {
        (width, height)
    };
    let pixels = if (out_w, out_h) == (width, height) {
        rgba.to_vec()
    } else {
        shrink(width, height, rgba, out_w, out_h)
    };
    let png = encode(out_w, out_h, out_w.saturating_mul(4), Pixel::Rgba, &pixels)
        .map_err(|message| ToolError::new(ErrorCode::Internal, message, "try again"))?;
    if png.len().saturating_mul(4) / 3 > MAX_REPLY_BYTES {
        return Err(ToolError::new(
            ErrorCode::LimitExceeded,
            "the picture is too large",
            "ask for a smaller max_px",
        ));
    }
    let meta = json!({"target": target, "width": out_w, "height": out_h});
    Ok(ToolOutput::Image { png, meta })
}

/// Box-average `rgba` (`width` x `height`) down to `out_w` x `out_h`.
fn shrink(width: usize, height: usize, rgba: &[u8], out_w: usize, out_h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(out_w.saturating_mul(out_h).saturating_mul(4));
    for oy in 0..out_h {
        let y0 = oy * height / out_h;
        let y1 = ((oy + 1) * height / out_h).max(y0 + 1).min(height);
        for ox in 0..out_w {
            let x0 = ox * width / out_w;
            let x1 = ((ox + 1) * width / out_w).max(x0 + 1).min(width);
            let mut sum = [0u64; 4];
            let mut count = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let at = (y * width + x) * 4;
                    if let Some(pixel) = rgba.get(at..at + 4) {
                        for (total, value) in sum.iter_mut().zip(pixel) {
                            *total += u64::from(*value);
                        }
                        count += 1;
                    }
                }
            }
            let count = count.max(1);
            for total in sum {
                out.push(u8::try_from(total / count).unwrap_or(u8::MAX));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_cut_down_to_max_px() {
        let rgba = vec![200u8; 100 * 50 * 4];
        let Ok(ToolOutput::Image { png, meta }) =
            picture(100, 50, &rgba, Some(20), ShotTarget::Window)
        else {
            panic!("a picture");
        };
        assert_eq!(&png[1..4], b"PNG");
        assert_eq!(meta["width"], 20);
        assert_eq!(meta["height"], 10);
    }

    #[test]
    fn key_names_are_snake_case() {
        assert_eq!(KeyName::PageUp.name(), "page_up");
        assert_eq!(KeyName::Digit0.name(), "digit0");
        assert_eq!(KeyName::ALL.len(), 64);
    }
}
