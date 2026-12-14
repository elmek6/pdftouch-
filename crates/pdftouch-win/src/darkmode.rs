//! The dark look of the Win32 windows: the title bar (DWM) and the colours of the dialog's
//! controls. The choice of colours is plain data and is tested without a window.

use std::ffi::c_void;
use std::iter::once;
use std::ptr::null;

use pdftouch_ui::theme::{Palette, Rgb, Theme, ThemeKind};
use windows_sys::Win32::Foundation::{HWND, LRESULT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, HBRUSH, HDC, SetBkColor, SetTextColor,
};
use windows_sys::Win32::UI::Controls::SetWindowTheme;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetClientRect, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
};

/// The palette the main window's own drawing (page area, strips) uses; `None` for light.
static DARK_PALETTE: std::sync::Mutex<Option<Palette>> = std::sync::Mutex::new(None);

/// Remember the theme for the window's own drawing code.
pub fn set_current(theme: &Theme) {
    if let Ok(mut current) = DARK_PALETTE.lock() {
        *current = (theme.kind == ThemeKind::Dark).then_some(theme.colors);
    }
}

/// `light` in the light look; in the dark look the colour `dark` picks from the palette.
pub fn pick(light: u32, dark: impl FnOnce(&Palette) -> Rgb) -> u32 {
    match DARK_PALETTE.lock() {
        Ok(current) => current
            .as_ref()
            .map_or(light, |palette| colorref(dark(palette))),
        Err(_) => light,
    }
}

/// The colours a dark dialog paints with, as COLORREF numbers (`0x00BBGGRR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    /// The ground of the dialog, its labels and its buttons.
    pub window: u32,
    /// Text.
    pub text: u32,
    /// The background of text boxes.
    pub input: u32,
    /// The background of drop-down lists.
    pub menu: u32,
}

/// Converts an RGB colour to the COLORREF number Win32 takes.
pub fn colorref(colour: Rgb) -> u32 {
    u32::from(colour.r) | (u32::from(colour.g) << 8) | (u32::from(colour.b) << 16)
}

/// The colours for a dark window; `None` for the light look, which keeps the system colours.
pub fn colours(theme: &Theme) -> Option<Colours> {
    (theme.kind == ThemeKind::Dark).then(|| Colours {
        window: colorref(theme.colors.window),
        text: colorref(theme.colors.text),
        input: colorref(theme.colors.input),
        menu: colorref(theme.colors.menu),
    })
}

/// The value of the title bar attribute: 1 for the dark title bar, 0 for the light one.
pub fn frame_flag(kind: ThemeKind) -> u32 {
    u32::from(kind == ThemeKind::Dark)
}

/// Sets the title bar of a window to the dark or the light look. Windows that do not know the
/// attribute ignore the call.
pub fn apply_frame(window: HWND, kind: ThemeKind) {
    let flag = frame_flag(kind);
    // SAFETY: window is a live window of this thread; the flag is a u32 that lives for the call,
    // and its size is passed with it.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&flag as *const u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        )
    };
}

/// The brushes of a dark dialog. Each one is deleted when this value is dropped, which happens
/// after the dialog is gone.
pub struct Brushes {
    colours: Colours,
    window: HBRUSH,
    input: HBRUSH,
    menu: HBRUSH,
}

impl Brushes {
    /// Creates the brushes; `None` if Windows refuses one (the ones made so far are deleted).
    pub fn new(colours: Colours) -> Option<Self> {
        let brushes = Self {
            colours,
            window: solid_brush(colours.window),
            input: solid_brush(colours.input),
            menu: solid_brush(colours.menu),
        };
        let all = !brushes.window.is_null() && !brushes.input.is_null() && !brushes.menu.is_null();
        all.then_some(brushes)
    }

    /// Answers a `WM_CTLCOLOR*` message of a control: sets the text and background colours on
    /// the device context and returns the brush that paints the background.
    pub fn paint(&self, hdc: HDC, message: u32) -> LRESULT {
        let (back, brush) = match message {
            WM_CTLCOLOREDIT => (self.colours.input, self.input),
            WM_CTLCOLORLISTBOX => (self.colours.menu, self.menu),
            // Labels, check boxes and push buttons (WM_CTLCOLORSTATIC, WM_CTLCOLORBTN).
            _ => (self.colours.window, self.window),
        };
        // SAFETY: hdc is the device context Windows passed with this message; it is valid for
        // the call.
        unsafe {
            SetTextColor(hdc, self.colours.text);
            SetBkColor(hdc, back);
        }
        brush as LRESULT
    }

    /// Paints the background of a dialog (`WM_ERASEBKGND`) in the window colour.
    pub fn erase(&self, window: HWND, hdc: HDC) {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: window is live and rect is a valid output structure.
        unsafe { GetClientRect(window, &mut rect) };
        // SAFETY: hdc is valid during WM_ERASEBKGND; rect and the brush live for the call.
        unsafe { FillRect(hdc, &rect, self.window) };
    }
}

fn solid_brush(colour: u32) -> HBRUSH {
    // SAFETY: CreateSolidBrush takes a plain colour value; the brush it returns is owned by
    // the caller and deleted by Brushes::drop.
    unsafe { CreateSolidBrush(colour) }
}

impl Drop for Brushes {
    fn drop(&mut self) {
        for brush in [self.window, self.input, self.menu] {
            if !brush.is_null() {
                // SAFETY: the brush was created by this value and is not selected into any
                // device context.
                unsafe { DeleteObject(brush) };
            }
        }
    }
}

/// Gives a push button, check box, radio button or drop-down list the dark look of the Explorer
/// theme, so that it draws dark instead of white. Other controls take their colours from
/// [`Brushes::paint`].
pub fn theme_control(control: HWND) {
    let mut class = [0u16; 64];
    // SAFETY: control is live; the buffer and its length are passed for the call.
    let length = unsafe { GetClassNameW(control, class.as_mut_ptr(), class.len() as i32) };
    let length = usize::try_from(length).unwrap_or(0);
    let name = class
        .get(..length)
        .map(String::from_utf16_lossy)
        .unwrap_or_default();
    let theme = match name.as_str() {
        "ComboBox" => "DarkMode_CFD",
        "Button" => "DarkMode_Explorer",
        _ => return,
    };
    let theme: Vec<u16> = theme.encode_utf16().chain(once(0)).collect();
    // SAFETY: control is live; the theme name is NUL-terminated and lives for the call.
    let _ = unsafe { SetWindowTheme(control, theme.as_ptr(), null()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_theme_keeps_the_system_colours() {
        assert_eq!(colours(&ThemeKind::Light.theme()), None);
    }

    #[test]
    fn dark_theme_gives_colorrefs_in_bgr_order() {
        let colours = colours(&ThemeKind::Dark.theme());
        assert_eq!(
            colours,
            Some(Colours {
                window: 0x2b2b2b,
                text: 0xe6e6e6,
                input: 0x1e1e1e,
                menu: 0x333333,
            })
        );
        assert_eq!(colorref(Rgb::hex(0x4cc2ff)), 0xffc24c);
    }

    #[test]
    fn frame_flag_follows_the_theme() {
        assert_eq!(frame_flag(ThemeKind::Dark), 1);
        assert_eq!(frame_flag(ThemeKind::Light), 0);
    }
}
