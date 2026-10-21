//! Pictures as image XObjects: a JPEG as it is, a PNG decoded, a clipboard bitmap read, and
//! what happens to files that are damaged or too large.
//!
//! Every picture is made here in code; nothing is read from disk.

use pdftouch_core::imagefile::{ImageError, Orientation};
use pdftouch_core::insert::{Placement, Point, add_image};
use pdftouch_core::kinds::Kind;
use pdftouch_pdf::{ImageData, PdfFile, PdfWorkspace, load_dib, load_image};

// --------------------------------------------------------------------------- making PNGs

fn png_bytes(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
    set: impl FnOnce(&mut png::Encoder<'_, &mut Vec<u8>>),
) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        set(&mut encoder);
        let mut writer = encoder.write_header().expect("the PNG header is written");
        writer
            .write_image_data(data)
            .expect("the pixels are written");
    }
    out
}

fn raw(image: &pdftouch_pdf::LoadedImage) -> (bool, &[u8], Option<&[u8]>) {
    match &image.data {
        ImageData::Raw {
            gray,
            pixels,
            alpha,
        } => (*gray, pixels.as_slice(), alpha.as_deref()),
        other => panic!("decoded pixels were expected, not {other:?}"),
    }
}

// ----------------------------------------------------------------------------- PNG files

#[test]
fn an_rgb_png_gives_its_pixels_and_no_mask() {
    let pixels = [
        255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30, 40, 50, 60, 70, 80, 90,
    ];
    let file = png_bytes(
        3,
        2,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &pixels,
        |_| {},
    );
    let image = load_image(&file).expect("a PNG");
    assert_eq!((image.width, image.height), (3, 2));
    assert_eq!(image.orientation, Orientation::Normal);
    assert_eq!(image.dpi, None);
    let (gray, samples, alpha) = raw(&image);
    assert!(!gray);
    assert_eq!(samples, pixels);
    assert_eq!(alpha, None);
}

#[test]
fn transparency_becomes_a_separate_mask_only_when_something_is_transparent() {
    let see_through = [1, 2, 3, 255, 4, 5, 6, 0, 7, 8, 9, 128, 1, 1, 1, 255];
    let file = png_bytes(
        2,
        2,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &see_through,
        |_| {},
    );
    let image = load_image(&file).expect("a PNG");
    let (gray, samples, alpha) = raw(&image);
    assert!(!gray);
    assert_eq!(samples, [1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 1, 1]);
    assert_eq!(alpha, Some(&[255, 0, 128, 255][..]));

    let solid = [1, 2, 3, 255, 4, 5, 6, 255];
    let file = png_bytes(
        2,
        1,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &solid,
        |_| {},
    );
    let image = load_image(&file).expect("a PNG");
    assert_eq!(raw(&image).2, None, "an opaque picture needs no mask");
}

#[test]
fn grey_pictures_stay_grey_and_sixteen_bits_become_eight() {
    let file = png_bytes(
        2,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[10, 200],
        |_| {},
    );
    let (gray, samples, _) = raw(&load_image(&file).expect("a PNG")).clone_parts();
    assert!(gray);
    assert_eq!(samples, [10, 200]);

    let file = png_bytes(
        1,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &[0xAB, 0xCD, 0x12, 0x34, 0xFF, 0x00],
        |_| {},
    );
    let (_, samples, _) = raw(&load_image(&file).expect("a PNG")).clone_parts();
    assert_eq!(samples, [0xAB, 0x12, 0xFF], "the high byte of each sample");

    let file = png_bytes(
        2,
        1,
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        &[9, 255, 8, 0],
        |_| {},
    );
    let image = load_image(&file).expect("a PNG");
    let (gray, samples, alpha) = raw(&image);
    assert!(gray);
    assert_eq!(samples, [9, 8]);
    assert_eq!(alpha, Some(&[255, 0][..]));
}

/// The three parts of a decoded picture, owned, so a test can hold them past the picture.
trait CloneParts {
    fn clone_parts(&self) -> (bool, Vec<u8>, Option<Vec<u8>>);
}

impl CloneParts for (bool, &[u8], Option<&[u8]>) {
    fn clone_parts(&self) -> (bool, Vec<u8>, Option<Vec<u8>>) {
        (self.0, self.1.to_vec(), self.2.map(<[u8]>::to_vec))
    }
}

#[test]
fn a_palette_picture_is_expanded_with_its_transparent_entries() {
    let file = png_bytes(
        2,
        1,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &[0, 1],
        |encoder| {
            encoder.set_palette(vec![255, 0, 0, 0, 0, 255]);
            encoder.set_trns(vec![0, 255]);
        },
    );
    let image = load_image(&file).expect("a PNG");
    let (gray, samples, alpha) = raw(&image);
    assert!(!gray);
    assert_eq!(samples, [255, 0, 0, 0, 0, 255]);
    assert_eq!(alpha, Some(&[0, 255][..]));
}

#[test]
fn the_resolution_of_a_png_is_pixels_to_the_inch() {
    let file = png_bytes(
        1,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[0],
        |encoder| {
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: 3780,
                yppu: 7559,
                unit: png::Unit::Meter,
            }));
        },
    );
    let (x, y) = load_image(&file).expect("a PNG").dpi.expect("a resolution");
    assert!(
        (x - 96.012).abs() < 0.01 && (y - 192.0).abs() < 0.1,
        "{x} {y}"
    );

    let file = png_bytes(
        1,
        1,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &[0],
        |encoder| {
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: 1,
                yppu: 1,
                unit: png::Unit::Unspecified,
            }));
        },
    );
    assert_eq!(
        load_image(&file).expect("a PNG").dpi,
        None,
        "no unit, no resolution"
    );
}

#[test]
fn damaged_png_files_are_refused_and_never_crash() {
    let pixels = [9u8; 4 * 4 * 3];
    let file = png_bytes(
        4,
        4,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &pixels,
        |_| {},
    );
    assert!(load_image(&file).is_ok());
    for cut in 0..file.len() {
        let _ = load_image(&file[..cut]); // an error or a picture, not a panic
    }
    for at in 0..file.len() {
        let mut damaged = file.clone();
        damaged[at] ^= 0xFF;
        let _ = load_image(&damaged);
    }
}

#[test]
fn a_picture_too_large_is_refused_before_anything_is_allocated() {
    // a header that claims 60,000 by 60,000 pixels, with the pixels left out
    let mut file = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut header = Vec::new();
    header.extend_from_slice(&60_000u32.to_be_bytes());
    header.extend_from_slice(&60_000u32.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    file.extend_from_slice(&13u32.to_be_bytes());
    file.extend_from_slice(b"IHDR");
    file.extend_from_slice(&header);
    file.extend_from_slice(&0u32.to_be_bytes()); // a checksum nobody checks first
    assert!(load_image(&file).is_err());
}

#[test]
fn other_kinds_of_file_say_what_they_are_not() {
    for junk in [&b""[..], b"hello world", b"%PDF-1.7"] {
        assert!(
            matches!(load_image(junk), Err(ImageError::Unsupported(_))),
            "{junk:?}"
        );
    }
}

// ---------------------------------------------------------------------------- JPEG files

fn jpeg(width: u16, height: u16, components: u8) -> Vec<u8> {
    let mut frame = vec![8];
    frame.extend_from_slice(&height.to_be_bytes());
    frame.extend_from_slice(&width.to_be_bytes());
    frame.push(components);
    for id in 0..components {
        frame.extend_from_slice(&[id + 1, 0x11, 0]);
    }
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xC0];
    out.extend_from_slice(&((frame.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&frame);
    out.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
    out
}

#[test]
fn a_jpeg_is_kept_exactly_as_it_is() {
    let file = jpeg(640, 480, 3);
    let image = load_image(&file).expect("a JPEG");
    assert_eq!((image.width, image.height), (640, 480));
    match &image.data {
        ImageData::Jpeg { bytes, gray } => {
            assert_eq!(bytes, &file, "the file goes in untouched");
            assert!(!gray);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        load_image(&jpeg(8, 8, 1)).expect("a JPEG").data,
        ImageData::Jpeg { gray: true, .. }
    ));
    // CMYK goes to the general decoder, and this one has no picture data
    assert!(load_image(&jpeg(8, 8, 4)).is_err());
}

// ------------------------------------------------------------------- clipboard bitmaps

/// A packed bitmap: the 40-byte header and the pixel rows.
fn dib(width: i32, height: i32, bits: u16, compression: u32, rows: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(&compression.to_le_bytes());
    out.extend_from_slice(&[0; 20]); // size, resolution, colours: all zero
    if compression == 3 {
        out.extend_from_slice(&[0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0]);
    }
    out.extend_from_slice(rows);
    out
}

#[test]
fn a_24_bit_bitmap_is_turned_right_side_up_and_unpadded() {
    // 2 wide, 2 high, bottom row first, each row padded to four bytes; blue, green, red
    let bottom = [255, 0, 0, 0, 255, 0, 0, 0]; // blue, green (BGR) + 2 padding
    let top = [0, 0, 255, 255, 255, 255, 0, 0]; // red, white + 2 padding
    let rows: Vec<u8> = bottom.iter().chain(&top).copied().collect();
    let image = load_dib(&dib(2, 2, 24, 0, &rows)).expect("a bitmap");
    assert_eq!((image.width, image.height), (2, 2));
    let (gray, samples, alpha) = raw(&image);
    assert!(!gray);
    assert_eq!(alpha, None);
    assert_eq!(
        samples,
        [255, 0, 0, 255, 255, 255, 0, 0, 255, 0, 255, 0],
        "red, white / blue, green"
    );
}

#[test]
fn a_32_bit_bitmap_ignores_its_transparency_and_a_negative_height_is_top_down() {
    // blue, green, red, alpha(0): a screenshot leaves the alpha empty
    let rows = [10, 20, 30, 0, 40, 50, 60, 0];
    let image = load_dib(&dib(2, -1, 32, 0, &rows)).expect("a bitmap");
    let (_, samples, alpha) = raw(&image);
    assert_eq!(samples, [30, 20, 10, 60, 50, 40]);
    assert_eq!(alpha, None, "never see-through");
    assert!(
        load_dib(&dib(2, 1, 32, 3, &rows)).is_ok(),
        "with bit fields"
    );
}

#[test]
fn bitmaps_that_cannot_be_read_are_refused() {
    let rows = [0u8; 16];
    assert!(load_dib(&[]).is_err());
    assert!(
        load_dib(&dib(2, 2, 8, 0, &rows)).is_err(),
        "palette bitmaps"
    );
    assert!(load_dib(&dib(2, 2, 24, 1, &rows)).is_err(), "run-length");
    assert!(
        load_dib(&dib(2, 2, 24, 0, &rows[..5])).is_err(),
        "too few pixels"
    );
    assert!(load_dib(&dib(0, 2, 24, 0, &rows)).is_err());
    assert!(load_dib(&dib(2, 0, 24, 0, &rows)).is_err());
    assert!(
        load_dib(&dib(i32::MAX, 5, 24, 0, &rows)).is_err(),
        "a size that would not fit in memory"
    );
    let good = dib(2, 2, 24, 0, &[0u8; 16]);
    for cut in 0..good.len() {
        let _ = load_dib(&good[..cut]);
    }
}

// ------------------------------------------------------------------------- XObjects

/// A one-page file with an empty page.
fn blank() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let content = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        Vec::new(),
    )));
    let mut page = lopdf::Dictionary::new();
    page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
    page.set("Parent", lopdf::Object::Reference(pages_id));
    page.set(
        "MediaBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
    );
    page.set(
        "Resources",
        lopdf::Object::Reference(
            doc.add_object(lopdf::Object::Dictionary(lopdf::Dictionary::new())),
        ),
    );
    page.set("Contents", lopdf::Object::Reference(content));
    let page_id = doc.add_object(lopdf::Object::Dictionary(page));
    let mut pages = lopdf::Dictionary::new();
    pages.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
    pages.set(
        "Kids",
        lopdf::Object::Array(vec![lopdf::Object::Reference(page_id)]),
    );
    pages.set("Count", lopdf::Object::Integer(1));
    doc.objects
        .insert(pages_id, lopdf::Object::Dictionary(pages));
    let mut catalog = lopdf::Dictionary::new();
    catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", lopdf::Object::Reference(pages_id));
    let catalog_id = doc.add_object(lopdf::Object::Dictionary(catalog));
    doc.trailer
        .set("Root", lopdf::Object::Reference(catalog_id));
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("a built file saves");
    out
}

fn stream_of(file: &PdfFile, handle: pdftouch_pdf::ResourceHandle) -> lopdf::Stream {
    let shared = file.shared();
    let doc = shared.borrow();
    doc.get_object(handle.object)
        .expect("the image object is there")
        .as_stream()
        .expect("it is a stream")
        .clone()
}

#[test]
fn a_jpeg_xobject_keeps_the_file_and_names_its_filter() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &blank()).expect("the file opens");
    let source = jpeg(30, 20, 3);
    let image = load_image(&source).expect("a JPEG");
    let handle = file.embed_image(&image).expect("it embeds");
    let stream = stream_of(&file, handle);
    assert_eq!(stream.content, source);
    let dict = &stream.dict;
    assert_eq!(
        dict.get(b"Subtype").and_then(lopdf::Object::as_name).ok(),
        Some(&b"Image"[..])
    );
    assert_eq!(
        dict.get(b"Filter").and_then(lopdf::Object::as_name).ok(),
        Some(&b"DCTDecode"[..])
    );
    assert_eq!(
        dict.get(b"ColorSpace")
            .and_then(lopdf::Object::as_name)
            .ok(),
        Some(&b"DeviceRGB"[..])
    );
    assert_eq!(
        dict.get(b"Width").and_then(lopdf::Object::as_i64).ok(),
        Some(30)
    );
    assert_eq!(
        dict.get(b"Height").and_then(lopdf::Object::as_i64).ok(),
        Some(20)
    );
    assert_eq!(
        dict.get(b"BitsPerComponent")
            .and_then(lopdf::Object::as_i64)
            .ok(),
        Some(8)
    );
}

#[test]
fn a_png_xobject_is_flate_packed_with_its_mask_beside_it() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &blank()).expect("the file opens");
    // 32 by 32 pixels, all one colour, the left half see-through: it packs well
    let mut pixels = Vec::new();
    for _row in 0..32 {
        for column in 0..32 {
            pixels.extend_from_slice(&[1, 2, 3, if column < 16 { 0 } else { 255 }]);
        }
    }
    let png = png_bytes(
        32,
        32,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &pixels,
        |_| {},
    );
    let handle = file
        .embed_image(&load_image(&png).expect("a PNG"))
        .expect("it embeds");
    let stream = stream_of(&file, handle);
    assert_eq!(
        stream.filters().expect("a filter list"),
        [b"FlateDecode".as_slice()],
        "packed with Flate"
    );
    assert!(stream.content.len() < 32 * 32 * 3, "and smaller for it");
    let colours: Vec<u8> = (0..32 * 32).flat_map(|_| [1, 2, 3]).collect();
    assert_eq!(stream.decompressed_content().expect("it unpacks"), colours);
    let mask = stream
        .dict
        .get(b"SMask")
        .and_then(lopdf::Object::as_reference)
        .expect("the mask is a reference");
    let shared = file.shared();
    let doc = shared.borrow();
    let mask = doc
        .get_object(mask)
        .and_then(lopdf::Object::as_stream)
        .expect("a stream");
    let coverage: Vec<u8> = (0..32 * 32)
        .map(|n| if n % 32 < 16 { 0 } else { 255 })
        .collect();
    assert_eq!(mask.decompressed_content().expect("it unpacks"), coverage);
    assert_eq!(
        mask.dict
            .get(b"ColorSpace")
            .and_then(lopdf::Object::as_name)
            .ok(),
        Some(&b"DeviceGray"[..])
    );
}

#[test]
fn a_placed_picture_is_an_image_object_on_the_page_and_survives_a_save() {
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &blank()).expect("the file opens");
    let png = png_bytes(
        2,
        2,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &[7u8; 12],
        |_| {},
    );
    let handle = file
        .embed_image(&load_image(&png).expect("a PNG"))
        .expect("it embeds");
    let mut editor = file.editor(0).expect("an editor");
    let index = add_image(
        &mut editor,
        handle,
        &Placement::at(Point::new(10.0, 10.0)),
        80.0,
        40.0,
    )
    .expect("it is placed");
    assert_eq!(
        editor.object(index).expect("the object").kind(),
        Kind::Image
    );
    editor.commit();
    drop(editor);

    let saved = file.to_bytes().expect("the file saves");
    let again = PdfFile::open(&workspace, &saved).expect("it opens again");
    let editor = again.editor(0).expect("an editor");
    assert_eq!(editor.objects().len(), 1);
    assert_eq!(editor.objects()[0].kind(), Kind::Image);
}

// --------------------------------------------------------------------------- other formats

/// A 3 by 2 picture, left half red, right part blue, written as `format`.
fn picture_as(format: image::ImageFormat) -> Vec<u8> {
    let mut picture = image::RgbImage::new(3, 2);
    for (x, _, pixel) in picture.enumerate_pixels_mut() {
        *pixel = if x == 0 {
            image::Rgb([255, 0, 0])
        } else {
            image::Rgb([0, 0, 255])
        };
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(picture)
        .write_to(&mut out, format)
        .expect("the picture is written");
    out.into_inner()
}

#[test]
fn bmp_gif_tiff_and_webp_pictures_are_decoded_to_pixels() {
    for format in [
        image::ImageFormat::Bmp,
        image::ImageFormat::Gif,
        image::ImageFormat::Tiff,
        image::ImageFormat::WebP,
    ] {
        let loaded = load_image(&picture_as(format)).unwrap_or_else(|e| panic!("{format:?}: {e}"));
        assert_eq!((loaded.width, loaded.height), (3, 2), "{format:?}");
        let ImageData::Raw {
            gray,
            pixels,
            alpha,
        } = loaded.data
        else {
            panic!("{format:?}: decoded pixels are expected");
        };
        assert!(!gray && alpha.is_none(), "{format:?}");
        assert_eq!(pixels.len(), 3 * 2 * 3, "{format:?}");
        // the first pixel is red, the last blue (GIF may shift colours a little: it has a palette)
        assert!(
            pixels[0] > 200 && pixels[2] < 60,
            "{format:?}: {:?}",
            &pixels[..3]
        );
        assert!(
            pixels[15] < 60 && pixels[17] > 200,
            "{format:?}: {:?}",
            &pixels[15..]
        );
    }
}

#[test]
fn a_picture_that_is_cut_short_or_not_a_picture_is_an_error() {
    let bmp = picture_as(image::ImageFormat::Bmp);
    assert!(load_image(&bmp[..bmp.len() / 2]).is_err());
    assert!(load_image(b"GIF89a").is_err());
    let error = load_image(b"words, not pixels").expect_err("not a picture");
    assert!(error.to_string().contains("BMP"), "{error}");
}

#[test]
fn a_jpeg_written_here_reads_back_with_its_size_and_resolution() {
    let rgb: Vec<u8> = (0..16 * 8).flat_map(|_| [200u8, 40, 40]).collect();
    let bytes = pdftouch_pdf::encode_jpeg(16, 8, &rgb, 144.0, 95).expect("encoded");
    assert!(bytes.starts_with(&[0xFF, 0xD8]));
    let loaded = load_image(&bytes).expect("a JPEG");
    assert_eq!((loaded.width, loaded.height), (16, 8));
    let (dpi_x, dpi_y) = loaded.dpi.expect("the resolution is written");
    assert!((dpi_x - 144.0).abs() < 0.5 && (dpi_y - 144.0).abs() < 0.5);
    assert!(pdftouch_pdf::encode_jpeg(16, 8, &rgb[..10], 96.0, 95).is_none());
    assert!(pdftouch_pdf::encode_jpeg(0, 8, &[], 96.0, 95).is_none());
}
