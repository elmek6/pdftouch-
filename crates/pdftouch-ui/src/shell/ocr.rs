//! Object > OCR: read the text in the selected image and write it on the page.
//!
//! The picture's pixels come from PDFium, the text from `pdftouch-ocr`, and every line is
//! put where its pixels are, through the same insert path as Add Text. All lines are one
//! undo step.

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::{self, Placement, Point, TextMode};
use pdftouch_core::kinds::Kind;
use pdftouch_ocr::plan::place;
use pdftouch_ocr::{PixelFormat, recognize};

use super::{Outcome, Shell, said};

impl Shell {
    /// Why OCR cannot run now: it wants exactly one image selected.
    pub fn ocr_problem(&mut self) -> Option<String> {
        let selection = self.selection().to_vec();
        match selection.as_slice() {
            [index] => {
                let layout = self.layout()?;
                if layout.kinds.get(*index) == Some(&Kind::Image) {
                    None
                } else {
                    Some("OCR reads an image: select an image.".to_owned())
                }
            }
            [] => Some("OCR reads an image: select an image first.".to_owned()),
            _ => Some("OCR reads one image at a time: select just one.".to_owned()),
        }
    }

    /// Read the selected image and write its text on the page; `invisible` writes it as
    /// unpainted text (Tr 3) that can be searched and selected.
    pub fn ocr_selected(&mut self, invisible: bool) -> Outcome {
        let page = self.require()?;
        if let Some(problem) = self.ocr_problem() {
            return Err(problem);
        }
        let index = *self.selection().first().ok_or("Nothing is selected.")?;
        let face = self
            .default_face()
            .ok_or_else(|| "No font is available for the text.".to_owned())?;
        let font = pdftouch_core::truetype::TrueTypeFont::from_file(&face.path, face.index)
            .map_err(|error| error.to_string())?;
        let open = self.current_mut().ok_or("No document is open.")?;
        let (viewer, _) = open.document.viewer_and_file();
        let viewer = viewer
            .pdfium()
            .ok_or("The page cannot be read: pdfium.dll is missing.")?;
        let pixels = viewer
            .object_pixels(page, index)
            .ok_or("The image cannot be decoded.")?;
        let matrix = viewer
            .object_matrix(page, index)
            .ok_or("The image has no position on the page.")?;
        let lines = recognize(&pixels.rgba, pixels.width, pixels.height, PixelFormat::Rgba)
            .map_err(|error| error.to_string())?;
        let placed: Vec<_> = place(&lines, pixels.width, pixels.height, matrix)
            .into_iter()
            .filter_map(|line| {
                let text = font.supported_part(&line.text);
                (!text.trim().is_empty()).then_some((text, line))
            })
            .collect();
        if placed.is_empty() {
            return Ok("No text was found in the image.".to_owned());
        }
        let mode = if invisible {
            TextMode::Invisible
        } else {
            TextMode::Visible
        };
        let handle = open.document.file().embed_font(&font).map_err(said)?;
        let count = placed.len();
        let (last, _) = open
            .document
            .edit(page, |editor| {
                let mut last = 0..0;
                for (text, line) in &placed {
                    let at = Placement {
                        origin: Point::new(line.origin.0, line.origin.1),
                        right: Point::new(line.right.0, line.right.1),
                        up: Point::new(line.up.0, line.up.1),
                    };
                    last = insert::add_text_as(
                        editor,
                        handle.clone(),
                        text,
                        line.size,
                        Rgb::new(0.0, 0.0, 0.0),
                        &at,
                        mode,
                    )?;
                }
                Ok(last)
            })
            .map_err(said)?;
        self.select(&[last.start]);
        Ok(format!(
            "{count} line(s) of text read from the image (Ctrl+Z undoes it)."
        ))
    }
}
