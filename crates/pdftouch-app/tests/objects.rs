//! Changing the selected objects without the window: delete, stacking order, colours and
//! the Edit Object window's changes.
//!
//! An object can only be selected on a page the renderer has drawn, so these need
//! `pdfium.dll`; without it they say so and pass.

use std::path::PathBuf;

use pdftouch_app::colour::{describe, parse_color};
use pdftouch_app::shell::{NewText, ObjectEdit, Shell, TextStyle};
use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::Point;
use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::PageSize;

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

use ttf::{Builder, ttf};

/// A new document with a blue square (0), a red rectangle (1) and the text "AB" (2).
/// `None` without the renderer.
fn staged(name: &str) -> Option<Shell> {
    let folder: PathBuf = std::env::temp_dir().join(format!("pdftouch-b4-objects-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    std::fs::write(folder.join("test.ttf"), ttf(&Builder::default())).expect("the font");
    let mut shell = Shell::new();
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

fn content(shell: &mut Shell) -> String {
    let open = shell.current_mut().expect("open");
    let editor = open.document.editor(0).expect("an editor");
    String::from_utf8_lossy(editor.data()).into_owned()
}

#[test]
fn deleting_the_selection_is_one_undo_step() {
    let Some(mut shell) = staged("delete") else {
        return;
    };
    assert_eq!(count(&mut shell), 3);
    shell.select(&[0, 1]);
    let said = shell.delete_selection().expect("deleted");
    assert!(said.contains("2 objects"), "{said}");
    assert_eq!(count(&mut shell), 1);
    assert!(shell.selection().is_empty());

    shell.undo().expect("undone");
    assert_eq!(count(&mut shell), 3, "both come back with one undo");
    assert!(shell.delete_selection().is_err(), "nothing is selected now");
}

#[test]
fn moving_an_object_to_the_front_or_back_changes_the_drawing_order_only() {
    let Some(mut shell) = staged("order") else {
        return;
    };
    let blue = shell.layout().expect("a page").bounds[0];

    shell.select(&[0]);
    shell.set_order(true).expect("to the front");
    let bounds = shell.layout().expect("a page").bounds;
    assert_eq!(bounds.len(), 3);
    assert_eq!(bounds[2], blue, "the blue square is drawn last");
    assert_eq!(shell.selection(), &[2], "and stays selected");

    shell.set_order(false).expect("to the back");
    assert_eq!(shell.layout().expect("a page").bounds[0], blue);
    assert_eq!(shell.selection(), &[0]);

    // several at once: they go together and keep their order among themselves
    let order = shell.layout().expect("a page").bounds;
    shell.select(&[0, 1]);
    shell.set_order(true).expect("both to the front");
    let after = shell.layout().expect("a page").bounds;
    assert_eq!(&after[1..], &order[..2]);
    assert_eq!(shell.selection(), &[1, 2]);
    shell.set_order(false).expect("both to the back");
    assert_eq!(&shell.layout().expect("a page").bounds[..2], &order[..2]);
    assert_eq!(shell.selection(), &[0, 1]);

    shell.deselect();
    assert!(shell.set_order(true).is_err(), "nothing selected");
}

#[test]
fn colours_are_set_on_every_selected_object_in_one_step() {
    let Some(mut shell) = staged("colours") else {
        return;
    };
    shell.select(&[0, 1]);
    shell
        .set_color(true, Rgb::new(1.0, 1.0, 0.0))
        .expect("fill set");
    let after = content(&mut shell);
    assert_eq!(after.matches("1 1 0 rg").count(), 2, "{after}");

    shell.select(&[0]);
    let info = shell.object_info().expect("one object");
    assert_eq!(info.fill, Some(Rgb::new(1.0, 1.0, 0.0)));

    shell
        .set_color(false, Rgb::new(0.0, 0.0, 0.0))
        .expect("stroke set");
    shell.undo().expect("undone");
    shell.undo().expect("undone");
    assert!(
        !content(&mut shell).contains("1 1 0 rg"),
        "two steps took both back"
    );
}

#[test]
fn the_edit_window_knows_what_each_kind_of_object_can_change() {
    let Some(mut shell) = staged("info") else {
        return;
    };
    shell.select(&[0]);
    let square = shell.object_info().expect("one object");
    assert_eq!(square.kind, Kind::Path);
    assert_eq!(square.fill, Some(Rgb::new(0.0, 0.0, 1.0)));
    assert_eq!(square.text, None);
    assert_eq!(square.font_size, None);
    assert!(square.line_width.is_some());
    assert!((square.opacity - 1.0).abs() < 1e-9);

    shell.select(&[2]);
    let text = shell.object_info().expect("one object");
    assert_eq!(text.kind, Kind::Text);
    assert_eq!(text.text.as_deref(), Some("AB"));
    assert_eq!(text.font_size, Some(20.0));
    assert_eq!(text.fill, Some(Rgb::new(0.0, 1.0, 0.0)));

    shell.select(&[0, 1]);
    assert_eq!(shell.object_info(), None, "two objects are not one");
    shell.deselect();
    assert_eq!(shell.object_info(), None);
    shell.want_object_edit();
    assert!(!shell.object_edit_wanted(), "nothing selected: no window");
}

#[test]
fn editing_a_text_changes_its_words_size_colour_and_opacity_in_one_undo_step() {
    let Some(mut shell) = staged("text") else {
        return;
    };
    shell.select(&[2]);
    let steps_before = count(&mut shell);
    let edit = ObjectEdit {
        text: Some("BA".to_owned()),
        font_size: Some(30.0),
        fill: Some(Rgb::new(1.0, 0.0, 0.0)),
        opacity: Some(0.5),
        ..ObjectEdit::default()
    };
    let said = shell.edit_object(&edit).expect("edited");
    assert!(said.contains("changed"), "{said}");
    assert_eq!(count(&mut shell), steps_before);

    let info = shell.object_info().expect("still selected");
    assert_eq!(info.text.as_deref(), Some("BA"));
    assert_eq!(info.font_size, Some(30.0));
    assert_eq!(info.fill, Some(Rgb::new(1.0, 0.0, 0.0)));
    assert!((info.opacity - 0.5).abs() < 1e-9, "{}", info.opacity);

    shell.undo().expect("undone");
    let info = shell.object_info();
    assert_eq!(info, None, "an undo drops the selection");
    shell.select(&[2]);
    let info = shell.object_info().expect("selected again");
    assert_eq!(
        info.text.as_deref(),
        Some("AB"),
        "all of it came back at once"
    );
    assert_eq!(info.font_size, Some(20.0));
    assert!((info.opacity - 1.0).abs() < 1e-9);
}

#[test]
fn editing_a_path_changes_its_colours_width_and_opacity() {
    let Some(mut shell) = staged("path") else {
        return;
    };
    shell.select(&[1]);
    shell
        .edit_object(&ObjectEdit {
            stroke: Some(Rgb::new(0.0, 0.0, 1.0)),
            line_width: Some(4.0),
            opacity: Some(0.25),
            ..ObjectEdit::default()
        })
        .expect("edited");
    let info = shell.object_info().expect("selected");
    assert_eq!(info.line_width, Some(4.0));
    assert!((info.opacity - 0.25).abs() < 1e-9);
    assert_eq!(
        shell
            .edit_object(&ObjectEdit::default())
            .expect("no change"),
        "Nothing changed."
    );
}

#[test]
fn an_edit_that_fails_leaves_the_page_as_it_was() {
    let Some(mut shell) = staged("fails") else {
        return;
    };
    shell.select(&[2]);
    let before = content(&mut shell);
    let result = shell.edit_object(&ObjectEdit {
        text: Some("AQB".to_owned()),
        font_size: Some(40.0),
        ..ObjectEdit::default()
    });
    assert!(result.is_err(), "the font has no Q");
    assert_eq!(content(&mut shell), before);
}

#[test]
fn a_colour_instruction_is_read_the_way_the_python_original_reads_it() {
    let rgb = |text: &str| parse_color(text.as_bytes());
    assert_eq!(rgb("1 0 0 rg"), Some(Rgb::new(1.0, 0.0, 0.0)));
    assert_eq!(rgb("0.5 g"), Some(Rgb::new(0.5, 0.5, 0.5)));
    assert_eq!(rgb("0 1 0 RG"), Some(Rgb::new(0.0, 1.0, 0.0)));
    assert_eq!(rgb("0 0 0 1 k"), Some(Rgb::new(0.0, 0.0, 0.0)));
    assert_eq!(rgb("0 0 0 0 k"), Some(Rgb::new(1.0, 1.0, 1.0)));
    assert_eq!(rgb("0.2 sc"), Some(Rgb::new(0.2, 0.2, 0.2)));
    assert_eq!(rgb("1 0 0.5 scn"), Some(Rgb::new(1.0, 0.0, 0.5)));
    assert_eq!(rgb("/CS0 cs 1 0 0 sc"), Some(Rgb::new(1.0, 0.0, 0.0)));
    assert_eq!(rgb("/P1 scn"), None, "a pattern has no RGB");
    assert_eq!(rgb("1 2 scn"), None);
    assert_eq!(rgb(""), None);
    assert_eq!(parse_color(&[0xff, 0xfe]), None, "not even text");
    assert_eq!(describe(Rgb::new(1.0, 0.5, 2.0)), "R:255  G:128  B:255");
}
