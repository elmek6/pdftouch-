//! The find bar under the tabs (Ctrl+F): a search box, the Regex, Match case and Whole words
//! switches, and the hit count ("3 of 12", or "No matches"). The controller keeps the search;
//! this module only shows and reads the controls.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::Controls::BST_CHECKED;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BS_AUTOCHECKBOX, CreateWindowExW, ES_AUTOHSCROLL, SW_HIDE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, SetWindowTextW, ShowWindow,
    WM_SETFONT, WS_BORDER, WS_CHILD,
};

/// A static text control aligned left (the SS_LEFT style, which the bindings leave out).
pub const SS_LEFT: u32 = 0;

/// The height of the bar in logical pixels (the bar is a row between the tabs and the pages).
pub const HEIGHT: u32 = 30;

/// Longest search text read back from the box, in UTF-16 units.
const MAX_FIND_UNITS: usize = 4_096;

/// The bar's controls. They exist from the start and are shown only while the bar is.
pub struct FindBar {
    pub shown: bool,
    label: HWND,
    edit: HWND,
    regex: HWND,
    case: HWND,
    word: HWND,
    progress: HWND,
}

impl FindBar {
    /// Create the bar's controls as children of `parent`, hidden.
    pub fn create(
        parent: HWND,
        instance: windows_sys::Win32::Foundation::HINSTANCE,
    ) -> Result<Self, String> {
        let label = control(parent, instance, "STATIC", "Find:", SS_LEFT)?;
        let edit = control(
            parent,
            instance,
            "EDIT",
            "",
            WS_BORDER | ES_AUTOHSCROLL as u32,
        )?;
        let regex = control(parent, instance, "BUTTON", "Regex", BS_AUTOCHECKBOX as u32)?;
        let case = control(
            parent,
            instance,
            "BUTTON",
            "Match case",
            BS_AUTOCHECKBOX as u32,
        )?;
        let word = control(
            parent,
            instance,
            "BUTTON",
            "Whole words",
            BS_AUTOCHECKBOX as u32,
        )?;
        let progress = control(parent, instance, "STATIC", "", SS_LEFT)?;
        Ok(Self {
            shown: false,
            label,
            edit,
            regex,
            case,
            word,
            progress,
        })
    }

    fn controls(&self) -> [HWND; 6] {
        [
            self.label,
            self.edit,
            self.regex,
            self.case,
            self.word,
            self.progress,
        ]
    }

    /// Put the bar's controls on the row at `top`, `width` wide, or hide them when the bar is
    /// not shown. The row is `row_height` tall.
    pub fn place(&self, top: i32, width: i32, dpi: u32) -> Result<(), String> {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if !self.shown {
            for control in self.controls() {
                if !control.is_null() {
                    // SAFETY: the control is a live child of the main window.
                    unsafe { ShowWindow(control, SW_HIDE) };
                }
            }
            return Ok(());
        }
        let at = |x: u32| crate::scaled(x, dpi);
        let row = top.saturating_add(at(4));
        let height = at(22);
        let slots = [
            (self.label, 8, 40),
            (self.edit, 50, 240),
            (self.regex, 300, 72),
            (self.case, 380, 96),
            (self.word, 484, 112),
            (self.progress, 606, 160),
        ];
        for (control, x, w) in slots {
            if control.is_null() {
                return Err("The find bar is not ready.".to_owned());
            }
            // SAFETY: the control is a live child of the main window; the position is in client pixels.
            if unsafe {
                SetWindowPos(
                    control,
                    null_mut(),
                    at(x),
                    row,
                    at(w).min(width.max(0)),
                    height,
                    flags,
                )
            } == 0
            {
                return Err("SetWindowPos failed for the find bar.".to_owned());
            }
            // SAFETY: the control is a live child of the main window.
            unsafe { ShowWindow(control, SW_SHOW) };
        }
        Ok(())
    }

    /// The search text as typed.
    pub fn text(&self) -> String {
        crate::text_of(self.edit, MAX_FIND_UNITS)
    }

    /// The switches as (regular expression, match case, whole words).
    pub fn options(&self) -> (bool, bool, bool) {
        (checked(self.regex), checked(self.case), checked(self.word))
    }

    /// Put `text` in the search box.
    pub fn set_text(&self, text: &str) {
        let text = crate::wide(text);
        // SAFETY: the edit is live and SetWindowTextW copies the text synchronously.
        unsafe { SetWindowTextW(self.edit, text.as_ptr()) };
    }

    /// Show the hit count next to the switches.
    pub fn set_progress(&self, text: &str) {
        let text = crate::wide(text);
        // SAFETY: the static text control is live and copies the text synchronously.
        unsafe { SetWindowTextW(self.progress, text.as_ptr()) };
    }

    /// Put the keyboard in the search box.
    pub fn focus(&self) {
        // SAFETY: the edit is a live child of the main window.
        unsafe { SetFocus(self.edit) };
    }

    /// A bar without controls yet: the window's state exists before its controls do.
    pub fn none() -> Self {
        Self {
            shown: false,
            label: null_mut(),
            edit: null_mut(),
            regex: null_mut(),
            case: null_mut(),
            word: null_mut(),
            progress: null_mut(),
        }
    }

    /// The search box, to tell its keys from the page's.
    pub fn edit(&self) -> HWND {
        self.edit
    }
}

/// The height the bar takes in device pixels: its row when shown, nothing when hidden.
pub fn row_height(shown: bool, dpi: u32) -> i32 {
    if shown { crate::scaled(HEIGHT, dpi) } else { 0 }
}

/// The hit count as the bar shows it: nothing without a search, "No matches", or "at of total".
pub fn progress_text(progress: Option<(usize, usize)>) -> String {
    match progress {
        None => String::new(),
        Some((_, 0)) => "No matches".to_owned(),
        Some((at, total)) => format!("{at} of {total}"),
    }
}

fn checked(button: HWND) -> bool {
    // SAFETY: the button is a live child; BM_GETCHECK has no pointer arguments.
    unsafe { SendMessageW(button, BM_GETCHECK, 0, 0) == BST_CHECKED as isize }
}

/// Create one child control with the window's GUI font, hidden until the bar places it.
pub fn control(
    parent: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    class: &str,
    text: &str,
    style: u32,
) -> Result<HWND, String> {
    let class = crate::wide(class);
    let text = crate::wide(text);
    // SAFETY: class and text are NUL-terminated UTF-16 buffers alive for this call; parent is live.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err("Could not create a find bar control.".to_owned());
    }
    // SAFETY: the control is live; the stock font outlives the program.
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            1,
        );
    }
    Ok(hwnd)
}

#[cfg(test)]
mod tests {
    use super::progress_text;

    #[test]
    fn progress_reads_like_the_other_windows() {
        assert_eq!(progress_text(None), "");
        assert_eq!(progress_text(Some((0, 0))), "No matches");
        assert_eq!(progress_text(Some((1, 12))), "1 of 12");
        assert_eq!(progress_text(Some((12, 12))), "12 of 12");
    }
}
