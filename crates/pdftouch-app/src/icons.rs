//! The toolbar and menu icons: FatCow Farm-Fresh PNG files compiled into the program and
//! decoded to plain pixels. No window library in here, so it is tested on its own; the
//! `egui` half turns the pixels into textures.

use crate::icons_data::FILES;

/// How big an icon is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconSize {
    /// In a menu line.
    Menu,
    /// On a toolbar button.
    Tool,
}

impl IconSize {
    /// The side of the square, in pixels.
    pub fn pixels(self) -> u32 {
        match self {
            Self::Menu => 16,
            Self::Tool => 24,
        }
    }
}

/// A decoded icon: `width * height` pixels, four bytes each (red, green, blue, alpha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Straight (not premultiplied) RGBA bytes, row by row.
    pub rgba: Vec<u8>,
}

/// The compiled-in file of an icon, if the program has it.
fn file(name: &str, size: IconSize) -> Option<&'static [u8]> {
    FILES
        .iter()
        .find(|(stem, pixels, _)| *stem == name && *pixels == size.pixels())
        .map(|(_, _, bytes)| *bytes)
}

/// The icon called `name` at `size`; `None` when there is no such file or it is damaged.
pub fn load(name: &str, size: IconSize) -> Option<Pixels> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file(name, size)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buffer).ok()?;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let bytes = buffer.get(..frame.buffer_size())?;
    let rgba = match frame.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => bytes
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => bytes.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == width * height * 4).then_some(Pixels {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;

    #[test]
    fn every_icon_a_command_names_is_there_in_both_sizes() {
        for action in Action::all() {
            let Some(name) = action.icon() else { continue };
            for size in [IconSize::Menu, IconSize::Tool] {
                let pixels = load(name, size).unwrap_or_else(|| panic!("{name} at {size:?}"));
                let side = size.pixels() as usize;
                assert_eq!((pixels.width, pixels.height), (side, side), "{name}");
                assert!(pixels.rgba.chunks(4).any(|p| p[3] > 0), "{name} is blank");
            }
        }
    }

    #[test]
    fn an_unknown_name_gives_nothing() {
        assert_eq!(load("no_such_icon", IconSize::Tool), None);
    }
}
