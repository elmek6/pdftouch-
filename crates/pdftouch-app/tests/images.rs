//! Adding pictures without the window: from a file and from the clipboard.
//!
//! Every picture is made here in code. Where a test looks at where the picture landed it
//! asks the renderer for the box, so that part needs `pdfium.dll` and says so and passes
//! without it.

use std::path::PathBuf;

use pdftouch_app::shell::{Pasted, Shell};
use pdftouch_app::sysclip::{ClipImage, MemoryClipboard};
use pdftouch_core::pagerange::PageSize;

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-b4-images-{name}"));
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

fn shell() -> Shell {
    let mut shell = Shell::new();
    shell.set_clipboard(Box::new(MemoryClipboard::default()));
    shell.new_document(PageSize::A4).expect("a new document");
    shell
}

fn objects(shell: &mut Shell) -> usize {
    shell.facts().expect("a page").objects
}

/// The page content as text.
fn content(shell: &mut Shell) -> String {
    let open = shell.current_mut().expect("open");
    String::from_utf8_lossy(open.document.editor(0).expect("an editor").data()).into_owned()
}

/// The last box the renderer reports on the page, `None` without the renderer.
fn last_box(shell: &mut Shell) -> Option<[f64; 4]> {
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu denetim atlandi (vendor/pdfium.dll)");
        return None;
    }
    shell.layout()?.bounds.last().copied()
}

#[test]
fn a_picture_is_placed_at_its_own_size_in_the_middle_of_the_page_and_selected() {
    let folder = scratch("size");
    let mut shell = shell();
    // 192 by 96 pixels at 96 to the inch: 144 by 72 points
    let file = folder.join("small.png");
    std::fs::write(&file, png_file(192, 96, Some(96))).expect("written");
    let said = shell.add_image_file(&file).expect("added");
    assert!(said.contains("Image added"), "{said}");
    assert_eq!(objects(&mut shell), 1);
    assert!(shell.current().expect("open").document.dirty());

    if let Some(bounds) = last_box(&mut shell) {
        let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
        assert!(
            (width - 144.0).abs() < 0.5 && (height - 72.0).abs() < 0.5,
            "{bounds:?}"
        );
        let (middle_x, middle_y) = ((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0);
        assert!((middle_x - 595.276 / 2.0).abs() < 0.5, "{bounds:?}");
        assert!((middle_y - 841.89 / 2.0).abs() < 0.5, "{bounds:?}");
        assert_eq!(shell.selection(), &[0], "it can be moved at once");
    }

    // and the renderer really draws it: the middle of the page is the picture's grey
    if let Some(bitmap) = shell.render(1.0) {
        let at = bitmap.stride * (bitmap.height / 2) + 3 * (bitmap.width / 2);
        assert_eq!(&bitmap.data[at..at + 3], &[200, 200, 200]);
    }

    shell.undo().expect("undone");
    assert_eq!(objects(&mut shell), 0, "one undo step");
}

#[test]
fn a_picture_without_a_resolution_is_taken_at_96_to_the_inch_and_a_large_one_is_fitted() {
    let folder = scratch("fit");
    let mut shell = shell();
    let plain = folder.join("plain.png");
    std::fs::write(&plain, png_file(96, 96, None)).expect("written");
    shell.add_image_file(&plain).expect("added");
    if let Some(bounds) = last_box(&mut shell) {
        assert!(
            ((bounds[2] - bounds[0]) - 72.0).abs() < 0.5,
            "96 pixels at 96 dpi: {bounds:?}"
        );
    }

    // 4000 by 1000 pixels at 96 to the inch would be 3000 points wide: 80 % of the page
    let large = folder.join("large.png");
    std::fs::write(&large, png_file(4000, 1000, None)).expect("written");
    shell.add_image_file(&large).expect("added");
    if let Some(bounds) = last_box(&mut shell) {
        let (width, height) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
        assert!((width - 0.8 * 595.276).abs() < 0.5, "{bounds:?}");
        assert!(
            (width / height - 4.0).abs() < 0.01,
            "the shape is kept: {bounds:?}"
        );
    }
}

#[test]
fn a_jpeg_stored_sideways_is_drawn_upright_by_its_matrix() {
    let folder = scratch("turned");
    let mut shell = shell();
    // 100 wide, 50 high as stored, 72 to the inch; tagged "rotate a quarter clockwise"
    let file = folder.join("phone.jpg");
    std::fs::write(&file, jpeg_file(100, 50, Some(6), 3)).expect("written");
    shell.add_image_file(&file).expect("added");
    assert_eq!(objects(&mut shell), 1);
    let stream = content(&mut shell);
    // it is seen 50 wide and 100 high: the stored x axis runs down (0, -50), the stored
    // y axis runs right (100, 0), from the top-left corner of the box
    let operands: Vec<f64> = stream
        .split_whitespace()
        .take_while(|word| *word != "cm")
        .filter_map(|word| word.parse().ok())
        .collect();
    let last: Vec<f64> = operands.iter().rev().take(6).rev().copied().collect();
    assert_eq!(last.len(), 6, "{stream}");
    assert!(
        last[0].abs() < 1e-6 && (last[1] + 100.0).abs() < 1e-6,
        "{last:?}"
    );
    assert!(
        (last[2] - 50.0).abs() < 1e-6 && last[3].abs() < 1e-6,
        "{last:?}"
    );
    // the box seen is 50 by 100 around the page's middle: its top-left corner is the origin
    assert!((last[4] - (595.276 / 2.0 - 25.0)).abs() < 0.01, "{last:?}");
    assert!((last[5] - (841.89 / 2.0 + 50.0)).abs() < 0.01, "{last:?}");

    let upright = folder.join("plain.jpg");
    std::fs::write(&upright, jpeg_file(100, 50, None, 3)).expect("written");
    shell.add_image_file(&upright).expect("added");
    assert_eq!(objects(&mut shell), 2);
}

#[test]
fn files_that_are_not_usable_pictures_are_refused_and_leave_the_page_alone() {
    let folder = scratch("refused");
    let mut shell = shell();
    let text = folder.join("notes.png");
    std::fs::write(&text, b"just some words").expect("written");
    let error = shell.add_image_file(&text).expect_err("not a picture");
    assert!(error.contains("PNG and JPEG"), "{error}");

    let missing = folder.join("missing.png");
    assert!(shell.add_image_file(&missing).is_err());

    let cut = folder.join("cut.png");
    let whole = png_file(64, 64, None);
    std::fs::write(&cut, &whole[..whole.len() / 2]).expect("written");
    assert!(shell.add_image_file(&cut).is_err());

    let cmyk = folder.join("cmyk.jpg");
    std::fs::write(&cmyk, jpeg_file(8, 8, None, 4)).expect("written");
    let error = shell.add_image_file(&cmyk).expect_err("CMYK");
    assert!(error.contains("CMYK"), "{error}");

    assert_eq!(objects(&mut shell), 0);
    assert!(!shell.current().expect("open").document.can_undo());
}

#[test]
fn a_picture_on_the_clipboard_is_added_whichever_form_it_is_in() {
    let folder = scratch("clipboard");
    let mut shell = shell();
    assert!(!shell.clipboard_has_image());
    assert!(shell.add_image_from_clipboard().is_err(), "nothing there");

    let mut memory = MemoryClipboard {
        image: Some(ClipImage::Png(png_file(10, 10, None))),
        ..MemoryClipboard::default()
    };
    shell.set_clipboard(Box::new(memory.clone()));
    assert!(shell.clipboard_has_image());
    shell.add_image_from_clipboard().expect("a PNG");

    // a 2 by 1 bitmap, 24 bits, bottom row first (one row), padded to four bytes
    let mut dib = Vec::new();
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&2i32.to_le_bytes());
    dib.extend_from_slice(&1i32.to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&24u16.to_le_bytes());
    dib.extend_from_slice(&[0; 24]);
    dib.extend_from_slice(&[255, 0, 0, 0, 0, 255, 0, 0]);
    memory.image = Some(ClipImage::Dib(dib));
    shell.set_clipboard(Box::new(memory.clone()));
    shell.add_image_from_clipboard().expect("a bitmap");

    let file = folder.join("copied.png");
    std::fs::write(&file, png_file(20, 20, None)).expect("written");
    memory.image = Some(ClipImage::File(file));
    shell.set_clipboard(Box::new(memory.clone()));
    shell.add_image_from_clipboard().expect("a file");
    assert_eq!(objects(&mut shell), 3);

    memory.image = Some(ClipImage::Png(b"not a png".to_vec()));
    shell.set_clipboard(Box::new(memory));
    assert!(shell.add_image_from_clipboard().is_err());
    assert_eq!(objects(&mut shell), 3);
}

#[test]
fn pasting_prefers_objects_then_a_picture_then_text() {
    let mut shell = shell();
    let mut memory = MemoryClipboard {
        text: Some("words".to_owned()),
        image: Some(ClipImage::Png(png_file(10, 10, None))),
        ..MemoryClipboard::default()
    };
    shell.set_clipboard(Box::new(memory.clone()));
    assert!(shell.can_paste());

    let pasted = shell.paste().expect("pasted");
    assert!(
        matches!(pasted, Pasted::Objects(_)),
        "a picture beats text: {pasted:?}"
    );
    assert_eq!(objects(&mut shell), 1);

    memory.image = None;
    shell.set_clipboard(Box::new(memory));
    assert_eq!(shell.paste(), Ok(Pasted::Text("words".to_owned())));
}
