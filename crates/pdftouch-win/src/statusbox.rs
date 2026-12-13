//! The right end of the status bar: the page box ("1"), the page count ("/ 12") and the zoom
//! box ("100%", "Fit Page"). They are child controls laid over the status bar, which leaves
//! its left part to the message text. The controller decides what they mean.

use windows_sys::Win32::Foundation::{HINSTANCE, HWND};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ES_AUTOHSCROLL, ES_CENTER, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, SetWindowTextW,
    ShowWindow, WS_BORDER,
};

use crate::findbar::{SS_LEFT, control};

const PAGE_WIDTH: u32 = 56;
const TOTAL_WIDTH: u32 = 48;
const ZOOM_WIDTH: u32 = 96;
/// The boxes sit this many logical pixels inside the status bar, top and bottom.
const INSET: u32 = 2;

/// The boxes' controls.
pub struct StatusBoxes {
    pub page: HWND,
    total: HWND,
    pub zoom: HWND,
}

impl StatusBoxes {
    /// Boxes without controls yet: the window's state exists before its controls do.
    pub fn none() -> Self {
        Self {
            page: std::ptr::null_mut(),
            total: std::ptr::null_mut(),
            zoom: std::ptr::null_mut(),
        }
    }

    /// Create the three boxes as children of `parent`.
    pub fn create(parent: HWND, instance: HINSTANCE) -> Result<Self, String> {
        let page = control(
            parent,
            instance,
            "EDIT",
            "",
            WS_BORDER | ES_CENTER as u32 | ES_AUTOHSCROLL as u32,
        )?;
        let total = control(parent, instance, "STATIC", "", SS_LEFT)?;
        let zoom = control(
            parent,
            instance,
            "EDIT",
            "",
            WS_BORDER | ES_CENTER as u32 | ES_AUTOHSCROLL as u32,
        )?;
        Ok(Self { page, total, zoom })
    }

    /// The width the three boxes take, in device pixels.
    pub fn width(dpi: u32) -> i32 {
        crate::scaled(PAGE_WIDTH, dpi)
            .saturating_add(crate::scaled(TOTAL_WIDTH, dpi))
            .saturating_add(crate::scaled(ZOOM_WIDTH, dpi))
    }

    /// Put the boxes at the right end of a status bar that is `status_height` tall at
    /// `status_top`, in a window `client_width` wide. Returns the left edge of the boxes, where
    /// the status bar's text part ends.
    pub fn place(
        &self,
        status_top: i32,
        status_height: i32,
        client_width: i32,
        dpi: u32,
    ) -> Result<i32, String> {
        let left = client_width.saturating_sub(Self::width(dpi)).max(0);
        let top = status_top.saturating_add(crate::scaled(INSET, dpi));
        let height = status_height
            .saturating_sub(crate::scaled(INSET, dpi).saturating_mul(2))
            .max(0);
        let slots = [
            (self.page, PAGE_WIDTH),
            (self.total, TOTAL_WIDTH),
            (self.zoom, ZOOM_WIDTH),
        ];
        let mut x = left;
        for (control, logical) in slots {
            let width = crate::scaled(logical, dpi);
            // SAFETY: the control is a live child of the main window; the position is in client pixels.
            if unsafe {
                SetWindowPos(
                    control,
                    std::ptr::null_mut(),
                    x,
                    top,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            } == 0
            {
                return Err("SetWindowPos failed for the status boxes.".to_owned());
            }
            // SAFETY: the control is a live child of the main window.
            unsafe { ShowWindow(control, SW_SHOW) };
            x = x.saturating_add(width);
        }
        Ok(left)
    }

    /// Show the three texts: the page box, the page count and the zoom box.
    pub fn set_texts(&self, page: &str, total: &str, zoom: &str) {
        for (control, text) in [(self.page, page), (self.total, total), (self.zoom, zoom)] {
            let text = crate::wide(text);
            // SAFETY: the control is live and SetWindowTextW copies the text synchronously.
            unsafe { SetWindowTextW(control, text.as_ptr()) };
        }
    }
}
