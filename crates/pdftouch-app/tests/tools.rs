//! The adding tools without the window: what a click or a drag on the page becomes.
//!
//! Every file and every font is made here in code. `pdfium.dll` is not needed; what the
//! interpreter finds on the page is what is checked.

use std::path::PathBuf;

use pdftouch_app::shell::{Mode, NewText, Shell, TextStyle, Tool};
use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::Point;
use pdftouch_core::pagerange::PageSize;

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

use ttf::{Builder, ttf};

/// A folder of this test's own, under the system's temporary folder.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-b4-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

/// A shell with a new document and a font folder holding one font that has A, B and a space.
fn shell_with_font(name: &str) -> Shell {
    let folder = scratch(name);
    std::fs::write(folder.join("test.ttf"), ttf(&Builder::default())).expect("the font is written");
    let mut shell = Shell::new();
    shell.set_font_folder(&folder);
    shell.new_document(PageSize::A4).expect("a new document");
    shell
}

fn objects(shell: &mut Shell) -> usize {
    shell.facts().expect("a page").objects
}

fn text(shell: &mut Shell, string: &str, size: f64) -> NewText {
    let face = shell.default_face();
    NewText {
        text: string.to_owned(),
        style: TextStyle {
            face,
            size,
            color: Rgb::new(0.0, 0.0, 1.0),
        },
    }
}

#[test]
fn a_tool_in_hand_says_what_to_do_and_lets_go_when_used() {
    let mut shell = shell_with_font("tool");
    assert_eq!(shell.tool(), Tool::Select);
    shell.set_tool(Tool::Line);
    assert_eq!(shell.tool(), Tool::Line);
    assert_eq!(shell.status(), "Drag to draw a line.");

    shell
        .add_line(Point::new(10.0, 10.0), Point::new(100.0, 10.0))
        .expect("a line");
    assert_eq!(shell.tool(), Tool::Select, "the tool is used up");
    shell.set_tool(Tool::Rectangle);
    shell.set_tool(Tool::Select);
    assert_eq!(shell.status(), "Select tool.");
}

#[test]
fn a_line_and_a_rectangle_are_one_object_and_one_undo_step_each() {
    let mut shell = shell_with_font("shapes");
    assert_eq!(objects(&mut shell), 0);

    let said = shell
        .add_line(Point::new(10.0, 10.0), Point::new(200.0, 10.0))
        .expect("a line");
    assert!(said.contains("Line added"), "{said}");
    assert_eq!(objects(&mut shell), 1);
    shell
        .add_rectangle(Point::new(50.0, 50.0), Point::new(150.0, 120.0))
        .expect("a rectangle");
    assert_eq!(objects(&mut shell), 2);
    assert!(shell.current().expect("open").document.dirty());

    shell.undo().expect("undone");
    assert_eq!(objects(&mut shell), 1);
    shell.undo().expect("undone");
    assert_eq!(objects(&mut shell), 0);
    shell.redo().expect("redone");
    shell.redo().expect("redone");
    assert_eq!(objects(&mut shell), 2);
}

#[test]
fn a_line_of_no_length_and_an_empty_rectangle_are_refused() {
    let mut shell = shell_with_font("empty");
    let point = Point::new(30.0, 30.0);
    assert!(shell.add_line(point, point).is_err());
    assert!(shell.add_rectangle(point, point).is_err());
    assert_eq!(
        objects(&mut shell),
        0,
        "a refused tool leaves the page alone"
    );
    assert!(
        !shell.current().expect("open").document.can_undo(),
        "and leaves no undo step"
    );
}

#[test]
fn text_is_set_in_an_embedded_font_with_its_top_left_corner_where_clicked() {
    let mut shell = shell_with_font("text");
    let faces = shell.font_faces().to_vec();
    assert_eq!(faces.len(), 1, "{faces:?}");

    let new = text(&mut shell, "AB\nBA", 20.0);
    shell.set_tool(Tool::Text);
    shell.want_text(Point::new(100.0, 700.0));
    assert_eq!(shell.text_wanted(), Some(Point::new(100.0, 700.0)));
    let said = shell
        .add_text(Point::new(100.0, 700.0), &new)
        .expect("text");
    assert!(said.contains("Text added"), "{said}");
    assert_eq!(shell.text_wanted(), None, "the request is answered");
    assert_eq!(shell.tool(), Tool::Select);
    assert_eq!(objects(&mut shell), 2, "one object for each line");
    assert_eq!(
        shell.text_style().size,
        20.0,
        "the next dialog starts from what was used"
    );

    shell.undo().expect("undone");
    assert_eq!(objects(&mut shell), 0);
}

#[test]
fn a_letter_the_font_lacks_is_found_before_it_is_inserted() {
    let mut shell = shell_with_font("glyphs");
    let face = shell.default_face().expect("the font is listed");
    assert_eq!(
        shell.missing_chars(&face, "AB A\nB").expect("readable"),
        Vec::<char>::new()
    );
    assert_eq!(
        shell.missing_chars(&face, "ZAQ").expect("readable"),
        vec!['Q', 'Z']
    );

    let new = text(&mut shell, "Q", 12.0);
    let error = shell
        .add_text(Point::new(10.0, 10.0), &new)
        .expect_err("no glyph");
    assert!(error.contains('Q'), "{error}");
    assert_eq!(objects(&mut shell), 0);
}

#[test]
fn text_with_no_font_or_no_letters_is_refused() {
    let mut shell = shell_with_font("nothing");
    let mut new = text(&mut shell, "A", 12.0);
    new.style.face = None;
    assert!(shell.add_text(Point::new(10.0, 10.0), &new).is_err());

    let blank = text(&mut shell, "  ", 12.0);
    assert!(shell.add_text(Point::new(10.0, 10.0), &blank).is_err());
    assert_eq!(objects(&mut shell), 0);
}

#[test]
fn a_font_file_that_is_not_a_font_is_refused() {
    let folder = scratch("notafont");
    let path = folder.join("notes.ttf");
    std::fs::write(&path, b"this is not a font").expect("written");
    let mut shell = Shell::new();
    shell.set_font_folder(&folder);
    assert!(shell.font_faces().is_empty());
    assert!(shell.add_font_file(&path).is_err());

    let good = folder.join("good.ttf");
    std::fs::write(&good, ttf(&Builder::default())).expect("written");
    assert_eq!(shell.add_font_file(&good).expect("a font"), 1);
    assert_eq!(shell.font_faces().len(), 1);
    assert_eq!(
        shell.add_font_file(&good).expect("again"),
        1,
        "the same font is not listed twice"
    );
    assert_eq!(shell.font_faces().len(), 1);
}

#[test]
fn ctrl_f_starts_from_the_one_selected_line_of_text_in_edit_mode() {
    let mut shell = shell_with_font("seed");
    let new = text(&mut shell, "AB BA", 20.0);
    shell
        .add_text(Point::new(100.0, 700.0), &new)
        .expect("text");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    }
    shell.set_mode(Mode::View);
    shell.select(&[0]);
    assert_eq!(shell.find_seed(), None, "View mode seeds nothing");
    shell.set_mode(Mode::Edit);
    shell.select(&[0]);
    assert_eq!(shell.find_seed().as_deref(), Some("AB BA"));
    shell.select(&[]);
    assert_eq!(shell.find_seed(), None, "nothing selected");
}
