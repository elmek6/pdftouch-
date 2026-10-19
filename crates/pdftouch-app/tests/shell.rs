//! The window's state without the window: what is open, where we are, what changed.
//!
//! Every file these tests use is made here in code; nothing is read from disk but what a
//! test has just written itself. `pdfium.dll` is not needed: without it the renderer is
//! blind, and the page facts then come from the page dictionary.

use std::path::PathBuf;

use pdftouch_app::shell::Shell;
use pdftouch_core::pagerange::PageSize;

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
