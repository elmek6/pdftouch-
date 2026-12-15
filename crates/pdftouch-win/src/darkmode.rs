//! The dark look of the Win32 windows: the title bar (DWM) and the colours of the dialog's
//! controls. The choice of colours is plain data and is tested without a window.

use std::cell::RefCell;
use std::ffi::c_void;
use std::iter::once;
use std::ptr::null;

use pdftouch_ui::theme::{Palette, Rgb, Theme, ThemeKind};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, HBRUSH, HDC, SetBkColor, SetTextColor,
};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CLR_DEFAULT, NMCUSTOMDRAW,
    SB_SETBKCOLOR, SetWindowTheme,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetClientRect, SendMessageW, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
};

/// The palette the main window's own drawing (page area, strips) uses; `None` for light.
static DARK_PALETTE: std::sync::Mutex<Option<Palette>> = std::sync::Mutex::new(None);

thread_local! {
    /// The brushes of the main window's controls (find bar, status boxes) in the dark look;
    /// `None` for the light look. Only the window's thread uses them.
    static MAIN_BRUSHES: RefCell<Option<Brushes>> = const { RefCell::new(None) };
}

/// Remember the theme for the window's own drawing code and its controls.
pub fn set_current(theme: &Theme) {
    if let Ok(mut current) = DARK_PALETTE.lock() {
        *current = (theme.kind == ThemeKind::Dark).then_some(theme.colors);
    }
    let brushes = colours(theme).and_then(Brushes::new);
    // The old brushes are deleted when they are replaced here.
    MAIN_BRUSHES.with(|slot| *slot.borrow_mut() = brushes);
}

/// The dark colours of the main window now, `None` for the light look.
fn current_colours() -> Option<Colours> {
    MAIN_BRUSHES.with(|slot| slot.borrow().as_ref().map(|brushes| brushes.colours))
}

/// Answers a `WM_CTLCOLOR*` message of a control of the main window (find bar, status boxes)
/// in the dark look. `None` for the light look: the default answer of the window stands.
pub fn main_control_colour(hdc: HDC, message: u32) -> Option<LRESULT> {
    MAIN_BRUSHES.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|brushes| brushes.paint(hdc, message))
    })
}

/// Gives the status bar its dark ground. The light look keeps the system colour.
pub fn apply_status_bar(status_bar: HWND) {
    let ground = current_colours().map_or(CLR_DEFAULT as isize, |colours| colours.window as isize);
    // SAFETY: status_bar is a live status bar; SB_SETBKCOLOR takes a colour value and no pointer.
    unsafe { SendMessageW(status_bar, SB_SETBKCOLOR, 0, ground as LPARAM) };
}

/// Answers the `NM_CUSTOMDRAW` notification of the status bar: in the dark look its text is
/// drawn light. `None` for the light look or another drawing stage: the default drawing stands.
pub fn status_custom_draw(draw: &NMCUSTOMDRAW) -> Option<LRESULT> {
    let colours = current_colours()?;
    match draw.dwDrawStage {
        CDDS_PREPAINT => Some(CDRF_NOTIFYITEMDRAW as LRESULT),
        CDDS_ITEMPREPAINT => {
            // SAFETY: hdc is the device context Windows passed with this notification; it is
            // valid for the call.
            unsafe {
                SetTextColor(draw.hdc, colours.text);
                SetBkColor(draw.hdc, colours.window);
            }
            Some(CDRF_NEWFONT as LRESULT)
        }
        _ => None,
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
    /// The ground of a picture preview (the page area colour).
    pub picture: u32,
    /// The filled part of a progress bar (the selection colour).
    pub bar: u32,
}

/// Progress bar messages of the common controls (`PBM_SETBKCOLOR`, `PBM_SETBARCOLOR`).
const PBM_SETBKCOLOR: u32 = 0x2001;
const PBM_SETBARCOLOR: u32 = 0x0409;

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
        picture: colorref(theme.colors.page_area),
        bar: colorref(theme.colors.selected),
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

    /// The colours these brushes were made from.
    pub fn colours(&self) -> Colours {
        self.colours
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

/// Colours a progress bar in the dark look: the track takes the text box colour, the filled part
/// the selection colour. The Explorer visual style ignores these colours, so it is switched off
/// for the control first.
pub fn paint_progress(control: HWND, colours: Colours) {
    // An empty theme name removes the visual style from the control.
    let empty: Vec<u16> = vec![0];
    // SAFETY: control is a live progress bar; the empty NUL-terminated name lives for the call.
    let _ = unsafe { SetWindowTheme(control, empty.as_ptr(), empty.as_ptr()) };
    // SAFETY: control is live; the two colours are plain COLORREF values, not pointers.
    unsafe {
        SendMessageW(control, PBM_SETBKCOLOR, 0, colours.input as LPARAM);
        SendMessageW(control, PBM_SETBARCOLOR, 0, colours.bar as LPARAM);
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
        let dark = ThemeKind::Dark.theme();
        let colours = colours(&dark);
        assert_eq!(
            colours,
            Some(Colours {
                window: 0x2b2b2b,
                text: 0xe6e6e6,
                input: 0x1e1e1e,
                menu: 0x333333,
                picture: colorref(dark.colors.page_area),
                bar: colorref(dark.colors.selected),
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
