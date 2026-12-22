//! The window's state without the window: what is open, where we are, what changed.
//!
//! Every file these tests use is made here in code; nothing is read from disk but what a
//! test has just written itself. `pdfium.dll` is not needed: without it the renderer is
//! blind, and the page facts then come from the page dictionary.

use std::path::PathBuf;

use pdftouch_core::pagerange::PageSize;
use pdftouch_ui::gesture::{PageEvent, PageFrame, PageInput, Pointer};
use pdftouch_ui::shell::Shell;
use pdftouch_ui::view::Point;

/// A folder of this test's own, under the system's temporary folder.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-b1-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

/// A shell with one saved document of `pages` pages, and where it was saved.
fn saved(name: &str, pages: usize) -> (Shell, PathBuf) {
    let path = scratch(name).join("document.pdf");
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    for _ in 1..pages {
        shell.insert_page().expect("a page is inserted");
    }
    shell.save(Some(path.clone())).expect("it saves");
    (shell, path)
}

#[test]
fn a_new_document_is_one_unsaved_a4_page() {
    let mut shell = Shell::new();
    assert!(shell.current().is_none());
    assert_eq!(shell.title(), "PDF Touch+");

    shell.new_document(PageSize::A4).expect("a new document");
    let open = shell.current().expect("it is shown");
    assert_eq!(open.document.page_count(), 1);
    assert!(open.document.dirty(), "a new document was never saved");
    assert_eq!(open.label(), "Untitled.pdf *");
    assert_eq!(shell.title(), "PDF Touch+ - [Untitled.pdf *]");

    let facts = shell.facts().expect("the page is there");
    assert_eq!(facts.count, 1);
    assert_eq!(facts.index, 0);
    assert_eq!(facts.rotation, 0);
    assert!((facts.size.0 - 595.28).abs() < 0.01, "{:?}", facts.size);
    assert!((facts.size.1 - 841.89).abs() < 0.01, "{:?}", facts.size);
}

#[test]
fn the_page_number_stays_inside_the_document() {
    let (mut shell, _) = saved("pages", 3);
    assert_eq!(shell.page_count(), 3);

    shell.go_page(2);
    assert_eq!(shell.current().expect("open").page, 2);
    shell.go_page(99);
    assert_eq!(
        shell.current().expect("open").page,
        2,
        "clamped to the last"
    );
    shell.step_page(1);
    assert_eq!(shell.current().expect("open").page, 2);
    shell.step_page(-5);
    assert_eq!(
        shell.current().expect("open").page,
        0,
        "clamped to the first"
    );
}

#[test]
fn opening_the_same_file_twice_shows_the_one_that_is_open() {
    let (mut shell, path) = saved("twice", 2);
    shell.close_all();
    assert!(shell.docs().is_empty());

    shell.open_path(&path).expect("it opens");
    shell.new_document(PageSize::A5).expect("a second document");
    assert_eq!(shell.docs().len(), 2);
    assert_eq!(shell.current_index(), Some(1));

    let said = shell.open_path(&path).expect("it is found");
    assert!(said.contains("already open"), "{said}");
    assert_eq!(shell.docs().len(), 2, "no second copy");
    assert_eq!(shell.current_index(), Some(0), "the open one is shown");
}

#[test]
fn closing_moves_on_to_a_document_that_is_still_open() {
    let mut shell = Shell::new();
    for _ in 0..3 {
        shell.new_document(PageSize::A4).expect("a new document");
    }
    assert_eq!(shell.current_index(), Some(2));

    shell.close(2);
    assert_eq!(shell.current_index(), Some(1), "the one before it");
    shell.close(0);
    assert_eq!(shell.docs().len(), 1);
    assert_eq!(shell.current_index(), Some(0));
    shell.close_current();
    assert!(shell.current().is_none());
    assert_eq!(shell.title(), "PDF Touch+");
}

#[test]
fn a_page_operation_can_be_taken_back() {
    let (mut shell, _) = saved("undo", 1);
    assert_eq!(shell.page_count(), 1);
    assert!(!shell.current().expect("open").document.dirty());

    shell.duplicate_page().expect("the page is duplicated");
    assert_eq!(shell.page_count(), 2);
    assert_eq!(shell.current().expect("open").page, 1);
    assert!(shell.current().expect("open").document.dirty());

    shell.rotate_page(90).expect("it turns");
    assert_eq!(
        shell
            .current()
            .expect("open")
            .document
            .file()
            .page_rotation(1)
            .expect("a rotation"),
        90
    );

    shell.undo().expect("the turn is taken back");
    assert_eq!(
        shell
            .current()
            .expect("open")
            .document
            .file()
            .page_rotation(1)
            .expect("a rotation"),
        0
    );
    shell.undo().expect("the copy is taken back");
    assert_eq!(shell.page_count(), 1);

    shell.redo().expect("the copy comes back");
    assert_eq!(shell.page_count(), 2);
}

#[test]
fn the_last_page_cannot_be_deleted() {
    let (mut shell, _) = saved("last-page", 1);
    let trouble = shell.delete_page().expect_err("one page has to stay");
    assert!(trouble.to_lowercase().contains("page"), "{trouble}");
    assert_eq!(shell.page_count(), 1);
}

#[test]
fn inserting_a_page_keeps_the_size_of_the_one_it_follows() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A5).expect("a new document");
    shell.insert_page().expect("a page is inserted");
    assert_eq!(shell.page_count(), 2);
    assert_eq!(shell.current().expect("open").page, 1, "on the new page");

    let facts = shell.facts().expect("the page is there");
    let (width, height) = PageSize::A5.size();
    assert!((facts.size.0 - width).abs() < 0.01, "{:?}", facts.size);
    assert!((facts.size.1 - height).abs() < 0.01, "{:?}", facts.size);
}

#[test]
fn save_and_open_again_give_the_same_document_back() {
    let (mut shell, path) = saved("round-trip", 2);
    shell.insert_page().expect("a third page");
    shell.save(None).expect("it saves back to its own file");
    assert!(!shell.current().expect("open").document.dirty());

    let streams = content_streams(&mut shell);
    shell.close_all();
    shell.open_path(&path).expect("it opens again");
    assert_eq!(shell.page_count(), 3);
    assert_eq!(
        content_streams(&mut shell),
        streams,
        "the content streams come back byte for byte (eighth deviation: not the file)"
    );
}

#[test]
fn nothing_is_done_while_nothing_is_open() {
    let mut shell = Shell::new();
    for trouble in [
        shell.insert_page(),
        shell.delete_page(),
        shell.duplicate_page(),
        shell.rotate_page(90),
        shell.undo(),
        shell.redo(),
        shell.save(None),
    ] {
        assert_eq!(
            trouble.expect_err("nothing is open"),
            "No document is open."
        );
    }
    assert!(shell.facts().is_none());
}

/// Every page's content stream, which is what a save has to carry over unchanged.
fn content_streams(shell: &mut Shell) -> Vec<Vec<u8>> {
    let open = shell.current().expect("a document is open");
    (0..open.document.page_count())
        .map(|page| {
            open.document
                .file()
                .editor(page)
                .expect("the page can be read")
                .original()
                .to_vec()
        })
        .collect()
}

// ---------------------------------------------------------------------- the page view

/// A shell whose one page holds two rectangles, or `None` when `pdfium.dll` is missing
/// (without the renderer no object can be selected, so there is nothing to test).
fn with_two_rectangles() -> Option<Shell> {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    let open = shell.current_mut().expect("it is shown");
    open.document
        .edit(0, |editor| {
            editor.append(b"0 0 1 rg 100 100 50 50 re f 1 0 0 rg 300 300 80 40 re f")
        })
        .expect("the rectangles are drawn");
    shell.editable().then_some(shell)
}

#[test]
fn zoom_is_kept_per_document_and_inside_its_range() {
    let (mut shell, _) = saved("zoom", 1);
    assert_eq!(shell.zoom(), 1.0);
    shell.set_zoom(2.0);
    assert_eq!(shell.zoom(), 2.0);
    shell.set_zoom(1000.0);
    assert_eq!(shell.zoom(), pdftouch_ui::view::ZOOM_MAX);

    shell.new_document(PageSize::A4).expect("a second document");
    assert_eq!(shell.zoom(), 1.0, "a new document starts at its own size");
    shell.switch_to(0);
    assert_eq!(shell.zoom(), pdftouch_ui::view::ZOOM_MAX);
}

#[test]
fn a_blind_page_has_nothing_to_select() {
    // without the renderer nothing is editable, whatever is asked
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    if shell.editable() {
        return; // pdfium.dll is there: the next tests cover this
    }
    shell.select(&[0, 1]);
    assert!(shell.selection().is_empty());
    shell.select_all();
    assert!(shell.selection().is_empty());
}

#[test]
fn the_selection_is_sorted_and_only_holds_objects_that_exist() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    shell.select(&[1, 0, 1, 7]);
    assert_eq!(shell.selection(), &[0, 1]);
    shell.deselect();
    assert!(shell.selection().is_empty());
    shell.select_all();
    assert_eq!(shell.selection(), &[0, 1]);
}

#[test]
fn a_switched_off_kind_leaves_the_selection_and_cannot_come_back_in() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    shell.select_all();
    shell.toggle_kind(pdftouch_core::kinds::Kind::Path);
    assert!(shell.selection().is_empty(), "both are paths");
    shell.select_all();
    assert!(shell.selection().is_empty());
    shell.show_all_kinds();
    shell.select_all();
    assert_eq!(shell.selection().len(), 2);
}

#[test]
fn tab_walks_through_the_objects_and_wraps_round() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    shell.step_selection(1);
    assert_eq!(shell.selection(), &[0]);
    shell.step_selection(1);
    assert_eq!(shell.selection(), &[1]);
    shell.step_selection(1);
    assert_eq!(shell.selection(), &[0], "after the last comes the first");
    shell.step_selection(-1);
    assert_eq!(shell.selection(), &[1], "before the first comes the last");
}

#[test]
fn moving_the_selection_is_one_undo_step_and_moves_only_what_is_selected() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    let before = shell.layout().expect("a page").bounds;
    assert!(
        shell.move_selection(5.0, 5.0).is_err(),
        "nothing is selected"
    );

    shell.select(&[0]);
    shell.move_selection(10.0, -20.0).expect("it moves");
    let after = shell.layout().expect("a page").bounds;
    assert_eq!(after.len(), 2, "no object is lost or added");
    let shift = |old: [f64; 4], new: [f64; 4]| -> Vec<f64> {
        old.iter().zip(new).map(|(old, new)| new - old).collect()
    };
    let moved = shift(before[0], after[0]);
    assert!(
        (moved[0] - 10.0).abs() < 0.01 && (moved[2] - 10.0).abs() < 0.01,
        "{moved:?}"
    );
    assert!(
        (moved[1] + 20.0).abs() < 0.01 && (moved[3] + 20.0).abs() < 0.01,
        "{moved:?}"
    );
    assert_eq!(after[1], before[1], "the other rectangle stayed");
    assert_eq!(shell.selection(), &[0], "the selection survives a move");

    shell.undo().expect("it undoes");
    assert_eq!(shell.layout().expect("a page").bounds, before);
}

#[test]
fn a_resize_scales_about_the_matrix_it_is_given() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    let before = shell.layout().expect("a page").bounds;
    // double the first rectangle about its own lower left corner (100, 100)
    let matrix = pdftouch_core::matrix::Matrix::new(2.0, 0.0, 0.0, 2.0, -100.0, -100.0);
    shell.resize_object(0, matrix).expect("it resizes");
    let after = shell.layout().expect("a page").bounds;
    let width = |b: [f64; 4]| b[2] - b[0];
    assert!(
        (width(after[0]) - 2.0 * width(before[0])).abs() < 0.01,
        "{after:?}"
    );
    assert!(
        (after[0][0] - before[0][0]).abs() < 0.01,
        "the anchor stayed"
    );
    assert_eq!(after[1], before[1]);
}

#[test]
fn changing_page_or_turning_it_drops_the_selection() {
    let Some(mut shell) = with_two_rectangles() else {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    };
    shell.insert_page().expect("a page is inserted");
    shell.go_page(0);
    shell.select(&[0]);
    assert_eq!(shell.selection(), &[0]);
    shell.rotate_page(90).expect("it turns");
    assert!(shell.selection().is_empty());
    shell.select(&[0]);
    shell.go_page(1);
    shell.go_page(0);
    assert!(shell.selection().is_empty());
}

// ---------------------------------------------------------------- the facts' cache

fn objects(shell: &mut Shell) -> usize {
    shell.facts().expect("a page").objects
}

fn draw(shell: &mut Shell, content: &[u8]) {
    let open = shell.current_mut().expect("a document is open");
    let page = open.page;
    open.document
        .edit(page, |editor| editor.append(content))
        .expect("it is drawn");
}

#[test]
fn the_facts_follow_edits_undo_page_operations_and_tabs() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    assert_eq!(objects(&mut shell), 0);
    draw(&mut shell, b"0 0 5 5 re f");
    assert_eq!(objects(&mut shell), 1);
    shell.undo().expect("undo");
    assert_eq!(objects(&mut shell), 0);
    shell.redo().expect("redo");
    assert_eq!(objects(&mut shell), 1);

    shell.insert_page().expect("a page is inserted");
    let inserted = shell.current().expect("open").page;
    assert_eq!(objects(&mut shell), 0, "page {inserted} is empty");
    shell.delete_page().expect("it is deleted");
    shell.go_page(0);
    assert_eq!(objects(&mut shell), 1);

    shell.new_document(PageSize::A4).expect("a second document");
    assert_eq!(objects(&mut shell), 0);
    shell.switch_to(0);
    assert_eq!(objects(&mut shell), 1);
    shell.switch_to(1);
    assert_eq!(objects(&mut shell), 0);
}

#[test]
fn hovering_an_unchanged_page_does_not_read_it_again() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    draw(&mut shell, b"0 0 5 5 re f");
    let kinds = |shell: &mut Shell| shell.current_mut().expect("open").document.object_kinds(0);
    let before = kinds(&mut shell);

    let mut pointer = Pointer::new();
    let (mut cursor, mut coord) = (None, String::new());
    for step in 0..5 {
        let input = PageInput {
            page: Some(0),
            event: PageEvent::Hover,
            at: Point::new(f64::from(step), 10.0),
            modifiers: Default::default(),
        };
        pointer.page_event(&mut shell, &mut cursor, &mut coord, input);
        PageFrame::of(&mut shell).expect("a page");
    }
    assert!(std::rc::Rc::ptr_eq(&before, &kinds(&mut shell)));
}
