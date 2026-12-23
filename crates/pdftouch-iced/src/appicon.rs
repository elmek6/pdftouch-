//! The program's icon for the window (title bar and task bar).
//!
//! The picture is taken out of the icon file the executable carries (`assets/app/pdftouch.ico`,
//! the Python edition's program icon): a Windows icon holds plain bitmaps, so no image decoder
//! is needed.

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

/// The size of the window's picture: sharp on screens scaled up to 200%.
pub const TITLE_SIZE: usize = 32;

/// The window's picture of the program's icon, `TITLE_SIZE` pixels square, as RGBA.
pub fn title_rgba() -> Option<Vec<u8>> {
    rgba_of(ICON, TITLE_SIZE)
}

/// The same picture for the title bar the window draws itself (made once: a new handle each
/// frame would be uploaded again each frame).
pub fn title_handle() -> Option<iced::widget::image::Handle> {
    static HANDLE: std::sync::OnceLock<Option<iced::widget::image::Handle>> =
        std::sync::OnceLock::new();
    HANDLE
        .get_or_init(|| {
            let side = u32::try_from(TITLE_SIZE).ok()?;
            Some(iced::widget::image::Handle::from_rgba(
                side,
                side,
                title_rgba()?,
            ))
        })
        .clone()
}

/// The window icon for iced; `None` when the picture cannot be read (the window then has
/// the system's default icon).
pub fn window_icon() -> Option<iced::window::Icon> {
    let side = u32::try_from(TITLE_SIZE).ok()?;
    iced::window::icon::from_rgba(title_rgba()?, side, side).ok()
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
        assert!(window_icon().is_some());
    }

    #[test]
    fn a_broken_file_gives_nothing() {
        assert_eq!(rgba_of(&[], 16), None);
        assert_eq!(rgba_of(&[0, 0, 1, 0, 1, 0, 16, 16], 16), None);
        assert_eq!(rgba_of(&ICON[..60], 16), None);
    }
}
