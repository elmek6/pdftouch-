//! Cut, copy and paste without the window and without the real clipboard: the shell is
//! given a clipboard that lives in memory, and two shells can share one, which is two
//! programs pasting each other's copies.
//!
//! An object can only be selected on a page the renderer has drawn, so these need
//! `pdfium.dll`; without it they say so and pass.

use std::cell::RefCell;
use std::rc::Rc;

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::Point;
use pdftouch_core::pagerange::PageSize;
use pdftouch_ui::shell::{NewText, Pasted, Shell, TextStyle};
use pdftouch_ui::sysclip::{ClipImage, MemoryClipboard, SystemClipboard};

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

use ttf::{Builder, ttf};

/// One in-memory clipboard that several shells can hold.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<MemoryClipboard>>);

impl SystemClipboard for Shared {
    fn put_objects(
        &mut self,
        objects: &[u8],
        token: &str,
        text: Option<&str>,
        picture: Option<&[u8]>,
    ) -> Result<(), String> {
        self.0
            .borrow_mut()
            .put_objects(objects, token, text, picture)
    }
    fn put_picture(&mut self, dib: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().put_picture(dib)
    }
    fn put_text(&mut self, text: &str) -> Result<(), String> {
        self.0.borrow_mut().put_text(text)
    }
    fn objects(&mut self) -> Option<(Vec<u8>, String)> {
        self.0.borrow_mut().objects()
    }
    fn text(&mut self) -> Option<String> {
        self.0.borrow_mut().text()
    }
    fn image(&mut self) -> Option<ClipImage> {
        self.0.borrow_mut().image()
    }
    fn has_image(&mut self) -> bool {
        self.0.borrow_mut().has_image()
    }
    fn can_paste(&mut self) -> bool {
        self.0.borrow_mut().can_paste()
    }
}

/// A new document with a blue square (0), a red rectangle (1) and the text "AB" (2), on a
/// clipboard of its own. `None` without the renderer.
fn staged(name: &str, clipboard: &Shared) -> Option<Shell> {
    let folder = std::env::temp_dir().join(format!("pdftouch-b7-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    std::fs::write(folder.join("test.ttf"), ttf(&Builder::default())).expect("the font");
    let mut shell = Shell::new();
    shell.set_clipboard(Box::new(clipboard.clone()));
    shell.set_font_folder(&folder);
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| {
            editor.append(b"0 0 1 rg 100 100 50 50 re f 1 0 0 rg 300 300 80 40 re f")
        })
        .expect("the rectangles are drawn");
    let face = shell.default_face();
    let new = NewText {
        text: "AB".to_owned(),
        style: TextStyle {
            face,
            size: 20.0,
            color: Rgb::new(0.0, 1.0, 0.0),
        },
    };
    shell
        .add_text(Point::new(100.0, 600.0), &new)
        .expect("the text is added");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return None;
    }
    Some(shell)
}

fn count(shell: &mut Shell) -> usize {
    shell.facts().expect("a page").objects
}

#[test]
fn copying_needs_a_selection_and_pasting_needs_something_on_the_clipboard() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("empty", &clipboard) else {
        return;
    };
    shell.deselect();
    assert!(shell.copy().is_err(), "nothing is selected");
    assert!(shell.cut().is_err());
    assert!(!shell.can_paste());
    assert!(shell.paste().is_err(), "an empty clipboard");
}

#[test]
fn a_copy_pastes_back_onto_its_own_page_stepping_aside_each_time() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("same", &clipboard) else {
        return;
    };
    shell.select(&[0]);
    let said = shell.copy().expect("copied");
    assert!(said.contains("copied"), "{said}");
    assert!(shell.can_paste());
    let blue = shell.layout().expect("a page").bounds[0];

    let first = shell.paste().expect("pasted");
    assert!(matches!(first, Pasted::Objects(_)), "{first:?}");
    assert_eq!(count(&mut shell), 4);
    let pasted = *shell
        .layout()
        .expect("a page")
        .bounds
        .last()
        .expect("the copy");
    assert!(
        (pasted[0] - blue[0] - 10.0).abs() < 0.5,
        "10 points right: {pasted:?}"
    );
    assert!(
        (pasted[1] - blue[1] + 10.0).abs() < 0.5,
        "and 10 down: {pasted:?}"
    );
    assert_eq!(shell.selection(), &[3], "the copy is selected");

    shell.paste().expect("pasted again");
    let second = *shell
        .layout()
        .expect("a page")
        .bounds
        .last()
        .expect("the copy");
    assert!((second[0] - blue[0] - 20.0).abs() < 0.5, "{second:?}");

    shell.undo().expect("undone");
    shell.undo().expect("undone");
    assert_eq!(count(&mut shell), 3, "each paste is one undo step");
}

#[test]
fn several_objects_are_one_clip_and_cut_takes_them_off_the_page() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("cut", &clipboard) else {
        return;
    };
    shell.select(&[0, 1]);
    let said = shell.cut().expect("cut");
    assert!(said.contains("2 objects cut"), "{said}");
    assert_eq!(count(&mut shell), 1);

    shell.paste().expect("pasted");
    assert_eq!(count(&mut shell), 3);
    assert_eq!(shell.selection().len(), 2, "both come back, both selected");
}

#[test]
fn text_objects_also_put_their_words_on_the_clipboard() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("words", &clipboard) else {
        return;
    };
    shell.select(&[0]);
    shell.copy().expect("copied");
    assert_eq!(clipboard.0.borrow().text, None, "a square has no words");

    shell.select(&[2]);
    shell.copy().expect("copied");
    assert_eq!(clipboard.0.borrow().text.as_deref(), Some("AB"));
}

#[test]
fn another_program_pastes_what_this_one_copied_after_it_is_gone() {
    let clipboard = Shared::default();
    let Some(mut first) = staged("first", &clipboard) else {
        return;
    };
    first.select(&[1]);
    first.copy().expect("copied");
    first.close_all();
    drop(first);

    // a second program run: its own workspace and its own documents
    let Some(mut second) = staged("second", &clipboard) else {
        return;
    };
    // staging added text but copied nothing: the clipboard still holds the red rectangle
    assert!(second.can_paste());
    let before = count(&mut second);
    second.paste().expect("pasted");
    assert_eq!(count(&mut second), before + 1);
    let red = *second
        .layout()
        .expect("a page")
        .bounds
        .last()
        .expect("the copy");
    assert!(
        (red[0] - 300.0).abs() < 0.5 && (red[2] - 380.0).abs() < 0.5,
        "{red:?}"
    );
    assert_eq!(
        red[1].round(),
        300.0,
        "nothing steps aside: the page it came from is not this one"
    );
}

#[test]
fn text_alone_is_handed_to_the_window_and_junk_is_not_pasted() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("text", &clipboard) else {
        return;
    };
    clipboard.0.borrow_mut().text = Some("hello".to_owned());
    assert_eq!(shell.paste(), Ok(Pasted::Text("hello".to_owned())));
    assert_eq!(
        count(&mut shell),
        3,
        "the window decides what becomes of the text"
    );

    clipboard.0.borrow_mut().objects = Some((b"%PDF-1.7 junk".to_vec(), "x-1".to_owned()));
    assert_eq!(
        shell.paste(),
        Ok(Pasted::Text("hello".to_owned())),
        "bytes that are no clip give way to the text"
    );
    clipboard.0.borrow_mut().text = None;
    assert!(shell.paste().is_err());
    assert_eq!(count(&mut shell), 3);
}

/// Needs the real Windows clipboard and replaces what is on it for a moment, so it only runs
/// when asked for: `cargo test -p pdftouch-ui --test clipboard -- --ignored`.
#[test]
#[ignore = "replaces the contents of the real clipboard"]
fn the_windows_clipboard_carries_objects_a_token_and_text() {
    use pdftouch_ui::sysclip::WindowsClipboard;
    let mut real = WindowsClipboard::new();
    let before = real.text();

    real.put_objects(b"%PDF-1.7 objects", "42-1", Some("two\nlines"), None)
        .expect("the clipboard is free");
    assert!(real.can_paste());
    assert_eq!(
        real.objects(),
        Some((b"%PDF-1.7 objects".to_vec(), "42-1".to_owned()))
    );
    assert_eq!(real.text().as_deref(), Some("two\nlines"));

    real.put_objects(b"only objects", "42-2", None, None)
        .expect("the clipboard is free");
    assert_eq!(real.text(), None, "a new copy replaces the old text");
    assert_eq!(
        real.objects().map(|(_, token)| token).as_deref(),
        Some("42-2")
    );

    // put back what was there (text only; anything else cannot be restored)
    let _ = clipboard_win::set_clipboard_string(before.as_deref().unwrap_or(""));
}

/// A PNG of `width` by `height` pixels, all one colour (red).
fn red_png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("the header");
        let pixels: Vec<u8> = (0..width * height).flat_map(|_| [255u8, 0, 0]).collect();
        writer.write_image_data(&pixels).expect("the pixels");
    }
    out
}

#[test]
fn a_packed_bitmap_has_a_header_bottom_up_rows_padded_to_four_bytes_and_bgr_pixels() {
    use pdftouch_ui::sysclip::{dib_of_rgb, flatten_over_white};

    // 1 wide, 2 high: top row red, bottom row green
    let dib = dib_of_rgb(1, 2, &[255, 0, 0, 0, 255, 0]).expect("a bitmap");
    assert_eq!(&dib[0..4], &40u32.to_le_bytes());
    assert_eq!(&dib[4..8], &1i32.to_le_bytes());
    assert_eq!(&dib[8..12], &2i32.to_le_bytes());
    assert_eq!(&dib[14..16], &24u16.to_le_bytes());
    assert_eq!(&dib[20..24], &8u32.to_le_bytes(), "two rows of 4 bytes");
    assert_eq!(
        &dib[40..44],
        &[0, 255, 0, 0],
        "the bottom row first, B G R and a pad"
    );
    assert_eq!(&dib[44..48], &[0, 0, 255, 0]);
    assert_eq!(dib.len(), 48);

    assert!(
        dib_of_rgb(2, 2, &[0; 11]).is_none(),
        "the data is too short"
    );
    assert!(dib_of_rgb(0, 2, &[]).is_none());

    // transparency is laid over white
    assert_eq!(
        flatten_over_white(&[10, 20, 30, 255, 0, 0, 0, 0]),
        [10, 20, 30, 255, 255, 255]
    );
}

#[test]
fn a_copied_image_object_also_goes_to_the_clipboard_as_its_own_pixels() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("pixels", &clipboard) else {
        return;
    };
    let file = std::env::temp_dir()
        .join("pdftouch-b7-pixels")
        .join("red.png");
    std::fs::write(&file, red_png(3, 2)).expect("the picture");
    shell.add_image_file(&file).expect("added and selected");
    shell.copy().expect("copied");
    let Some(ClipImage::Dib(dib)) = clipboard.0.borrow().image.clone() else {
        panic!("the pixels are on the clipboard");
    };
    assert_eq!(&dib[4..8], &3i32.to_le_bytes());
    assert_eq!(&dib[8..12], &2i32.to_le_bytes());
    assert_eq!(&dib[40..43], &[0, 0, 255], "red, as B G R");

    // a rectangle has no pixels worth sending
    shell.select(&[0]);
    shell.copy().expect("copied");
    assert!(clipboard.0.borrow().image.is_none());
}

#[test]
fn a_picture_document_without_a_selection_copies_the_whole_picture() {
    let clipboard = Shared::default();
    let Some(mut shell) = staged("whole", &clipboard) else {
        return;
    };
    let file = std::env::temp_dir()
        .join("pdftouch-b7-whole")
        .join("red.png");
    std::fs::write(&file, red_png(40, 20)).expect("the picture");
    shell.open_image(&file).expect("opened");
    shell.deselect();
    let said = shell.copy().expect("the whole picture");
    assert!(said.contains("40 × 20"), "{said}");
    let Some(ClipImage::Dib(dib)) = clipboard.0.borrow().image.clone() else {
        panic!("the picture is on the clipboard");
    };
    assert_eq!(&dib[4..8], &40i32.to_le_bytes());
    assert_eq!(&dib[8..12], &20i32.to_le_bytes());
}
