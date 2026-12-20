//! A picture file opened as a document: one page the size of the picture at its own
//! resolution, with the picture on it, so that viewing, zooming, thumbnails, printing and
//! adding to it work as they do for a PDF.
//!
//! PNG, JPEG (CMYK too), BMP, GIF, TIFF and WebP are understood; GIF and TIFF give their first
//! frame. A picture is written out as PNG or JPEG.
//! A picture has one frame here, and its document is clean when it opens: looking at a
//! picture is not unsaved work.

use std::path::{Path, PathBuf};

use pdftouch_core::insert::{self, Placement, Point, image_dpi};
use pdftouch_doc::Document;
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{ImageData, LoadedImage, load_image};

use super::{OpenDoc, Outcome, Shell, said};
use crate::render::Render;

/// The picture extensions the Python original opens.
const EXTENSIONS: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];

/// The largest picture file that is read, in bytes.
const MAX_FILE: u64 = 256 * 1024 * 1024;

/// The most a page may measure along a side, in points (PDF's own limit, 200 inches).
const MAX_SIDE: f64 = 14_400.0;

/// Points to the inch.
const POINTS: f64 = 72.0;

/// How a picture file stores its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    /// A JPEG, which goes into the document as it is.
    Jpeg,
    /// A PNG, decoded.
    Png,
}

impl ImageFormat {
    /// The name the Image file group shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
        }
    }
}

/// The name a new picture from the clipboard goes by.
const CLIPBOARD_IMAGE: &str = "Clipboard image.png";

/// The name a new, empty picture goes by.
const EMPTY_IMAGE: &str = "Untitled image.png";

/// What File > New makes a picture document of.
#[derive(Debug, Clone, PartialEq)]
pub enum NewPicture {
    /// The picture that was on the clipboard, with the resolution to give it.
    Clipboard(LoadedImage, f64),
    /// An empty white picture.
    Empty {
        /// Pixels across.
        width: u32,
        /// Pixels down.
        height: u32,
        /// Pixels to the inch.
        dpi: f64,
    },
}

/// What a picture document was made from.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSource {
    /// The file.
    pub path: PathBuf,
    /// How it stores its pixels.
    pub format: ImageFormat,
    /// Pixels across, as the picture is seen.
    pub width: u32,
    /// Pixels down, as the picture is seen.
    pub height: u32,
    /// Pixels to the inch the page was sized with.
    pub dpi: (f64, f64),
}

impl ImageSource {
    /// The file's name, which the picture's document goes by.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// The rows of a bitmap without the padding at their ends.
fn tight_rgb(bitmap: &pdftouch_pdfium::Bitmap) -> Option<Vec<u8>> {
    let row = bitmap.width.checked_mul(3)?;
    let mut pixels = Vec::with_capacity(row.checked_mul(bitmap.height)?);
    for line in 0..bitmap.height {
        let start = line.checked_mul(bitmap.stride)?;
        pixels.extend_from_slice(bitmap.data.get(start..start.checked_add(row)?)?);
    }
    Some(pixels)
}

/// The pixels of a page drawn by PDFium as a PNG file that says its resolution.
fn png_of(bitmap: &pdftouch_pdfium::Bitmap, dpi: f64) -> Option<Vec<u8>> {
    let (width, height) = (
        u32::try_from(bitmap.width).ok()?,
        u32::try_from(bitmap.height).ok()?,
    );
    let pixels = tight_rgb(bitmap)?;
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let per_metre = (dpi / 0.0254).round();
        if per_metre.is_finite() && per_metre >= 1.0 && per_metre <= f64::from(u32::MAX) {
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: per_metre as u32,
                yppu: per_metre as u32,
                unit: png::Unit::Meter,
            }));
        }
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
        writer.finish().ok()?;
    }
    Some(out)
}

/// What a picture is written out as, by the name asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Png,
    Jpeg,
}

/// Whether the name asks for a picture this program writes (PNG or JPEG).
pub fn is_picture_name(path: &Path) -> bool {
    written_as(path).is_some()
}

fn written_as(path: &Path) -> Option<Written> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some(Written::Png),
        "jpg" | "jpeg" => Some(Written::Jpeg),
        _ => None,
    }
}

/// The JPEG quality a picture is written with, as the Python version does.
const JPEG_QUALITY: u8 = 95;

/// Whether the extension is one of a picture's.
pub fn is_image_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

impl Shell {
    /// Write the page on screen as a PNG or JPEG (by the name) at the resolution of the
    /// picture the document was made from (96 dpi for a document that was not), with what was
    /// added to it.
    pub fn export_picture(&mut self, path: &Path) -> Outcome {
        let page = self.require()?;
        let dpi = self
            .current()
            .and_then(|open| open.image.as_ref())
            .map_or(insert::SCREEN_DPI, |image| image.dpi.0);
        let bitmap = self
            .render_page(page, dpi / POINTS, true)
            .ok_or("The page cannot be drawn without pdfium.dll.")?;
        let bytes = match written_as(path) {
            Some(Written::Jpeg) => tight_rgb(&bitmap).and_then(|rgb| {
                let (width, height) = (
                    u32::try_from(bitmap.width).ok()?,
                    u32::try_from(bitmap.height).ok()?,
                );
                pdftouch_pdf::encode_jpeg(width, height, &rgb, dpi, JPEG_QUALITY)
            }),
            _ => png_of(&bitmap, dpi),
        }
        .ok_or("The picture could not be encoded.")?;
        std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        if let Some(open) = self.current_mut() {
            open.document.mark_saved();
        }
        self.remember(path);
        Ok(format!("Saved: {}", path.display()))
    }

    /// Put the whole page on the clipboard as a picture, at the resolution of the picture
    /// file the document was made from (96 dpi for a document that was not).
    pub fn copy_picture(&mut self) -> Outcome {
        let page = self.require()?;
        let dpi = self
            .current()
            .and_then(|open| open.image.as_ref())
            .map_or(insert::SCREEN_DPI, |image| image.dpi.0);
        let bitmap = self
            .render_page(page, dpi / POINTS, true)
            .ok_or("The page cannot be drawn without pdfium.dll.")?;
        let dib = tight_rgb(&bitmap)
            .and_then(|rgb| crate::sysclip::dib_of_rgb(bitmap.width, bitmap.height, &rgb))
            .ok_or("The picture could not be prepared.")?;
        self.clipboard.put_picture(&dib)?;
        Ok(format!(
            "Image copied ({} × {} pixels).",
            bitmap.width, bitmap.height
        ))
    }

    /// Make a document of a decoded picture (one page the size of the picture, with the picture
    /// on it) and show it. `path` is the name it goes by; `unsaved` makes it count as new work.
    /// Gives the name, the pixels across and down, and the resolution.
    fn add_picture(
        &mut self,
        image: &LoadedImage,
        path: &Path,
        unsaved: bool,
    ) -> Result<(String, u32, u32, (f64, f64)), String> {
        // the page is the picture as it is seen, at its own resolution
        let dpi = image_dpi(image.dpi);
        let (pixels_w, pixels_h) = if image.orientation.swaps_sides() {
            (image.height, image.width)
        } else {
            (image.width, image.height)
        };
        let width = f64::from(pixels_w) * POINTS / dpi.0;
        let height = f64::from(pixels_h) * POINTS / dpi.1;
        if !(width.is_finite() && height.is_finite())
            || width <= 0.0
            || height <= 0.0
            || width > MAX_SIDE
            || height > MAX_SIDE
        {
            return Err(format!(
                "{}: the picture is too large for a page at {:.0} dpi.",
                path.display(),
                dpi.0
            ));
        }

        let mut document = Document::blank_with(
            &self.workspace,
            BlankPage::of_size(width, height),
            Render::Blind,
        )
        .map_err(said)?;
        let handle = document.file().embed_image(image).map_err(said)?;
        let seen = Placement {
            origin: Point::new(0.0, 0.0),
            right: Point::new(1.0, 0.0),
            up: Point::new(0.0, 1.0),
        };
        let (placement, stored_w, stored_h) =
            pdftouch_core::imagefile::oriented(&seen, image.orientation, width, height);
        document
            .edit(0, |editor| {
                insert::add_image(editor, handle, &placement, stored_w, stored_h)
            })
            .map_err(said)?;
        // start again from the saved bytes: a clean document with nothing to undo
        let built = document.to_bytes().map_err(said)?;
        let document = Document::open_with(&self.workspace, &built, "", Render::of(&built, ""))
            .map_err(said)?;

        let source = ImageSource {
            path: path.to_path_buf(),
            format: match image.data {
                ImageData::Jpeg { .. } => ImageFormat::Jpeg,
                ImageData::Raw { .. } => ImageFormat::Png,
            },
            width: pixels_w,
            height: pixels_h,
            dpi,
        };
        let mut open = OpenDoc::start(document, self.mode);
        open.image = Some(source);
        let name = open
            .image
            .as_ref()
            .map(ImageSource::name)
            .unwrap_or_default();
        if unsaved {
            open.document.mark_unsaved();
        }
        self.add(open);
        Ok((name, pixels_w, pixels_h, dpi))
    }

    /// File > New, an image: the picture from the clipboard, or an empty white one of
    /// `width` × `height` pixels, at `dpi`. It counts as unsaved.
    pub fn new_image(&mut self, picture: NewPicture) -> Outcome {
        let (image, name) = match picture {
            NewPicture::Clipboard(mut image, dpi) => {
                image.dpi = Some((dpi, dpi));
                (image, CLIPBOARD_IMAGE)
            }
            NewPicture::Empty { width, height, dpi } => {
                let samples = u64::from(width) * u64::from(height);
                if width == 0 || height == 0 || samples > pdftouch_pdf::image::MAX_PIXELS {
                    return Err("The image is too large.".to_owned());
                }
                let samples = usize::try_from(samples).map_err(|_| "The image is too large.")?;
                let image = LoadedImage {
                    width,
                    height,
                    dpi: Some((dpi, dpi)),
                    orientation: pdftouch_core::imagefile::Orientation::Normal,
                    data: ImageData::Raw {
                        gray: true,
                        pixels: vec![255; samples],
                        alpha: None,
                    },
                };
                (image, EMPTY_IMAGE)
            }
        };
        let (name, pixels_w, pixels_h, dpi) = self.add_picture(&image, Path::new(name), true)?;
        Ok(format!(
            "{name}: {pixels_w} × {pixels_h} pixels at {:.0} dpi. Use Save to give it a file name.",
            dpi.0
        ))
    }

    /// Open a picture file as a document, or show it when it is open already.
    pub fn open_image(&mut self, path: &Path) -> Outcome {
        let size = std::fs::metadata(path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .len();
        if size > MAX_FILE {
            return Err(format!("{}: the file is too large.", path.display()));
        }
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let image = load_image(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;

        let (name, pixels_w, pixels_h, dpi) = self.add_picture(&image, path, false)?;
        self.remember(path);
        Ok(format!(
            "{name} opened: {pixels_w} × {pixels_h} pixels at {:.0} dpi.",
            dpi.0
        ))
    }
}
