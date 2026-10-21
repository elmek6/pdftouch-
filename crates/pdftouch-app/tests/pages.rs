//! The page dialogs' work without the window: delete, rotate, move, import, export, layout.
//!
//! Every file is made here in code. `pdfium.dll` is not needed.

use std::path::PathBuf;

use pdftouch_app::shell::{BoxLayout, Position, Scope, Shell};
use pdftouch_core::pagerange::PageSize;

/// A folder of this test's own, under the system's temporary folder.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-b4-pages-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

/// A shell with one document of `pages` pages; the nth page is `100 * (n + 1)` points wide
/// so every page can be told apart by its width.
fn numbered(pages: usize) -> Shell {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    for number in 0..pages {
        shell.go_page(usize::MAX);
        let media = [0.0, 0.0, 100.0 * (number as f64 + 1.0), 200.0];
        shell
            .insert_blank_page(Position::After, media, None)
            .expect("a page");
    }
    // the A4 page that was there at the start is page 0; drop it
    shell.go_page(0);
    shell
        .delete_pages(&Scope::Current)
        .expect("the first page goes");
    shell.go_page(0);
    assert_eq!(shell.page_count(), pages);
    shell
}

/// The widths of all pages, in order.
fn widths(shell: &mut Shell) -> Vec<f64> {
    let count = shell.page_count();
    (0..count)
        .map(|page| {
            shell.go_page(page);
            shell.facts().expect("a page").size.0.round()
        })
        .collect()
}

#[test]
fn a_scope_names_pages_and_says_what_is_wrong_with_a_range() {
    assert_eq!(Scope::Current.pages(2, 5), Ok(vec![2]));
    assert_eq!(Scope::All.pages(2, 3), Ok(vec![0, 1, 2]));
    assert_eq!(
        Scope::Range("1-2, 5".to_owned()).pages(0, 5),
        Ok(vec![0, 1, 4])
    );
    assert!(Scope::Range("9".to_owned()).pages(0, 5).is_err());
    assert!(Scope::Range("x".to_owned()).pages(0, 5).is_err());
    assert!(Scope::Range(String::new()).pages(0, 5).is_err());
}

#[test]
fn deleting_pages_takes_a_range_in_one_undo_step_and_keeps_one_page() {
    let mut shell = numbered(5);
    assert_eq!(widths(&mut shell), [100.0, 200.0, 300.0, 400.0, 500.0]);

    let said = shell
        .delete_pages(&Scope::Range("2-3".to_owned()))
        .expect("deleted");
    assert!(said.contains("2 pages"), "{said}");
    assert_eq!(widths(&mut shell), [100.0, 400.0, 500.0]);
    shell.undo().expect("undone");
    assert_eq!(shell.page_count(), 5);

    let error = shell
        .delete_pages(&Scope::All)
        .expect_err("not all of them");
    assert!(error.contains("at least one"), "{error}");
    assert_eq!(shell.page_count(), 5, "a refused delete changes nothing");
}

#[test]
fn rotating_pages_turns_them_and_a_bad_range_turns_nothing() {
    let mut shell = numbered(3);
    shell.rotate_pages(&Scope::All, 90).expect("rotated");
    for page in 0..3 {
        shell.go_page(page);
        assert_eq!(shell.facts().expect("a page").rotation, 90);
    }
    shell
        .rotate_pages(&Scope::Range("2".to_owned()), -90)
        .expect("rotated");
    shell.go_page(1);
    assert_eq!(shell.facts().expect("a page").rotation, 0);
    shell.go_page(0);
    assert_eq!(shell.facts().expect("a page").rotation, 90);

    assert!(
        shell
            .rotate_pages(&Scope::Range("7".to_owned()), 90)
            .is_err()
    );
    shell.undo().expect("undone");
    shell.undo().expect("undone");
    shell.go_page(0);
    assert_eq!(shell.facts().expect("a page").rotation, 0);
}

#[test]
fn moving_a_page_shifts_the_others_and_lands_on_it() {
    let mut shell = numbered(4);
    shell.go_page(0);
    shell.move_page(2).expect("moved");
    assert_eq!(widths(&mut shell), [200.0, 300.0, 100.0, 400.0]);
    shell.go_page(2);
    shell.move_page(99).expect("clamped to the end");
    assert_eq!(widths(&mut shell), [200.0, 300.0, 400.0, 100.0]);
    assert_eq!(
        shell.current().expect("open").page,
        3,
        "the page is followed"
    );
    assert!(
        shell.move_page(3).expect("already there").contains("stays"),
        "no change, no undo step"
    );
}

#[test]
fn exported_pages_make_a_new_file_and_the_open_one_is_left_alone() {
    let folder = scratch("export");
    let mut shell = numbered(4);
    let own = folder.join("own.pdf");
    shell.save(Some(own.clone())).expect("saved");

    let out = folder.join("two.pdf");
    let said = shell
        .export_pages(&Scope::Range("2,4".to_owned()), &out)
        .expect("exported");
    assert!(said.contains("2 pages"), "{said}");
    assert_eq!(shell.inspect_pdf(&out, "").expect("a pdf").pages, 2);
    assert_eq!(shell.page_count(), 4);
    assert!(!shell.current().expect("open").document.dirty());

    let error = shell
        .export_pages(&Scope::All, &own)
        .expect_err("not over itself");
    assert!(error.contains("overwrite"), "{error}");
}

#[test]
fn imported_pages_go_where_asked_and_a_bad_file_is_refused() {
    let folder = scratch("import");
    let mut source = numbered(3);
    let file = folder.join("source.pdf");
    source.save(Some(file.clone())).expect("saved");

    let mut shell = numbered(2);
    assert_eq!(shell.inspect_pdf(&file, "").expect("a pdf").pages, 3);

    shell.go_page(0);
    shell
        .import_pages(&file, Some(&[2]), Position::After, "")
        .expect("one page imported");
    assert_eq!(widths(&mut shell), [100.0, 300.0, 200.0]);
    shell.go_page(0);
    shell
        .import_pages(&file, None, Position::Before, "")
        .expect("all imported");
    assert_eq!(shell.page_count(), 6);
    assert_eq!(shell.current().expect("open").page, 0);
    shell.undo().expect("undone");
    assert_eq!(shell.page_count(), 3);

    let junk = folder.join("junk.pdf");
    std::fs::write(&junk, b"not a pdf").expect("written");
    assert!(shell.inspect_pdf(&junk, "").is_err());
    assert!(
        shell
            .import_pages(&junk, None, Position::After, "")
            .is_err()
    );
    assert!(shell.inspect_pdf(&folder.join("missing.pdf"), "").is_err());
    assert_eq!(shell.page_count(), 3);
}

#[test]
fn a_page_of_the_file_to_import_can_be_previewed() {
    let folder = scratch("preview");
    let mut source = numbered(3);
    let file = folder.join("source.pdf");
    source.save(Some(file.clone())).expect("saved");
    let shell = numbered(1);

    // without pdfium.dll nothing can be drawn, which is an answer too
    if let Some(bitmap) = shell.source_preview(&file, "", 1, 120.0) {
        let longest = bitmap.width.max(bitmap.height);
        assert!((119..=121).contains(&longest), "{longest}");
    }
    assert!(
        shell.source_preview(&file, "", 3, 120.0).is_none(),
        "no such page"
    );
    let junk = folder.join("junk.pdf");
    std::fs::write(&junk, b"not a pdf").expect("written");
    assert!(shell.source_preview(&junk, "", 0, 120.0).is_none());
}

#[test]
fn the_layout_sets_size_and_turn_of_the_chosen_pages() {
    let mut shell = numbered(2);
    shell.go_page(0);
    let now = shell.page_box_layout().expect("a layout");
    assert_eq!(now.media, [0.0, 0.0, 100.0, 200.0]);
    assert_eq!(now.crop, None);
    assert_eq!(now.rotation, 0);

    let wanted = BoxLayout {
        media: [0.0, 0.0, 300.0, 150.0],
        crop: Some([10.0, 10.0, 290.0, 140.0]),
        rotation: 90,
    };
    shell
        .set_page_layout(&Scope::All, &wanted)
        .expect("laid out");
    for page in 0..2 {
        shell.go_page(page);
        let facts = shell.facts().expect("a page");
        assert_eq!(facts.rotation, 90);
        assert!((facts.size.0 - 130.0).abs() < 0.5, "{:?}", facts.size);
        assert!((facts.size.1 - 280.0).abs() < 0.5, "{:?}", facts.size);
    }
    assert_eq!(shell.page_box_layout().expect("a layout"), wanted);

    for media in [
        [0.0, 0.0, 0.0, 10.0],
        [5.0, 5.0, 1.0, 9.0],
        [0.0, 0.0, f64::NAN, 4.0],
    ] {
        let bad = BoxLayout { media, ..wanted };
        assert!(
            shell.set_page_layout(&Scope::All, &bad).is_err(),
            "{media:?}"
        );
    }
    shell.undo().expect("undone");
    shell.go_page(0);
    assert_eq!(shell.facts().expect("a page").rotation, 0);
}

#[test]
fn a_new_page_is_put_before_or_after_with_the_size_asked_for() {
    let mut shell = numbered(2);
    shell.go_page(1);
    shell
        .insert_blank_page(Position::Before, [0.0, 0.0, 50.0, 60.0], None)
        .expect("inserted");
    assert_eq!(widths(&mut shell), [100.0, 50.0, 200.0]);
    shell.go_page(0);
    shell
        .insert_blank_page(
            Position::After,
            [0.0, 0.0, 70.0, 80.0],
            Some([5.0, 5.0, 65.0, 75.0]),
        )
        .expect("inserted");
    assert_eq!(
        widths(&mut shell),
        [100.0, 60.0, 50.0, 200.0],
        "cropped: 60 wide"
    );
    assert!(
        shell
            .insert_blank_page(Position::After, [0.0, 0.0, 0.0, 0.0], None)
            .is_err()
    );
}
