//! The program's icon for the title bar, the system menu behind it, and the screen's work
//! area the window is fitted into.
//!
//! Slint reads no `.ico` files, so the title bar's picture is taken out of the icon file the
//! executable carries (`assets/app/pdftouch.ico`, the Python edition's program icon): a
//! Windows icon holds plain bitmaps.

/// The icon file of the program.
const ICON: &[u8] = include_bytes!("../../../assets/app/pdftouch.ico");

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes([
        *pair.first()?,
        *pair.get(1)?,
    ])))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    let value = u32::from_le_bytes([*four.first()?, *four.get(1)?, *four.get(2)?, *four.get(3)?]);
    usize::try_from(value).ok()
}

/// The picture of `size` pixels of an icon file as RGBA, when the file holds a 32-bit bitmap
/// of that size.
pub fn rgba_of(file: &[u8], size: usize) -> Option<Vec<u8>> {
    let count = word(file, 4)?;
    for entry in 0..count {
        let at = 6 + 16 * entry;
        let (width, height) = (usize::from(*file.get(at)?), usize::from(*file.get(at + 1)?));
        if width != size || height != size {
            continue;
        }
        let data = long(file, at + 12)?;
        // the bitmap header: its size, then bits per pixel at offset 14
        if long(file, data)? < 40 || word(file, data + 14)? != 32 {
            continue;
        }
        let pixels = data.checked_add(long(file, data)?)?;
        let mut out = vec![0u8; size * size * 4];
        for row in 0..size {
            // bitmaps are stored from the bottom row up
            let from = pixels.checked_add((size - 1 - row) * size * 4)?;
            let line = file.get(from..from.checked_add(size * 4)?)?;
            for (column, bgra) in line.as_chunks::<4>().0.iter().enumerate() {
                let to = (row * size + column) * 4;
                let target = out.get_mut(to..to + 4)?;
                target.copy_from_slice(&[
                    *bgra.get(2)?,
                    *bgra.get(1)?,
                    *bgra.first()?,
                    *bgra.get(3)?,
                ]);
            }
        }
        return Some(out);
    }
    None
}

/// The size of the title bar's picture: drawn at 16 px, so that it stays sharp on screens
/// scaled up to 200%.
pub const TITLE_SIZE: usize = 32;

/// The title bar's picture of the program's icon, `TITLE_SIZE` pixels square, as RGBA.
pub fn title_rgba() -> Option<Vec<u8>> {
    rgba_of(ICON, TITLE_SIZE)
}

/// Show the window's system menu (Restore, Move, Size, Minimise, Maximise, Close) at the
/// pointer and carry out the choice, as clicking the icon of a framed window does.
#[cfg(windows)]
pub fn show_system_menu(window: &slint::Window) {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMenu, PostMessageW, TPM_RETURNCMD, TrackPopupMenu, WM_SYSCOMMAND,
    };
    let hwnd: Option<HWND> = window
        .with_winit_window(|winit| match winit.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get() as HWND),
            _ => None,
        })
        .flatten();
    let Some(hwnd) = hwnd else {
        return;
    };
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: the window handle belongs to this live window; the calls only read the pointer
    // position, ask for the window's own system menu, show it and post its answer back.
    unsafe {
        if GetCursorPos(&raw mut at) == 0 {
            return;
        }
        let menu = GetSystemMenu(hwnd, 0);
        if menu.is_null() {
            return;
        }
        let command = TrackPopupMenu(menu, TPM_RETURNCMD, at.x, at.y, 0, hwnd, std::ptr::null());
        if command > 0 {
            PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
        }
    }
}

/// Without Windows there is no system menu.
#[cfg(not(windows))]
pub fn show_system_menu(_window: &slint::Window) {}

/// The primary screen's work area (without the task bar) in points: left, top, width, height.
#[cfg(windows)]
pub fn work_area() -> Option<(f32, f32, f32, f32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};
    let mut area = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the calls only fill the rectangle given and read the screen's dots per inch;
    // the screen's device context is released again.
    let dpi = unsafe {
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) == 0 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let dpi = GetDeviceCaps(screen, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), screen);
        dpi
    };
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
    let point = |value: i32| value as f32 / scale;
    Some((
        point(area.left),
        point(area.top),
        point(area.right - area.left),
        point(area.bottom - area.top),
    ))
}

/// Without Windows the work area is not known.
#[cfg(not(windows))]
pub fn work_area() -> Option<(f32, f32, f32, f32)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_icon_has_a_title_bar_picture() {
        let pixels = title_rgba().expect("title bar picture");
        assert_eq!(pixels.len(), TITLE_SIZE * TITLE_SIZE * 4);
        assert!(rgba_of(ICON, 16).is_some());
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn a_broken_file_gives_nothing() {
        assert_eq!(rgba_of(&[], 16), None);
        assert_eq!(rgba_of(&[0, 0, 1, 0, 1, 0, 16, 16], 16), None);
        assert_eq!(rgba_of(&ICON[..60], 16), None);
    }
}
