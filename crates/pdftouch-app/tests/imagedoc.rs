//! A picture file opened as a document: a page the size of the picture at its own
//! resolution, a clean document, no page operations, and PNG out again.

use std::path::PathBuf;

use pdftouch_app::shell::{ImageFormat, Shell, is_image_file};

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-imagedoc-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

/// A PNG of `width` by `height` pixels, all one colour.
fn png_file(width: u32, height: u32, dpi: Option<u32>) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(dpi) = dpi {
            let per_metre = (f64::from(dpi) / 0.0254).round() as u32;
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: per_metre,
                yppu: per_metre,
                unit: png::Unit::Meter,
            }));
        }
        let mut writer = encoder.write_header().expect("the header");
        writer
            .write_image_data(&vec![200u8; (width * height * 3) as usize])
            .expect("the pixels");
    }
    out
}

/// A JPEG header with no picture data, `width` by `height`, optionally stored turned.
fn jpeg_file(width: u16, height: u16, orientation: Option<u16>, components: u8) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    out.extend_from_slice(&[0xFF, 0xE0, 0, 16]);
    out.extend_from_slice(b"JFIF\0\x01\x01\x01\0\x48\0\x48\0\0"); // 72 dots to the inch
    if let Some(orientation) = orientation {
        let mut tiff = b"MM\0\x2A\0\0\0\x08\0\x01".to_vec();
        tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1]);
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&tiff);
    }
    out.extend_from_slice(&[0xFF, 0xC0]);
    out.extend_from_slice(&(8 + 3 * u16::from(components)).to_be_bytes());
    out.push(8);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.push(components);
    for id in 0..components {
        out.extend_from_slice(&[id + 1, 0x11, 0]);
    }
    out.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0xD9]);
    out
}

fn shown(shell: &mut Shell, group: &str, label: &str) -> Option<String> {
    shell
        .properties()
        .into_iter()
        .filter(|candidate| candidate.title == group)
        .flat_map(|group| group.rows)
        .find(|row| row.label == label)
        .map(|row| row.shown)
}

#[test]
fn a_png_opens_as_a_page_the_size_of_the_picture_at_its_resolution() {
    let folder = scratch("png");
    let file = folder.join("scan.png");
    std::fs::write(&file, png_file(200, 100, Some(144))).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("a picture opens");
    let open = shell.current().expect("open");
    let image = open.image.as_ref().expect("a picture document");
    assert_eq!(image.format, ImageFormat::Png);
    assert_eq!((image.width, image.height), (200, 100));
    assert!((image.dpi.0 - 144.0).abs() < 0.5, "{:?}", image.dpi);
    assert_eq!(open.name(), "scan.png");
    assert!(!open.document.dirty());
    assert!(!open.document.can_undo());
    assert_eq!(open.document.page_count(), 1);
    let facts = shell.facts().expect("facts");
    assert!(
        (facts.size.0 - 100.0).abs() < 0.1 && (facts.size.1 - 50.0).abs() < 0.1,
        "{:?}",
        facts.size
    );
}

#[test]
fn a_picture_without_a_resolution_is_taken_at_96_dpi() {
    let folder = scratch("nodpi");
    let file = folder.join("plain.png");
    std::fs::write(&file, png_file(96, 48, None)).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("a picture opens");
    let facts = shell.facts().expect("facts");
    assert!((facts.size.0 - 72.0).abs() < 0.1 && (facts.size.1 - 36.0).abs() < 0.1);
}

#[test]
fn a_jpeg_opens_and_a_sideways_one_is_a_portrait_page() {
    let folder = scratch("jpeg");
    let file = folder.join("phone.JPG");
    std::fs::write(&file, jpeg_file(400, 200, Some(6), 3)).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("a jpeg opens");
    let open = shell.current().expect("open");
    assert_eq!(
        open.image.as_ref().expect("picture").format,
        ImageFormat::Jpeg
    );
    let facts = shell.facts().expect("facts");
    assert!(facts.size.1 > facts.size.0, "{:?}", facts.size);
}

#[test]
fn the_same_picture_is_not_opened_twice() {
    let folder = scratch("twice");
    let file = folder.join("a.png");
    std::fs::write(&file, png_file(10, 10, None)).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("opens");
    let said = shell.open_path(&file).expect("shown again");
    assert!(said.contains("already open"), "{said}");
    assert_eq!(shell.docs().len(), 1);
}

#[test]
fn pictures_that_cannot_be_read_are_refused_and_nothing_opens() {
    let folder = scratch("bad");
    let bmp = folder.join("old.bmp");
    std::fs::write(&bmp, b"BM not a real bitmap").expect("written");
    let broken = folder.join("broken.png");
    std::fs::write(&broken, b"\x89PNG junk").expect("written");
    let mut shell = Shell::new();
    assert!(shell.open_path(&bmp).is_err());
    assert!(shell.open_path(&broken).is_err());
    assert!(shell.open_path(folder.join("missing.png")).is_err());
    assert!(shell.docs().is_empty());
}

#[test]
fn the_picture_extensions_are_the_ones_of_the_original() {
    for name in [
        "a.png", "a.PNG", "a.jpg", "a.jpeg", "a.bmp", "a.gif", "a.tif", "a.tiff", "a.webp",
    ] {
        assert!(is_image_file(std::path::Path::new(name)), "{name}");
    }
    assert!(!is_image_file(std::path::Path::new("a.pdf")));
    assert!(!is_image_file(std::path::Path::new("png")));
}

#[test]
fn the_properties_describe_the_picture_file_and_keep_the_page_size() {
    let folder = scratch("props");
    let file = folder.join("p.png");
    std::fs::write(&file, png_file(30, 20, Some(96))).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("opens");
    let titles: Vec<&str> = shell.properties().iter().map(|group| group.title).collect();
    assert_eq!(titles, ["Page", "Image file"]);
    assert_eq!(
        shown(&mut shell, "Image file", "Format").as_deref(),
        Some("PNG")
    );
    assert_eq!(
        shown(&mut shell, "Image file", "Pixel size").as_deref(),
        Some("30 × 20")
    );
    assert_eq!(
        shown(&mut shell, "Image file", "Resolution (dpi)").as_deref(),
        Some("96")
    );
    let width = shell
        .properties()
        .into_iter()
        .flat_map(|group| group.rows)
        .find(|row| row.label == "Width (mm)")
        .expect("a width");
    assert!(width.prop.is_none(), "a picture keeps its size");
}

#[test]
fn a_picture_is_written_out_as_png_at_its_resolution() {
    let folder = scratch("export");
    let file = folder.join("src.png");
    std::fs::write(&file, png_file(64, 32, Some(192))).expect("written");
    let mut shell = Shell::new();
    shell.open_path(&file).expect("opens");
    let out = folder.join("out.png");
    match shell.save(Some(out.clone())) {
        Ok(_) => {}
        Err(said) if said.contains("pdfium") => {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
        Err(said) => panic!("{said}"),
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(std::fs::read(&out).expect("read")));
    let reader = decoder.read_info().expect("a PNG");
    let info = reader.info();
    assert_eq!((info.width, info.height), (64, 32));
    let dims = info.pixel_dims.expect("a resolution");
    assert!((f64::from(dims.xppu) * 0.0254 - 192.0).abs() < 1.0);
    assert!(!shell.current().expect("open").document.dirty());
}
