//! What happens to the window itself: files dropped on it, its size from one run to the
//! next, the screen's scale.

use std::path::{Path, PathBuf};

use iced::Size;
use pdftouch_ui::action::Action;
use pdftouch_ui::store::{Store, WindowState};

use super::TestWindow;
use crate::headless::Picture;
use crate::{Message, window_settings};

/// A folder of its own for a test, empty.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-window-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

fn png(path: &Path) {
    Picture {
        width: 40,
        height: 30,
        rgba: vec![128; 40 * 30 * 4],
    }
    .write_png(path)
    .expect("the picture is written");
}

/// A window with one new document in it.
fn with_document() -> TestWindow {
    let mut window = TestWindow::new(1100.0, 800.0);
    window.with(|ctl| ctl.new_blank());
    window
}

fn documents(window: &TestWindow) -> usize {
    window.app.ctl.shell.docs().len()
}

/// How many steps of the current document can be undone.
fn steps(window: &TestWindow) -> usize {
    let open = window.app.ctl.shell.current().expect("open");
    open.document.undo_depth()
}

#[test]
fn a_dropped_picture_lands_on_the_page_as_one_undo_step() {
    if !pdftouch_mcp::renderer_available() {
        return;
    }
    let file = folder("onto").join("a.png");
    png(&file);
    let mut window = with_document();
    window.send(Message::Perform(Action::EditMode));
    let before = steps(&window);
    window.send(Message::Dropped(file));
    assert_eq!(documents(&window), 1);
    assert_eq!(steps(&window), before + 1);
    assert_eq!(window.app.ctl.shell.selection().len(), 1);
}

#[test]
fn a_dropped_picture_opens_by_itself_when_the_page_is_only_being_read() {
    let file = folder("view").join("a.png");
    png(&file);
    let mut window = with_document();
    let before = steps(&window);
    window.send(Message::Dropped(file));
    assert_eq!(documents(&window), 2);
    window.app.ctl.shell.switch_to(0);
    assert_eq!(steps(&window), before);
}

#[test]
fn files_of_one_drop_are_taken_together() {
    if !pdftouch_mcp::renderer_available() {
        return;
    }
    let dir = folder("mixed");
    let (picture, pdf) = (dir.join("a.png"), dir.join("b.pdf"));
    png(&picture);
    let mut window = with_document();
    window.with(|ctl| {
        ctl.shell.save(Some(pdf.clone())).expect("saved");
        ctl.shell.close(0);
        ctl.new_blank();
    });
    window.send(Message::Perform(Action::EditMode));
    let before = steps(&window);
    // the PDF comes first, yet the picture goes onto the page that was shown
    let first = window.app.update(Message::Dropped(pdf));
    let second = window.app.update(Message::Dropped(picture));
    window.run(second);
    window.run(first);
    assert_eq!(documents(&window), 2);
    window.app.ctl.shell.switch_to(0);
    assert_eq!(steps(&window), before + 1);
}

#[test]
fn a_picture_dropped_with_nothing_open_opens_each_on_its_own() {
    let dir = folder("empty");
    let (first, second) = (dir.join("a.png"), dir.join("b.png"));
    png(&first);
    png(&second);
    let mut window = TestWindow::new(1100.0, 800.0);
    let one = window.app.update(Message::Dropped(first));
    let two = window.app.update(Message::Dropped(second));
    window.run(two);
    window.run(one);
    assert_eq!(documents(&window), 2);
}

fn stored(window: &TestWindow) -> Option<(f32, f32, bool)> {
    let saved = window.app.ctl.shell.store().window()?;
    Some((saved.width, saved.height, saved.maximized))
}

fn store_of(width: f32, height: f32, maximized: bool) -> Store {
    let mut store = Store::in_memory();
    store.put_window(WindowState {
        width,
        height,
        maximized,
    });
    store
}

#[test]
fn the_size_is_written_on_leaving_only_and_a_maximized_window_keeps_the_normal_one() {
    let mut window = TestWindow::new(900.0, 600.0);
    assert_eq!(stored(&window), None, "not on a resize");
    window.maximized = true;
    window.send(Message::Resized(Size::new(1920.0, 1040.0)));
    // a minimized window reports no size
    window.send(Message::Resized(Size::new(0.0, 0.0)));
    window.send(Message::CloseRequested);
    assert!(window.exited);
    assert_eq!(stored(&window), Some((900.0, 600.0, true)));
}

#[test]
fn exit_and_the_unsaved_question_remember_the_window_too() {
    let mut window = TestWindow::new(900.0, 600.0);
    window.send(Message::Perform(Action::Exit));
    assert!(window.exited);
    assert_eq!(stored(&window), Some((900.0, 600.0, false)));

    let mut window = with_document();
    window.send(Message::Resized(Size::new(800.0, 500.0)));
    window.send(Message::CloseRequested);
    assert!(!window.exited, "asks first");
    window.send(Message::Dialog(crate::dialog::DialogMessage::Unsaved(
        pdftouch_ui::controller::Answer::Discard,
    )));
    assert!(window.exited);
    assert_eq!(stored(&window), Some((800.0, 500.0, false)));
}

#[test]
fn a_remembered_window_opens_as_it_was_left_and_a_bad_one_as_the_first() {
    let window = TestWindow::over(store_of(900.0, 600.0, false), None);
    assert_eq!(window.app.window, Size::new(900.0, 600.0));
    let settings = window_settings(crate::saved_window(window.app.ctl.shell.store()));
    assert_eq!(settings.size, Size::new(900.0, 600.0));
    assert!(!settings.maximized);

    let bad = store_of(f32::NAN, 5.0, true);
    let settings = window_settings(crate::saved_window(&bad));
    assert_eq!(settings.size, Size::new(1100.0, 800.0));
    assert!(!settings.maximized);
}

#[test]
fn a_window_larger_than_the_screen_is_cut_to_it() {
    let screen = Some(Size::new(1280.0, 720.0));
    let window = TestWindow::over(store_of(1900.0, 1000.0, false), screen);
    assert_eq!(window.resized, [Size::new(1280.0, 720.0)]);
    assert!(!window.maximized);

    let mut window = TestWindow::over(store_of(1900.0, 1000.0, true), screen);
    assert_eq!(window.resized, [Size::new(1280.0, 720.0)]);
    assert!(window.maximized, "still maximized");
    window.send(Message::CloseRequested);
    assert_eq!(stored(&window), Some((1280.0, 720.0, true)));

    let window = TestWindow::over(store_of(900.0, 600.0, false), screen);
    assert!(window.resized.is_empty());
}

#[test]
fn the_screens_scale_sharpens_the_thumbnails() {
    if !pdftouch_mcp::renderer_available() {
        return;
    }
    let mut window = with_document();
    let (size, pixels) = window.app.panels.thumb(0).expect("drawn");
    window.send(Message::Rescaled(2.0));
    let (sharp_size, sharp) = window.app.panels.thumb(0).expect("drawn again");
    assert_eq!(sharp_size, size);
    assert!(sharp.0 >= pixels.0 * 2 - 1 && sharp.1 >= pixels.1 * 2 - 1);
}

#[test]
fn a_wrong_password_leaves_the_keyboard_in_the_box() {
    use iced::keyboard::{Modifiers as Keys, key::Named};
    let hex = include_str!("../../../pdftouch-ui/tests/locked.hex").trim();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex"))
        .collect();
    let path = std::env::temp_dir().join("pdftouch-iced-locked.pdf");
    std::fs::write(&path, bytes).expect("the file is written");
    let mut window = TestWindow::new(1000.0, 800.0);
    window.with(|ctl| ctl.open_files(vec![path]));
    for word in ["wrong", "again", "test"] {
        assert!(window.app.dialogs.open(), "asks before {word:?}");
        window.type_text(word);
        window.named(Named::Enter, Keys::empty());
    }
    assert!(!window.app.dialogs.open(), "the right password was typed");
    assert_eq!(window.app.ctl.shell.docs().len(), 1);
    // the page was fitted on opening, and the zoom box says so at once
    assert_eq!(window.app.snapshot.zoom, "Fit Page");
}

#[test]
fn a_long_message_leaves_the_boxes_of_the_status_bar_in_place() {
    let mut window = TestWindow::new(1000.0, 700.0);
    let pdf = std::env::temp_dir().join("pdftouch-iced-status.pdf");
    std::fs::write(&pdf, super::form::form_pdf()).expect("the file is written");
    window.with(|ctl| ctl.open_files(vec![pdf]));
    let mut boxes = |said: String| {
        window.with(|ctl| ctl.shell.say(said));
        let picture = window.picture();
        let row = picture.width as usize * 4;
        let bar = picture.rgba.len() / row - crate::status::HEIGHT as usize;
        // the page steps, the page box and the zoom list: the right 300 pixels
        picture.rgba[bar * row..]
            .chunks(row)
            .flat_map(|line| line[row - 300 * 4..].to_vec())
            .collect::<Vec<u8>>()
    };
    let short = boxes("Saved.".to_owned());
    let long = boxes(format!("Saved: C:/{}/saved.pdf", "folder".repeat(60)));
    assert!(short == long, "the boxes moved");
}

#[test]
fn a_fitted_page_stays_fitted_when_its_room_changes() {
    let pdf = std::env::temp_dir().join("pdftouch-iced-fit.pdf");
    std::fs::write(&pdf, super::form::form_pdf()).expect("the file is written");
    let mut window = TestWindow::new(1000.0, 700.0);
    window.with(|ctl| ctl.open_files(vec![pdf]));
    let seen = |window: &TestWindow| {
        let shell = &window.app.ctl.shell;
        (shell.zoom(), window.app.snapshot.zoom.clone())
    };
    let (viewing, _) = seen(&window);
    // Edit mode has a second row of buttons and the property list
    window.with(|ctl| ctl.shell.set_mode(pdftouch_ui::shell::Mode::Edit));
    let (editing, label) = seen(&window);
    assert!(editing < viewing, "{editing} is not less than {viewing}");
    assert_eq!(label, "Fit Page");
    window.send(Message::Resized(Size::new(1400.0, 1000.0)));
    let (larger, label) = seen(&window);
    assert!(larger > editing, "{larger} is not more than {editing}");
    assert_eq!(label, "Fit Page");
    // a zoom the person chose is left alone
    window.with(|ctl| ctl.zoom_percent(75));
    window.send(Message::Resized(Size::new(1000.0, 700.0)));
    assert_eq!(seen(&window), (0.75, "75%".to_owned()));
}
