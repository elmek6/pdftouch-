//! Adding a picture to the page: from a file, or from the clipboard.
//!
//! The picture is placed at its own size (a PNG or JPEG says how many pixels to the inch it
//! has, or the screen's 96 is taken), at most 80 % of the page each way, centred on the
//! page, and selected so it can be moved and resized at once. A JPEG stored sideways, as a
//! phone does, is drawn turned the right way up (see [`pdftouch_core::imagefile`]).

use std::path::Path;

use pdftouch_core::imagefile::ImageError;
use pdftouch_core::insert::{self, Placement, Point, image_dpi};
use pdftouch_pdf::{LoadedImage, load_dib, load_image};

use super::{Outcome, Shell, said};
use crate::sysclip::ClipImage;

/// The largest picture file that is read, in bytes.
const MAX_FILE: u64 = 256 * 1024 * 1024;

/// How much of the page a picture may cover along each side.
const PAGE_SHARE: f64 = 0.8;

/// Points to the inch.
const POINTS: f64 = 72.0;

impl Shell {
    /// Add the picture in a file (PNG or JPEG) to the current page.
    pub fn add_image_file(&mut self, path: &Path) -> Outcome {
        self.require()?;
        let size = std::fs::metadata(path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .len();
        if size > MAX_FILE {
            return Err(format!("{}: the file is too large.", path.display()));
        }
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let image = load_image(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        self.place_image(&image)
    }

    /// Add the picture on the clipboard to the current page.
    pub fn add_image_from_clipboard(&mut self) -> Outcome {
        self.require()?;
        let found = self
            .clipboard
            .image()
            .ok_or("There is no image on the clipboard.")?;
        self.add_clip_image(found)
    }

    /// The picture on the clipboard, decoded, when there is one that can be read (File > New
    /// offers it as the first choice).
    pub fn clipboard_picture(&mut self) -> Option<LoadedImage> {
        match self.clipboard.image()? {
            ClipImage::Png(bytes) => load_image(&bytes).ok(),
            ClipImage::Dib(bytes) => load_dib(&bytes).ok(),
            ClipImage::File(path) => {
                let small = std::fs::metadata(&path).ok()?.len() <= MAX_FILE;
                small
                    .then(|| std::fs::read(&path).ok())
                    .flatten()
                    .and_then(|bytes| load_image(&bytes).ok())
            }
        }
    }

    /// Add a picture that came off the clipboard.
    pub(super) fn add_clip_image(&mut self, found: ClipImage) -> Outcome {
        let image = match found {
            ClipImage::File(path) => return self.add_image_file(&path),
            ClipImage::Png(bytes) => load_image(&bytes),
            ClipImage::Dib(bytes) => load_dib(&bytes),
        }
        .map_err(|error: ImageError| error.to_string())?;
        self.place_image(&image)
    }

    /// Whether the clipboard may hold a picture.
    pub fn clipboard_has_image(&mut self) -> bool {
        self.clipboard.has_image()
    }

    /// Put a decoded picture on the current page.
    fn place_image(&mut self, image: &LoadedImage) -> Outcome {
        let page = self.require()?;
        let facts = self.facts().ok_or("No document is open.")?;
        let to_device = self.layout().ok_or("No document is open.")?.to_device;
        let (right, up) = insert::upright(to_device).ok_or("This page cannot be placed on.")?;
        let inverse = to_device
            .inverse()
            .ok_or("This page cannot be placed on.")?;

        // the size as it is seen: a picture stored on its side is wider than it is high
        let (dpi_x, dpi_y) = image_dpi(image.dpi);
        let (pixels_w, pixels_h) = (f64::from(image.width), f64::from(image.height));
        let (pixels_w, pixels_h) = if image.orientation.swaps_sides() {
            (pixels_h, pixels_w)
        } else {
            (pixels_w, pixels_h)
        };
        let (mut width, mut height) = (pixels_w * POINTS / dpi_x, pixels_h * POINTS / dpi_y);
        let (page_w, page_h) = facts.size;
        let shrink = 1.0_f64
            .min(PAGE_SHARE * page_w / width)
            .min(PAGE_SHARE * page_h / height);
        if !shrink.is_finite() || shrink <= 0.0 {
            return Err("The picture cannot be fitted on this page.".to_owned());
        }
        width *= shrink;
        height *= shrink;

        // centred on the page, then the corner that is bottom-left as it is seen
        let (cx, cy) = inverse.apply(page_w / 2.0, page_h / 2.0);
        let origin = Point::new(
            cx - right.x * width / 2.0 - up.x * height / 2.0,
            cy - right.y * width / 2.0 - up.y * height / 2.0,
        );
        let seen = Placement { origin, right, up };
        let (placement, stored_w, stored_h) =
            pdftouch_core::imagefile::oriented(&seen, image.orientation, width, height);

        let open = self.current_mut().ok_or("No document is open.")?;
        let handle = open.document.file().embed_image(image).map_err(said)?;
        let (added, _) = open
            .document
            .edit(page, |editor| {
                insert::add_image(editor, handle, &placement, stored_w, stored_h)
            })
            .map_err(said)?;
        self.select(&[added]);
        Ok("Image added: drag to move it, drag a corner to resize it.".to_owned())
    }
}
