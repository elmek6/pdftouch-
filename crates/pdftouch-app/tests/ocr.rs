//! Object > OCR without the window: a picture drawn here from a dot-matrix alphabet is added to
//! a page, read, and its text lands on the page as one undo step. Needs `pdfium.dll`, an
//! installed font and a Windows OCR language; without any of them the test says so and passes.

use pdftouch_app::action::Action;
use pdftouch_app::controller::Controller;
use pdftouch_app::shell::Shell;
use pdftouch_app::store::Store;
use pdftouch_app::sysclip::MemoryClipboard;
use pdftouch_core::pagerange::PageSize;

const GLYPHS: &[(char, [&str; 7])] = &[
    (
        'H',
        [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
];

/// "HELLO HERO" in black dots on white, as a PNG file.
fn text_png() -> Vec<u8> {
    let (text, scale, margin) = ("HELLO HERO", 8usize, 24usize);
    let width = margin * 2 + text.len() * 6 * scale;
    let height = margin * 2 + 7 * scale;
    let mut rgb = vec![255u8; width * height * 3];
    for (at, letter) in text.chars().enumerate() {
        let rows = GLYPHS
            .iter()
            .find(|(c, _)| *c == letter)
            .expect("a glyph")
            .1;
        for (row, line) in rows.iter().enumerate() {
            for (col, dot) in line.chars().enumerate() {
                if dot == '#' {
                    for y in 0..scale {
                        for x in 0..scale {
                            let px = margin + (at * 6 + col) * scale + x;
                            let py = margin + row * scale + y;
                            rgb[(py * width + px) * 3..][..3].copy_from_slice(&[0, 0, 0]);
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("a header");
        writer.write_image_data(&rgb).expect("the pixels");
    }
    out
}

fn shell_with_picture(name: &str) -> Shell {
    let folder = std::env::temp_dir().join(format!("pdftouch-ocr-test-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder");
    let file = folder.join("text.png");
    std::fs::write(&file, text_png()).expect("written");
    let mut shell = Shell::new();
    shell.set_clipboard(Box::new(MemoryClipboard::default()));
    shell.new_document(PageSize::A4).expect("a new document");
    shell.add_image_file(&file).expect("the picture is added");
    shell
}

#[test]
fn ocr_is_grey_until_exactly_one_image_is_selected_and_says_why() {
    let mut ctl = Controller::new(Store::in_memory());
    assert!(!ctl.enabled(Action::Ocr), "no document");
    let mut shell = shell_with_picture("grey");
    shell.select(&[]);
    let why = shell.ocr_problem().expect("nothing selected");
    assert!(why.contains("select an image"), "{why}");
    if shell.editable() {
        shell.select(&[0]);
        assert_eq!(shell.ocr_problem(), None, "the picture is an image");
    } else {
        eprintln!("pdfium.dll yok, bu denetim atlandi (vendor/pdfium.dll)");
    }
}

#[test]
fn ocr_writes_the_text_of_the_selected_image_as_one_undo_step() {
    let mut shell = shell_with_picture("undo");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    }
    shell.select(&[0]);
    let said = match shell.ocr_selected(true) {
        Ok(said) => said,
        Err(error) => {
            eprintln!("OCR atlandi: {error}");
            return;
        }
    };
    eprintln!("{said}");
    let content = {
        let open = shell.current_mut().expect("open");
        String::from_utf8_lossy(open.document.editor(0).expect("an editor").data()).into_owned()
    };
    assert!(content.contains(" 3 Tr"), "invisible text: {content}");
    let texts: Vec<String> = {
        let open = shell.current_mut().expect("open");
        open.document
            .editor(0)
            .expect("an editor")
            .objects()
            .iter()
            .filter_map(|object| object.text().map(|text| text.text.to_uppercase()))
            .collect()
    };
    eprintln!("OCR text objects: {texts:?}");
    assert!(texts.iter().any(|text| text.contains("HELLO")), "{texts:?}");
    shell.undo().expect("undone");
    assert_eq!(shell.facts().expect("a page").objects, 1, "one undo step");
}
