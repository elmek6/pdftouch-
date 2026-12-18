//! The toolbar and menu icons: FatCow Farm-Fresh PNG files compiled into the program and
//! decoded to plain pixels. No window library in here, so it is tested on its own; the
//! iced front end turns the pixels into images.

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

impl Pixels {
    /// Like [`Self::lifted`], but the lift is strongest for the darkest pixels and fades out
    /// with brightness (squared): the dark outlines come up from a dark window while the
    /// colourful fills keep their colour (a plain lift washes every icon out to pastel).
    pub fn lifted_dark(&self, percent: u8) -> Pixels {
        let percent = u32::from(percent.min(100));
        let rgba = self
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                // brightness 0..=255 (integer Rec. 601 weights), darkness squared 0..=255^2
                let luma =
                    (u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000;
                let dark = 255 - luma;
                let weight = dark * dark * percent / (255 * 255);
                let lift = |c: u8| (u32::from(c) + (255 - u32::from(c)) * weight / 100) as u8;
                [lift(p[0]), lift(p[1]), lift(p[2]), p[3]]
            })
            .collect();
        Pixels {
            width: self.width,
            height: self.height,
            rgba,
        }
    }

    /// The same icon with every colour moved `percent` of the way towards white, the
    /// transparency kept. A dark theme uses it so the icons' dark outlines stay visible.
    pub fn lifted(&self, percent: u8) -> Pixels {
        let percent = u32::from(percent.min(100));
        let lift = |c: u8| (u32::from(c) + (255 - u32::from(c)) * percent / 100) as u8;
        let rgba = self
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [lift(p[0]), lift(p[1]), lift(p[2]), p[3]])
            .collect();
        Pixels {
            width: self.width,
            height: self.height,
            rgba,
        }
    }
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
    fn lifting_moves_colours_towards_white_and_keeps_transparency() {
        let icon = Pixels {
            width: 2,
            height: 1,
            rgba: vec![0, 100, 255, 200, 10, 10, 10, 0],
        };
        assert_eq!(icon.lifted(0), icon);
        let half = icon.lifted(50);
        assert_eq!(half.rgba, vec![127, 177, 255, 200, 132, 132, 132, 0]);
        assert!(icon.lifted(100).rgba.chunks(4).all(|p| p[..3] == [255; 3]));
        assert_eq!(icon.lifted(200), icon.lifted(100));
    }

    #[test]
    fn dark_lifting_raises_dark_pixels_most_and_keeps_white_and_alpha() {
        let icon = Pixels {
            width: 3,
            height: 1,
            rgba: vec![0, 0, 0, 255, 255, 255, 255, 255, 0, 160, 80, 90],
        };
        let lifted = icon.lifted_dark(60);
        assert_eq!(lifted.rgba[..3], [153, 153, 153]);
        assert_eq!(lifted.rgba[4..7], [255, 255, 255]);
        // a colourful fill moves far less than black does, and keeps its alpha
        assert!(lifted.rgba[9] < 160 + 40);
        assert_eq!(lifted.rgba[11], 90);
        assert_eq!(icon.lifted_dark(0), icon);
    }

    #[test]
    fn an_unknown_name_gives_nothing() {
        assert_eq!(load("no_such_icon", IconSize::Tool), None);
    }
}
