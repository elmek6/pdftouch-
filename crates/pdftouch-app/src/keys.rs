//! Keys the window library does not report.
//!
//! `egui-winit` turns Ctrl+C, Ctrl+X and Ctrl+V into clipboard events of its own and never
//! reports the keys. Copy and cut arrive as events; a paste only arrives when the clipboard
//! holds text, and copied objects are not text. So Ctrl+V (and Shift+Insert) is read from
//! the keyboard state itself. This is the one place the interface asks Windows directly.

/// Whether a paste chord is held down right now: Ctrl+V or Shift+Insert.
#[cfg(windows)]
pub fn paste_chord_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V,
    };
    // the high bit of the answer says the key is down
    let down = |key: u16| {
        // SAFETY: `GetAsyncKeyState` only reads the keyboard state; any key code is allowed.
        let state = unsafe { GetAsyncKeyState(i32::from(key)) };
        state < 0
    };
    (down(VK_CONTROL) && down(VK_V)) || (down(VK_SHIFT) && down(VK_INSERT))
}

/// Without Windows there is no key state to ask; a paste comes from the menu.
#[cfg(not(windows))]
pub fn paste_chord_down() -> bool {
    false
}
