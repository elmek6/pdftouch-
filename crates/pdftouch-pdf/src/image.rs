//! Image files as PDF image XObjects: JPEG as it is, PNG and clipboard bitmaps decoded.
//!
//! The Python original opens anything Pillow reads. This program has no general decoder,
//! on purpose (see `docs/DURUM.md`): a JPEG goes in untouched (`DCTDecode`), a PNG is
//! decoded with the `png` crate and Flate-compressed, its transparency becoming an
//! `/SMask`, and a bitmap off the clipboard (a screenshot) is read from its 24- or 32-bit
//! pixels. Everything else is refused with a sentence that says what was not understood.
//!
//! The file is a stranger's: sizes are bounded before anything is allocated and a damaged
//! file is an error.

use std::io::Cursor;

use lopdf::{Dictionary, Object, Stream};
use pdftouch_core::imagefile::{ImageError, MAX_SIDE, Orientation, parse_jpeg};

use crate::file::{FileError, PdfFile, Result};
use crate::workspace::ResourceHandle;

/// The most pixels one image may have: a 14,000 by 14,000 picture.
pub const MAX_PIXELS: u64 = 200_000_000;

/// A picture ready to become an XObject.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedImage {
    /// Width in pixels, as stored.
    pub width: u32,
    /// Height in pixels, as stored.
    pub height: u32,
    /// Pixels to the inch, when the file says so.
    pub dpi: Option<(f64, f64)>,
    /// How the stored picture is turned to be seen upright.
    pub orientation: Orientation,
    /// The picture itself.
    pub data: ImageData,
}

/// How the pixels are held.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageData {
    /// A JPEG file, to be embedded untouched.
    Jpeg {
        /// The whole file.
        bytes: Vec<u8>,
        /// Whether it has one component (grey) rather than three.
        gray: bool,
    },
    /// Decoded 8-bit pixels.
    Raw {
        /// Whether there is one sample per pixel (grey) rather than three (red, green, blue).
        gray: bool,
        /// The samples, row after row, with no padding.
        pixels: Vec<u8>,
        /// One transparency byte per pixel, when any pixel is not opaque.
        alpha: Option<Vec<u8>>,
    },
}

fn bounded(width: u32, height: u32) -> std::result::Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::Damaged("the picture has no size"));
    }
    if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(ImageError::TooLarge);
    }
    Ok(())
}

/// Write red-green-blue pixels (`width * height * 3` bytes) as a JPEG that says its
/// resolution. `quality` is 1 to 100. `None` when the sizes do not fit the data.
pub fn encode_jpeg(width: u32, height: u32, rgb: &[u8], dpi: f64, quality: u8) -> Option<Vec<u8>> {
    let expected = u64::from(width)
        .checked_mul(u64::from(height))?
        .checked_mul(3)?;
    if width == 0 || height == 0 || u64::try_from(rgb.len()).ok()? != expected {
        return None;
    }
    let mut out = Vec::new();
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    if dpi.is_finite() && (1.0..=65_535.0).contains(&dpi) {
        encoder.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi.round() as u16));
    }
    encoder
        .encode(rgb, width, height, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

/// Read an image file: told apart by its first bytes (JPEG, PNG, or one the `image` crate reads).
pub fn load_image(bytes: &[u8]) -> std::result::Result<LoadedImage, ImageError> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return load_jpeg(bytes);
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return load_png(bytes);
    }
    load_other(bytes)
}

/// BMP, GIF (first frame), TIFF (first page) and WebP, which the `image` crate decodes.
fn load_other(bytes: &[u8]) -> std::result::Result<LoadedImage, ImageError> {
    let guess = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ImageError::Damaged("the picture cannot be read"))?;
    match guess.format() {
        Some(
            image::ImageFormat::Bmp
            | image::ImageFormat::Gif
            | image::ImageFormat::Tiff
            | image::ImageFormat::WebP,
        ) => {}
        _ => {
            return Err(ImageError::Unsupported(
                "only PNG, JPEG, BMP, GIF, TIFF and WebP pictures can be added",
            ));
        }
    }
    let (width, height) = guess
        .into_dimensions()
        .map_err(|_| ImageError::Damaged("the picture header cannot be read"))?;
    bounded(width, height)?;
    let decoded = decode_with_image(bytes)?;
    Ok(from_decoded(&decoded, None, Orientation::Normal))
}

/// Decode with the `image` crate, within the same size bounds as everything else.
fn decode_with_image(bytes: &[u8]) -> std::result::Result<image::DynamicImage, ImageError> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ImageError::Damaged("the picture cannot be read"))?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS.saturating_mul(8));
    reader.limits(limits);
    reader
        .decode()
        .map_err(|_| ImageError::Damaged("the picture pixels cannot be read"))
}

/// A decoded picture as 8-bit grey or red-green-blue samples with an optional mask.
fn from_decoded(
    decoded: &image::DynamicImage,
    dpi: Option<(f64, f64)>,
    orientation: Orientation,
) -> LoadedImage {
    let (width, height) = (decoded.width(), decoded.height());
    let color = decoded.color();
    let (gray, pixels, alpha) = if !color.has_color() {
        let luma = decoded.to_luma_alpha8();
        let mut grey = Vec::with_capacity(luma.as_raw().len() / 2);
        let mut mask = Vec::with_capacity(luma.as_raw().len() / 2);
        for pixel in luma.as_raw().as_chunks::<2>().0 {
            grey.push(pixel[0]);
            mask.push(pixel[1]);
        }
        (true, grey, mask)
    } else {
        let rgba = decoded.to_rgba8();
        let mut colour = Vec::with_capacity(rgba.as_raw().len() / 4 * 3);
        let mut mask = Vec::with_capacity(rgba.as_raw().len() / 4);
        for pixel in rgba.as_raw().as_chunks::<4>().0 {
            colour.extend_from_slice(&pixel[..3]);
            mask.push(pixel[3]);
        }
        (false, colour, mask)
    };
    // a picture that is opaque everywhere needs no mask
    let alpha = alpha.iter().any(|value| *value != 255).then_some(alpha);
    LoadedImage {
        width,
        height,
        dpi,
        orientation,
        data: ImageData::Raw {
            gray,
            pixels,
            alpha,
        },
    }
}

fn load_jpeg(bytes: &[u8]) -> std::result::Result<LoadedImage, ImageError> {
    let info = parse_jpeg(bytes)?;
    bounded(info.width, info.height)?;
    if info.precision != 8 {
        return Err(ImageError::Unsupported("a JPEG that is not 8 bits"));
    }
    let gray = match info.components {
        1 => true,
        3 => false,
        // CMYK (Adobe's inverted kind too) is decoded and kept as red-green-blue pixels
        4 => {
            let decoded = decode_with_image(bytes)?;
            return Ok(from_decoded(&decoded, info.dpi, info.orientation));
        }
        _ => {
            return Err(ImageError::Unsupported(
                "a JPEG with an unusual colour layout",
            ));
        }
    };
    Ok(LoadedImage {
        width: info.width,
        height: info.height,
        dpi: info.dpi,
        orientation: info.orientation,
        data: ImageData::Jpeg {
            bytes: bytes.to_vec(),
            gray,
        },
    })
}

fn load_png(bytes: &[u8]) -> std::result::Result<LoadedImage, ImageError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_limits(png::Limits {
        bytes: usize::try_from(MAX_PIXELS)
            .unwrap_or(usize::MAX)
            .saturating_mul(4),
    });
    let mut reader = decoder
        .read_info()
        .map_err(|_| ImageError::Damaged("the PNG header cannot be read"))?;
    let (width, height) = reader.info().size();
    bounded(width, height)?;
    let dpi = reader.info().pixel_dims.and_then(|dims| match dims.unit {
        png::Unit::Meter => Some((f64::from(dims.xppu) * 0.0254, f64::from(dims.yppu) * 0.0254)),
        _ => None,
    });
    let mut buffer = vec![0; reader.output_buffer_size().ok_or(ImageError::TooLarge)?];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| ImageError::Damaged("the PNG pixels cannot be read"))?;
    let samples = buffer
        .get(..frame.buffer_size().min(buffer.len()))
        .unwrap_or_default();
    let pixels =
        usize::try_from(u64::from(width) * u64::from(height)).map_err(|_| ImageError::TooLarge)?;

    let (gray, channels, has_alpha) = match frame.color_type {
        png::ColorType::Grayscale => (true, 1, false),
        png::ColorType::GrayscaleAlpha => (true, 2, true),
        png::ColorType::Rgb => (false, 3, false),
        png::ColorType::Rgba => (false, 4, true),
        png::ColorType::Indexed => {
            return Err(ImageError::Unsupported(
                "a PNG whose palette was not expanded",
            ));
        }
    };
    if samples.len() < pixels.saturating_mul(channels) {
        return Err(ImageError::Damaged("the PNG has too few pixels"));
    }
    let samples = samples
        .get(..pixels * channels)
        .ok_or(ImageError::Damaged("the PNG has too few pixels"))?;
    let (pixels, alpha) = if has_alpha {
        let colour = channels - 1;
        let mut pixels = Vec::with_capacity(samples.len() / channels * colour);
        let mut alpha = Vec::with_capacity(samples.len() / channels);
        for pixel in samples.chunks_exact(channels) {
            if let Some((last, rest)) = pixel.split_last() {
                pixels.extend_from_slice(rest);
                alpha.push(*last);
            }
        }
        // a picture that is opaque everywhere needs no mask
        let alpha = alpha.iter().any(|value| *value != 255).then_some(alpha);
        (pixels, alpha)
    } else {
        (samples.to_vec(), None)
    };
    Ok(LoadedImage {
        width,
        height,
        dpi,
        orientation: Orientation::Normal,
        data: ImageData::Raw {
            gray,
            pixels,
            alpha,
        },
    })
}

/// Read a bitmap as Windows puts it on the clipboard: a `BITMAPINFOHEADER` (or one of its
/// longer forms) followed by the pixels. 24 and 32 bits to the pixel, uncompressed or with
/// bit fields; the transparency a 32-bit bitmap may carry is ignored, because screenshots
/// leave it at zero.
pub fn load_dib(bytes: &[u8]) -> std::result::Result<LoadedImage, ImageError> {
    let le32 = |at: usize| -> std::result::Result<u32, ImageError> {
        let four = bytes
            .get(at..at + 4)
            .ok_or(ImageError::Damaged("the bitmap header ends too soon"))?;
        let four: [u8; 4] = four
            .try_into()
            .map_err(|_| ImageError::Damaged("the bitmap header ends too soon"))?;
        Ok(u32::from_le_bytes(four))
    };
    let le16 = |at: usize| -> std::result::Result<u16, ImageError> {
        let two = bytes
            .get(at..at + 2)
            .ok_or(ImageError::Damaged("the bitmap header ends too soon"))?;
        let two: [u8; 2] = two
            .try_into()
            .map_err(|_| ImageError::Damaged("the bitmap header ends too soon"))?;
        Ok(u16::from_le_bytes(two))
    };
    let header = le32(0)? as usize;
    if header < 40 {
        return Err(ImageError::Unsupported("an old-style bitmap"));
    }
    let width = le32(4)? as i32;
    let height = le32(8)? as i32;
    let bits = le16(14)?;
    let compression = le32(16)?;
    let colours_used = le32(32)? as usize;
    if width <= 0 || height == 0 {
        return Err(ImageError::Damaged("the bitmap has no size"));
    }
    let (width, rows, bottom_up) = (width as u32, height.unsigned_abs(), height > 0);
    bounded(width, rows)?;
    if !matches!(bits, 24 | 32) || !matches!(compression, 0 | 3) {
        return Err(ImageError::Unsupported(
            "a bitmap that is not 24 or 32 bits to the pixel",
        ));
    }
    if bits == 24 && compression == 3 {
        return Err(ImageError::Unsupported("a 24-bit bitmap with bit fields"));
    }
    // the masks of a plain 40-byte header follow it; the longer headers hold them inside
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let start = header
        .checked_add(masks)
        .and_then(|start| start.checked_add(colours_used.min(256) * 4))
        .ok_or(ImageError::TooLarge)?;
    let per_pixel = usize::from(bits / 8);
    let stride = (width as usize)
        .checked_mul(per_pixel)
        .and_then(|row| row.checked_add(3))
        .ok_or(ImageError::TooLarge)?
        & !3;
    let body = bytes
        .get(start..)
        .ok_or(ImageError::Damaged("the bitmap has no pixels"))?;
    if body.len() < stride.saturating_mul(rows as usize - 1) + width as usize * per_pixel {
        return Err(ImageError::Damaged("the bitmap has too few pixels"));
    }
    let mut pixels = Vec::with_capacity(width as usize * rows as usize * 3);
    for row in 0..rows as usize {
        let source = if bottom_up {
            rows as usize - 1 - row
        } else {
            row
        };
        let from = source.saturating_mul(stride);
        let line = body
            .get(from..from.saturating_add(width as usize * per_pixel))
            .ok_or(ImageError::Damaged("the bitmap has too few pixels"))?;
        for pixel in line.chunks_exact(per_pixel) {
            if let [blue, green, red, ..] = *pixel {
                pixels.extend_from_slice(&[red, green, blue]);
            }
        }
    }
    Ok(LoadedImage {
        width,
        height: rows,
        dpi: None,
        orientation: Orientation::Normal,
        data: ImageData::Raw {
            gray: false,
            pixels,
            alpha: None,
        },
    })
}

/// One image XObject stream of the given colour space and sample data.
fn stream(width: u32, height: u32, gray: bool, content: Vec<u8>, filter: Option<&str>) -> Stream {
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", Object::Name(b"Image".to_vec()));
    dict.set("Width", Object::Integer(i64::from(width)));
    dict.set("Height", Object::Integer(i64::from(height)));
    let space: &[u8] = if gray { b"DeviceGray" } else { b"DeviceRGB" };
    dict.set("ColorSpace", Object::Name(space.to_vec()));
    dict.set("BitsPerComponent", Object::Integer(8));
    if let Some(filter) = filter {
        dict.set("Filter", Object::Name(filter.as_bytes().to_vec()));
    }
    Stream::new(dict, content)
}

impl PdfFile {
    /// Put a picture in this file as an image XObject and hand back the resource handle
    /// [`pdftouch_core::insert::add_image`] takes.
    pub fn embed_image(&self, image: &LoadedImage) -> Result<ResourceHandle> {
        let shared = self.shared();
        let mut file = shared.borrow_mut();
        let object = match &image.data {
            ImageData::Jpeg { bytes, gray } => {
                let made = stream(
                    image.width,
                    image.height,
                    *gray,
                    bytes.clone(),
                    Some("DCTDecode"),
                );
                file.add_object(Object::Stream(made))
            }
            ImageData::Raw {
                gray,
                pixels,
                alpha,
            } => {
                let mut made = stream(image.width, image.height, *gray, pixels.clone(), None);
                if made.compress().is_err() {
                    return Err(FileError::Image(ImageError::Damaged(
                        "the pixels cannot be packed",
                    )));
                }
                if let Some(alpha) = alpha {
                    let mut mask = stream(image.width, image.height, true, alpha.clone(), None);
                    if mask.compress().is_err() {
                        return Err(FileError::Image(ImageError::Damaged(
                            "the mask cannot be packed",
                        )));
                    }
                    let mask = file.add_object(Object::Stream(mask));
                    made.dict.set("SMask", Object::Reference(mask));
                }
                file.add_object(Object::Stream(made))
            }
        };
        Ok(ResourceHandle::new(self.id(), object))
    }
}
