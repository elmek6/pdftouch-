//! The open document: page operations, undo steps, the version counters and saving.
//!
//! Every file these tests read is built here in code; nothing is read from disk except
//! files these tests have just written themselves.

use std::cell::RefCell;
use std::rc::Rc;

use pdftouch_core::editor::PathStyle;
use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::{self, Placement, Point};
use pdftouch_core::pagerange::{Anchor, InfoField, PageSize};
use pdftouch_doc::{Document, NoViewer, Viewer};
use pdftouch_pdf::pages::{BlankPage, PageSetup};
use pdftouch_pdf::{FileError, PdfFile, PdfWorkspace, clip_from_bytes, clip_to_bytes};
use pdftouch_pdf::{encode_jpeg, load_image};

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

// --------------------------------------------------------------------- building files

/// A content stream that draws one visible object, told apart by its coordinates.
fn drawing(n: i64) -> String {
    format!("0 0 1 RG {n} {n} m {} {} l S", n + 10, n + 10)
}

/// A file of `count` pages, each with its own resources and one drawn line.
fn file_of(count: usize) -> Vec<u8> {
    build(count, false)
}

/// A file of `count` pages whose `/Resources` sit on the `/Pages` node, so they inherit
/// them — which is what the flattening has to deal with.
fn file_inheriting(count: usize) -> Vec<u8> {
    build(count, true)
}

fn build(count: usize, shared: bool) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::new();
    for index in 0..count {
        let content = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            drawing(index as i64 * 100).into_bytes(),
        )));
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set("Contents", lopdf::Object::Reference(content));
        if !shared {
            page.set(
                "MediaBox",
                pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
            );
            page.set(
                "Resources",
                lopdf::Object::Dictionary(lopdf::Dictionary::new()),
            );
        }
        page_ids.push(doc.add_object(lopdf::Object::Dictionary(page)));
    }
    let mut tree = lopdf::Dictionary::new();
    if shared {
        tree.set(
            "MediaBox",
            pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
        );
        let mut resources = lopdf::Dictionary::new();
        resources.set("ProcSet", lopdf::Object::Name(b"PDF".to_vec()));
        tree.set(
            "Resources",
            lopdf::Object::Reference(doc.add_object(lopdf::Object::Dictionary(resources))),
        );
    }
    tree.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
    tree.set(
        "Kids",
        lopdf::Object::Array(
            page_ids
                .iter()
                .map(|id| lopdf::Object::Reference(*id))
                .collect(),
        ),
    );
    tree.set("Count", lopdf::Object::Integer(page_ids.len() as i64));
    doc.objects
        .insert(pages_id, lopdf::Object::Dictionary(tree));
    let mut catalog = lopdf::Dictionary::new();
    catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", lopdf::Object::Reference(pages_id));
    let catalog_id = doc.add_object(lopdf::Object::Dictionary(catalog));
    doc.trailer
        .set("Root", lopdf::Object::Reference(catalog_id));
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("a built file saves");
    out
}

// ------------------------------------------------------------------------ helpers

fn open(data: &[u8]) -> (PdfWorkspace, Document) {
    let workspace = PdfWorkspace::new();
    let document = Document::open(&workspace, data).expect("the built file opens");
    (workspace, document)
}

/// A page's content stream as text.
fn content(document: &mut Document, page: usize) -> String {
    String::from_utf8_lossy(document.editor(page).expect("the page opens").data()).into_owned()
}

/// A page's own `/MediaBox`, as four numbers.
fn media(document: &Document, page: usize) -> [f64; 4] {
    document
        .file()
        .page_boxes(page)
        .expect("the page is there")
        .media
        .expect("the page has its own media box")
}

fn rotation(document: &Document, page: usize) -> i64 {
    let id = document.file().page_id(page).expect("the page is there");
    let file = document.file().shared();
    let file = file.borrow();
    file.get_dictionary(id)
        .and_then(|dict| dict.get(b"Rotate"))
        .and_then(lopdf::Object::as_i64)
        .unwrap_or(0)
}

/// A scratch file path inside the system temporary folder, for the save tests.
fn scratch(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("pdftouch-doc-test-{name}.pdf"));
    let _ = std::fs::remove_file(&path);
    path
}

/// A viewer that writes down what it was told.
#[derive(Default)]
struct Recorder {
    calls: Vec<String>,
    refuse: bool,
}

/// The recorder is shared, because the document owns the viewer.
type Shared = Rc<RefCell<Recorder>>;

struct Watching(Shared);

impl Viewer for Watching {
    fn page_changed(&mut self, page: usize, _file: &PdfFile) -> bool {
        let mut recorder = self.0.borrow_mut();
        recorder.calls.push(format!("page {page}"));
        !recorder.refuse
    }

    fn file_changed(&mut self, _file: &PdfFile) {
        self.0.borrow_mut().calls.push(String::from("file"));
    }
}

fn watched(data: &[u8], refuse: bool) -> (PdfWorkspace, Document<Watching>, Shared) {
    let shared: Shared = Rc::new(RefCell::new(Recorder {
        calls: Vec::new(),
        refuse,
    }));
    let workspace = PdfWorkspace::new();
    let document = Document::open_with(&workspace, data, "", Watching(Rc::clone(&shared)))
        .expect("the built file opens");
    (workspace, document, shared)
}

// --------------------------------------------------------------------- a new document

#[test]
fn a_new_document_is_one_empty_page_that_was_never_saved() {
    let workspace = PdfWorkspace::new();
    let document = Document::new(&workspace, PageSize::A4).expect("a new document");
    assert_eq!(document.page_count(), 1);
    assert_eq!(document.path(), None);
    assert_eq!(document.name(), "Untitled.pdf");
    assert!(document.dirty(), "a new document still has to be saved");
    let [left, bottom, right, top] = media(&document, 0);
    assert_eq!((left, bottom), (0.0, 0.0));
    assert!((right - 595.28).abs() < 0.01 && (top - 841.89).abs() < 0.01);
}

#[test]
fn an_opened_document_is_clean_and_knows_its_name() {
    let (_workspace, document) = open(&file_of(2));
    assert_eq!(document.page_count(), 2);
    assert!(!document.dirty());
    assert_eq!(document.version(), 0);
    assert_eq!(document.epoch(), 0);
}

// ------------------------------------------------------------------------ editing a page

#[test]
fn an_edit_is_one_undo_step_and_only_that_page_changes_version() {
    let (_workspace, mut document) = open(&file_of(3));
    let before = content(&mut document, 1);
    let (_, changed) = document
        .edit(1, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(4.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    assert!(changed);
    assert_ne!(content(&mut document, 1), before);
    assert!(content(&mut document, 1).contains("4 w"));
    assert!(document.dirty());
    assert_eq!(document.epoch(), 0, "one page's edit is not an epoch");
    assert_eq!(document.page_version(1).page, 1);
    assert_eq!(document.page_version(0).page, 0);
    assert!(document.can_undo() && !document.can_redo());

    assert_eq!(document.undo().expect("undo runs"), Some(1));
    assert_eq!(content(&mut document, 1), before);
    assert!(document.can_redo());
    assert_eq!(document.redo().expect("redo runs"), Some(1));
    assert!(content(&mut document, 1).contains("4 w"));
}

#[test]
fn an_edit_that_changes_nothing_is_no_undo_step() {
    let (_workspace, mut document) = open(&file_of(1));
    let (value, changed) = document
        .edit(0, |editor| Ok(editor.objects().len()))
        .expect("runs");
    assert_eq!(value, 1);
    assert!(!changed);
    assert!(!document.can_undo());
    assert!(!document.dirty());
}

#[test]
fn a_failed_edit_leaves_the_page_as_it_was() {
    let (_workspace, mut document) = open(&file_of(1));
    let before = content(&mut document, 0);
    let error = document
        .edit(0, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(3.0),
                    ..PathStyle::default()
                },
            )?;
            editor.delete_object(9) // no such object: the whole edit is rolled back
        })
        .expect_err("the edit fails");
    assert!(matches!(error, FileError::Content(_)), "{error}");
    assert_eq!(content(&mut document, 0), before);
    assert!(!document.can_undo());
}

#[test]
fn the_page_boxes_are_part_of_a_page_s_undo_step() {
    let (_workspace, mut document) = open(&file_of(1));
    document
        .edit(0, |editor| {
            editor.set_page_box(Some([0.0, 0.0, 300.0, 300.0]), None);
            Ok(())
        })
        .expect("the edit runs");
    assert_eq!(media(&document, 0), [0.0, 0.0, 300.0, 300.0]);
    document.undo().expect("undo runs");
    assert_eq!(media(&document, 0), [0.0, 0.0, 200.0, 100.0]);
}

// ------------------------------------------------------------------------ page operations

#[test]
fn a_blank_page_goes_in_where_it_is_asked_for() {
    let (_workspace, mut document) = open(&file_of(2));
    let focus = document
        .insert_blank(1, BlankPage::of_size(100.0, 50.0), 2)
        .expect("the pages go in");
    assert_eq!((focus, document.page_count()), (1, 4));
    assert_eq!(media(&document, 1), [0.0, 0.0, 100.0, 50.0]);
    assert_eq!(content(&mut document, 1), "");
    // the pages that were there keep their content, in order
    assert_eq!(content(&mut document, 0), drawing(0));
    assert_eq!(content(&mut document, 3), drawing(100));
    assert_eq!(document.epoch(), 1, "a page operation is an epoch");
}

#[test]
fn deleting_pages_keeps_the_rest_in_order() {
    let (_workspace, mut document) = open(&file_of(4));
    let focus = document.delete_pages(&[1, 2]).expect("the pages go");
    assert_eq!((focus, document.page_count()), (1, 2));
    assert_eq!(content(&mut document, 0), drawing(0));
    assert_eq!(content(&mut document, 1), drawing(300));
}

#[test]
fn the_last_page_cannot_be_deleted() {
    let (_workspace, mut document) = open(&file_of(2));
    let error = document
        .delete_pages(&[0, 1])
        .expect_err("deleting every page is refused");
    assert!(matches!(error, FileError::LastPage), "{error}");
    assert_eq!(document.page_count(), 2, "the document is untouched");
    assert!(!document.can_undo());
}

#[test]
fn a_duplicated_page_has_its_own_content_stream() {
    let (_workspace, mut document) = open(&file_of(2));
    let focus = document.duplicate_page(0).expect("the page is copied");
    assert_eq!((focus, document.page_count()), (1, 3));
    assert_eq!(content(&mut document, 1), drawing(0));
    // editing the copy leaves the original alone
    document
        .edit(1, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(7.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    assert!(content(&mut document, 1).contains("7 w"));
    assert_eq!(content(&mut document, 0), drawing(0));
}

#[test]
fn a_moved_page_lands_where_it_was_sent() {
    let (_workspace, mut document) = open(&file_of(3));
    assert_eq!(document.move_page(0, 2).expect("the page moves"), 2);
    assert_eq!(content(&mut document, 0), drawing(100));
    assert_eq!(content(&mut document, 1), drawing(200));
    assert_eq!(content(&mut document, 2), drawing(0));
}

#[test]
fn rotation_adds_up_and_stays_inside_a_turn() {
    let (_workspace, mut document) = open(&file_of(2));
    document.rotate_pages(&[0, 1], 90).expect("the pages turn");
    assert_eq!((rotation(&document, 0), rotation(&document, 1)), (90, 90));
    document.rotate_pages(&[0], 270).expect("the page turns");
    assert_eq!(rotation(&document, 0), 0, "360 degrees is none at all");
    document.rotate_pages(&[1], -180).expect("the page turns");
    assert_eq!(rotation(&document, 1), 270, "a negative turn counts back");
}

#[test]
fn a_page_only_turns_by_quarters() {
    let (_workspace, mut document) = open(&file_of(1));
    let error = document
        .rotate_pages(&[0], 30)
        .expect_err("a thirty degree turn is refused");
    assert!(matches!(error, FileError::Rotation(30)), "{error}");
    assert_eq!(rotation(&document, 0), 0);
    assert!(!document.can_undo(), "a refused operation is no undo step");
}

#[test]
fn pages_of_another_file_are_copied_in() {
    let (workspace, mut document) = open(&file_of(1));
    let source = PdfFile::open(&workspace, &file_of(3)).expect("the source opens");
    document
        .insert_pages_from(1, &source, &[2, 0])
        .expect("the pages go in");
    assert_eq!(document.page_count(), 3);
    assert_eq!(content(&mut document, 1), drawing(200));
    assert_eq!(content(&mut document, 2), drawing(0));
    // and they survive the source being dropped, because they were copied
    drop(source);
    assert_eq!(content(&mut document, 1), drawing(200));
}

#[test]
fn a_file_on_disk_is_inserted_whole_when_no_pages_are_named() {
    let path = scratch("insert-source");
    std::fs::write(&path, file_of(2)).expect("the source file writes");
    let (_workspace, mut document) = open(&file_of(1));
    document
        .insert_file(1, &path, None, "")
        .expect("the file goes in");
    assert_eq!(document.page_count(), 3);
    let _ = std::fs::remove_file(&path);
}

// --------------------------------------------------------------------- page setup

#[test]
fn an_anchor_says_which_corner_of_the_old_box_stays() {
    let box_of = |anchor| {
        let (_workspace, mut document) = open(&file_of(1));
        document
            .set_page_setup(
                &[0],
                PageSetup {
                    size: Some((100.0, 50.0)),
                    anchor,
                    ..PageSetup::default()
                },
            )
            .expect("the page is resized");
        media(&document, 0)
    };
    // the page is 0 0 200 100
    assert_eq!(box_of(Anchor::TopLeft), [0.0, 50.0, 100.0, 100.0]);
    assert_eq!(box_of(Anchor::BottomLeft), [0.0, 0.0, 100.0, 50.0]);
    assert_eq!(box_of(Anchor::Center), [50.0, 25.0, 150.0, 75.0]);
}

#[test]
fn fitting_scales_the_old_content_into_the_new_box() {
    let (_workspace, mut document) = open(&file_of(1));
    document
        .set_page_setup(
            &[0],
            PageSetup {
                size: Some((100.0, 100.0)),
                fit: true,
                ..PageSetup::default()
            },
        )
        .expect("the page is resized");
    assert_eq!(media(&document, 0), [0.0, 0.0, 100.0, 100.0]);
    let text = content(&mut document, 0);
    // 200x100 into 100x100 is a half, and the content is centred in what is left
    assert!(
        text.starts_with("q 0.500000 0 0 0.500000 0.0000 25.0000 cm"),
        "{text}"
    );
    assert!(text.ends_with("Q"), "{text}");
    assert!(text.contains(&drawing(0)), "{text}");
}

#[test]
fn a_size_given_for_a_sideways_page_is_turned_with_it() {
    let (_workspace, mut document) = open(&file_of(1));
    document.rotate_pages(&[0], 90).expect("the page turns");
    document
        .set_page_setup(
            &[0],
            PageSetup {
                size: Some((100.0, 300.0)),
                anchor: Anchor::BottomLeft,
                ..PageSetup::default()
            },
        )
        .expect("the page is resized");
    // the view is 100 wide and 300 high, so the stored box is 300 by 100
    assert_eq!(media(&document, 0), [0.0, 0.0, 300.0, 100.0]);
}

#[test]
fn a_layout_sets_the_boxes_and_the_rotation_outright() {
    let (_workspace, mut document) = open(&file_of(1));
    document
        .set_layout(
            &[0],
            [0.0, 0.0, 300.0, 400.0],
            Some([10.0, 10.0, 290.0, 390.0]),
            450,
        )
        .expect("the layout is set");
    assert_eq!(media(&document, 0), [0.0, 0.0, 300.0, 400.0]);
    assert_eq!(
        document
            .file()
            .page_boxes(0)
            .expect("the page is there")
            .crop,
        Some([10.0, 10.0, 290.0, 390.0])
    );
    assert_eq!(rotation(&document, 0), 90);
    document
        .set_layout(&[0], [0.0, 0.0, 300.0, 400.0], None, 0)
        .expect("the layout is set");
    assert_eq!(
        document
            .file()
            .page_boxes(0)
            .expect("the page is there")
            .crop,
        None,
        "a layout without a content box removes the one that was there"
    );
}

// --------------------------------------------------------------------- inheritance

#[test]
fn an_inherited_resource_survives_a_page_operation() {
    let (_workspace, mut document) = open(&file_inheriting(3));
    document.delete_pages(&[0]).expect("the page goes");
    assert_eq!(document.page_count(), 2);
    // the pages inherited their box and resources from the node that has just been
    // rewritten; every page still has both, and still draws what it drew
    assert_eq!(media(&document, 0), [0.0, 0.0, 200.0, 100.0]);
    assert_eq!(content(&mut document, 0), drawing(100));
    let id = document.file().page_id(1).expect("the page is there");
    let file = document.file().shared();
    let file = file.borrow();
    assert!(
        file.get_dictionary(id)
            .is_ok_and(|dict| dict.has(b"Resources")),
        "the inherited resources were written into the page"
    );
}

// --------------------------------------------------------------------- undo of page ops

#[test]
fn undoing_a_page_operation_puts_every_page_back() {
    let (_workspace, mut document) = open(&file_of(3));
    document.delete_pages(&[0]).expect("the page goes");
    assert_eq!(document.page_count(), 2);
    let epoch = document.epoch();

    assert_eq!(document.undo().expect("undo runs"), Some(0));
    assert_eq!(document.page_count(), 3);
    assert_eq!(content(&mut document, 0), drawing(0));
    assert_eq!(content(&mut document, 2), drawing(200));
    assert!(
        document.epoch() > epoch,
        "an undo of a page operation is an epoch"
    );

    assert_eq!(document.redo().expect("redo runs"), Some(0));
    assert_eq!(document.page_count(), 2);
    assert_eq!(content(&mut document, 0), drawing(100));
}

#[test]
fn the_document_keeps_its_identity_across_an_undo() {
    // a clip remembers the document it was copied from; an undo reloads the file, and
    // the clip has to still be able to come back to it
    let (_workspace, mut document) = open(&file_of(2));
    let id = document.id();
    let mut clip = document
        .copy_object(0, 0, [0.0, 0.0, 10.0, 10.0])
        .expect("the object is copied");
    document.duplicate_page(0).expect("the page is copied");
    document.undo().expect("undo runs");
    assert_eq!(document.id(), id, "the document is still the same document");
    let index = document.paste(1, &mut clip).expect("the clip pastes");
    assert_eq!(index, 1);
    assert!(content(&mut document, 1).contains(" l S"));
}

#[test]
fn an_edit_and_a_page_operation_undo_in_the_order_they_were_made() {
    let (_workspace, mut document) = open(&file_of(2));
    document
        .edit(0, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(5.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    document
        .insert_blank(2, BlankPage::of_size(10.0, 10.0), 1)
        .expect("the page goes in");
    assert_eq!(document.page_count(), 3);

    document.undo().expect("undo runs"); // the inserted page
    assert_eq!(document.page_count(), 2);
    assert!(
        content(&mut document, 0).contains("5 w"),
        "the edit is still there"
    );
    document.undo().expect("undo runs"); // the edit
    assert_eq!(content(&mut document, 0), drawing(0));
    assert!(!document.can_undo());
}

// --------------------------------------------------------------------- document information

#[test]
fn information_fields_are_written_read_and_removed() {
    let (_workspace, mut document) = open(&file_of(1));
    assert_eq!(document.info()[&InfoField::Title], "");
    assert!(
        document
            .set_info(&[
                (InfoField::Title, String::from("Kutu")),
                (InfoField::Author, String::from("Şahap")),
            ])
            .expect("the fields are set")
    );
    assert_eq!(document.info()[&InfoField::Title], "Kutu");
    assert_eq!(
        document.info()[&InfoField::Author],
        "Şahap",
        "a field outside Latin-1 goes in as UTF-16"
    );
    assert!(
        !document
            .set_info(&[(InfoField::Title, String::from("Kutu"))])
            .expect("nothing to do"),
        "setting a field to what it already says is not a change"
    );
    assert!(
        document
            .set_info(&[(InfoField::Title, String::new())])
            .expect("the field is removed")
    );
    assert_eq!(document.info()[&InfoField::Title], "");
    assert_eq!(document.info()[&InfoField::Author], "Şahap");
}

#[test]
fn information_survives_a_save_and_a_reopen() {
    let (_workspace, mut document) = open(&file_of(1));
    document
        .set_info(&[(InfoField::Subject, String::from("Deneme"))])
        .expect("the field is set");
    let data = document.to_bytes().expect("the document saves");
    let (_workspace, reopened) = open(&data);
    assert_eq!(reopened.info()[&InfoField::Subject], "Deneme");
}

// --------------------------------------------------------------------- saving

#[test]
fn a_document_that_was_never_saved_needs_a_name() {
    let workspace = PdfWorkspace::new();
    let mut document = Document::new(&workspace, PageSize::A5).expect("a new document");
    let error = document.save(None).expect_err("there is nowhere to save");
    assert!(matches!(error, FileError::NoPath), "{error}");
}

#[test]
fn saving_writes_the_file_and_the_document_is_clean_again() {
    let path = scratch("save");
    let (_workspace, mut document) = open(&file_of(2));
    document
        .edit(0, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(6.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    assert!(document.dirty());
    document.save(Some(&path)).expect("the document saves");
    assert!(!document.dirty());
    assert_eq!(document.path(), Some(path.as_path()));
    assert_eq!(document.name(), path.file_name().unwrap().to_string_lossy());

    // what was written is what was edited, and saving again goes to the same file
    let data = std::fs::read(&path).expect("the file reads");
    let (_workspace, mut reopened) = open(&data);
    assert_eq!(reopened.page_count(), 2);
    assert!(content(&mut reopened, 0).contains("6 w"));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn extracted_pages_become_a_file_of_their_own() {
    let path = scratch("extract");
    let (_workspace, mut document) = open(&file_of(4));
    document
        .extract_pages(&[2, 0], &path)
        .expect("the pages are written");
    assert_eq!(document.page_count(), 4, "the open document is not changed");

    let data = std::fs::read(&path).expect("the file reads");
    let (_workspace, mut extracted) = open(&data);
    assert_eq!(extracted.page_count(), 2);
    assert_eq!(content(&mut extracted, 0), drawing(200));
    assert_eq!(content(&mut extracted, 1), drawing(0));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_save_and_a_reopen_keep_every_content_stream() {
    // the safety net of stage B0: a file written by lopdf is not byte for byte the file
    // pikepdf would write, but every content stream and the page count come back
    let (_workspace, mut document) = open(&file_of(3));
    let data = document.to_bytes().expect("the document saves");
    let (_workspace, mut reopened) = open(&data);
    assert_eq!(reopened.page_count(), 3);
    for page in 0..3 {
        assert_eq!(content(&mut reopened, page), content(&mut document, page));
    }
}

// --------------------------------------------------------------------- the viewer

#[test]
fn the_viewer_hears_about_one_page_or_about_the_file() {
    let (_workspace, mut document, recorder) = watched(&file_of(2), false);
    document
        .edit(1, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(2.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    document.duplicate_page(0).expect("the page is copied");
    document.undo().expect("undo runs");
    assert_eq!(
        recorder.borrow().calls,
        vec!["page 1", "file", "file"],
        "an edit is one page, a page operation and its undo are the whole file"
    );
}

#[test]
fn a_viewer_that_cannot_follow_one_page_gets_the_whole_file() {
    let (_workspace, mut document, recorder) = watched(&file_of(2), true);
    document
        .edit(0, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(2.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    assert_eq!(recorder.borrow().calls, vec!["page 0", "file"]);
    // it was still only that page's content: the other pages' cache keys stay put
    assert_eq!(document.epoch(), 0);
    assert_eq!(document.page_version(0).page, 1);
}

#[test]
fn a_document_without_a_viewer_still_counts_its_versions() {
    let (_workspace, mut document) = open(&file_of(2));
    assert_eq!(document.viewer(), &NoViewer);
    document
        .edit(0, |editor| {
            editor.set_path_style(
                0,
                &PathStyle {
                    line_width: Some(2.0),
                    ..PathStyle::default()
                },
            )
        })
        .expect("the edit runs");
    assert_eq!(document.version(), 1);
    assert_eq!(document.page_version(0), document.page_version(0));
}

#[test]
fn a_clip_survives_the_clipboard_and_the_document_it_came_from() {
    let (_workspace, mut source) = open(&file_of(1));
    source
        .edit(0, |editor| editor.set_opacity(0, 0.5))
        .expect("the line is made half transparent");
    let clip = source
        .copy_objects(0, &[0], [0.0, 0.0, 10.0, 10.0])
        .expect("the object is copied");
    assert!(
        clip.resources
            .iter()
            .any(|resource| resource.source.is_some()),
        "the opacity state is a resource the clip carries"
    );
    let bytes = clip_to_bytes(&clip).expect("the clip is written");
    drop(source);

    // another program run: a workspace of its own, no trace of the first document
    let (_other, mut target) = open(&file_of(1));
    let mut back = clip_from_bytes(&bytes).expect("the clip is read");
    assert_eq!(back.kind, clip.kind);
    assert_eq!(back.body, clip.body);
    assert_eq!(back.count, clip.count);
    assert_eq!(back.source, None, "it came from nowhere this run knows");
    let names = |clip: &pdftouch_core::clipboard::Clip<pdftouch_pdf::ResourceHandle>| {
        clip.resources
            .iter()
            .map(|resource| (resource.category, resource.name.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&back), names(&clip));

    let before = content(&mut target, 0);
    let range = target.paste_objects(0, &mut back).expect("it pastes");
    assert_eq!(range.len(), 1);
    let after = content(&mut target, 0);
    assert!(
        after.len() > before.len() && after.contains(" gs"),
        "{after}"
    );
    target.undo().expect("one undo step");
    assert_eq!(content(&mut target, 0), before);
}

#[test]
fn bytes_that_are_not_a_clip_are_refused_and_never_crash() {
    // a PDF that holds no clip, text that is no PDF at all, and damage of every length
    let plain = file_of(1);
    assert!(clip_from_bytes(&plain).is_err());
    assert!(clip_from_bytes(b"hello").is_err());
    assert!(clip_from_bytes(b"").is_err());

    let (_workspace, mut document) = open(&file_of(1));
    let clip = document
        .copy_objects(0, &[0], [0.0, 0.0, 10.0, 10.0])
        .expect("copied");
    let good = clip_to_bytes(&clip).expect("written");
    assert!(clip_from_bytes(&good).is_ok());
    for cut in (0..good.len()).step_by(7) {
        let _ = clip_from_bytes(&good[..cut]); // an error or a clip, not a panic
    }
}

#[test]
fn a_kept_trial_is_one_undo_step() {
    let (_workspace, mut document) = open(&file_of(3));
    let page1 = content(&mut document, 1);
    let style = |width: f64| PathStyle {
        line_width: Some(width),
        ..PathStyle::default()
    };
    // all on one page: stays a page step, the epoch does not move
    let trial = document.begin_trial().expect("trial");
    for width in [2.0, 3.0, 4.0] {
        document
            .edit(1, |editor| editor.set_path_style(0, &style(width)))
            .expect("edits");
    }
    let epoch = document.epoch();
    assert!(document.keep_trial(trial).expect("kept"));
    assert_eq!(document.undo_depth(), 1);
    assert_eq!(document.epoch(), epoch);
    document.undo().expect("undo");
    assert_eq!(content(&mut document, 1), page1);
    assert!(!document.can_undo());
    document.redo().expect("redo");
    assert_ne!(content(&mut document, 1), page1);
    document.undo().expect("undo");

    // a page edit and a page operation: one file step
    let trial = document.begin_trial().expect("trial");
    document
        .edit(0, |editor| editor.set_path_style(0, &style(5.0)))
        .expect("edits");
    document.rotate_pages(&[2], 90).expect("turns");
    let epoch = document.epoch();
    assert!(document.keep_trial(trial).expect("kept"));
    assert_eq!(document.undo_depth(), 1);
    assert!(document.epoch() > epoch);
    document.undo().expect("undo");
    assert_eq!(rotation(&document, 2), 0);
    assert_eq!(content(&mut document, 1), page1);

    // nothing done: no step
    let trial = document.begin_trial().expect("trial");
    assert!(!document.keep_trial(trial).expect("kept"));
}

// -------------------------------------------------------------------- object kinds

#[test]
fn object_kinds_are_remembered_until_the_file_changes() {
    let (_workspace, mut document) = open(&file_of(2));
    let first = document.object_kinds(0);
    assert_eq!(first.len(), 1);
    // asked again, the same list comes back: the page was not read a second time
    assert!(Rc::ptr_eq(&first, &document.object_kinds(0)));

    document
        .edit(0, |editor| editor.append(b"0 0 5 5 re f"))
        .expect("an edit");
    assert_eq!(document.object_kinds(0).len(), 2);
    document.undo().expect("undo");
    assert_eq!(document.object_kinds(0).len(), 1);
    document.redo().expect("redo");
    assert_eq!(document.object_kinds(0).len(), 2);

    document.delete_pages(&[0]).expect("a page operation");
    assert_eq!(document.object_kinds(0).len(), 1);
    document.undo().expect("undo");
    assert_eq!(document.object_kinds(0).len(), 2);

    let trial = document.begin_trial().expect("a trial");
    document
        .edit(0, |editor| editor.append(b"0 0 5 5 re f"))
        .expect("an edit");
    assert_eq!(document.object_kinds(0).len(), 3);
    document.end_trial(trial).expect("taken back");
    assert_eq!(document.object_kinds(0).len(), 2);

    assert!(document.object_kinds(99).is_empty(), "no such page");
}

// ------------------------------------------------------- pasted resources and file size

/// What [`pictures`] draws on every page: an image (object 0) and a word (object 1).
const PICTURE: &str = "q 50 0 0 50 10 10 cm /Im1 Do Q\nBT /F1 12 Tf 20 80 Td (A) Tj ET";

/// The size of the image and of the font program in [`pictures`], in bytes.
const HEAVY: usize = 3000;

/// A file of `count` pages, each with resources of its own that name one shared image and
/// one shared font. `seed` makes the content of both different from another file's.
fn pictures(count: usize, seed: u8) -> Vec<u8> {
    let name = |text: &str| lopdf::Object::Name(text.as_bytes().to_vec());
    let noise = |salt: u8| -> Vec<u8> {
        (0..HEAVY)
            .map(|at| (at as u8).wrapping_mul(31) ^ (at / 256) as u8 ^ seed ^ salt)
            .collect()
    };
    let (_, document) = open(&file_of(count));
    let shared = document.file().shared();
    let mut file = shared.borrow_mut();

    let mut image = lopdf::Dictionary::new();
    image.set("Type", name("XObject"));
    image.set("Subtype", name("Image"));
    image.set("Width", lopdf::Object::Integer(50));
    image.set("Height", lopdf::Object::Integer(20));
    image.set("ColorSpace", name("DeviceRGB"));
    image.set("BitsPerComponent", lopdf::Object::Integer(8));
    let image = file.add_object(lopdf::Stream::new(image, noise(0)));

    let program = file.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), noise(77)));
    let mut descriptor = lopdf::Dictionary::new();
    descriptor.set("Type", name("FontDescriptor"));
    descriptor.set("FontFile2", lopdf::Object::Reference(program));
    let descriptor = file.add_object(descriptor);
    let mut font = lopdf::Dictionary::new();
    font.set("Type", name("Font"));
    font.set("Subtype", name("TrueType"));
    font.set("BaseFont", name("Test"));
    font.set("Encoding", name("WinAnsiEncoding"));
    font.set("FirstChar", lopdf::Object::Integer(65));
    font.set("Widths", vec![lopdf::Object::Integer(600)]);
    font.set("FontDescriptor", lopdf::Object::Reference(descriptor));
    let font = file.add_object(font);

    let pages: Vec<lopdf::ObjectId> = file.get_pages().into_values().collect();
    for page in pages {
        let content = file.add_object(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            PICTURE.as_bytes().to_vec(),
        ));
        let mut fonts = lopdf::Dictionary::new();
        fonts.set("F1", lopdf::Object::Reference(font));
        let mut images = lopdf::Dictionary::new();
        images.set("Im1", lopdf::Object::Reference(image));
        let mut resources = lopdf::Dictionary::new();
        resources.set("Font", fonts);
        resources.set("XObject", images);
        let dict = file.get_dictionary_mut(page).expect("a page");
        dict.set("Contents", lopdf::Object::Reference(content));
        dict.set("Resources", resources);
    }
    file.prune_objects();
    let mut out = Vec::new();
    file.save_to(&mut out).expect("a built file saves");
    out
}

/// Copy the image and the word of a page.
fn copy_both(document: &mut Document, page: usize) -> Copied {
    document
        .copy_objects(page, &[0, 1], [10.0, 10.0, 60.0, 90.0])
        .expect("the objects are copied")
}

type Copied = pdftouch_core::clipboard::Clip<pdftouch_pdf::ResourceHandle>;

/// How many large streams (images and font programs) a saved copy of the document holds.
fn heavy(document: &mut Document) -> usize {
    let data = document.to_bytes().expect("the document saves");
    let (_, saved) = open(&data);
    let shared = saved.file().shared();
    let file = shared.borrow();
    file.objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .filter(|stream| stream.content.len() == HEAVY)
        .count()
}

/// How many objects of the page draw an image or a font the page really has, after a save.
fn drawn(document: &mut Document, page: usize) -> usize {
    use pdftouch_core::interpreter::Resources;
    let data = document.to_bytes().expect("the document saves");
    let (_, mut saved) = open(&data);
    let editor = saved.editor(page).expect("the page opens");
    let named = pdftouch_core::clipboard::references(editor.data()).expect("content");
    for (category, name) in named {
        let known = match category {
            pdftouch_core::editor::ResourceCategory::Font => editor.model().font(&name).is_some(),
            pdftouch_core::editor::ResourceCategory::ExtGState => {
                editor.model().ext_gstate(&name).is_some()
            }
            _ => editor.model().xobject_dict(&name).is_some(),
        };
        assert!(known, "{name} is not on the page");
    }
    editor.objects().len()
}

/// The bytes of the image one name of a page stands for.
fn image_bytes(document: &Document, page: usize, name: &str) -> Vec<u8> {
    document
        .file()
        .xobject_bytes(page, name)
        .expect("the image is there")
}

#[test]
fn pasting_back_into_the_same_file_adds_no_image_and_no_font() {
    let (_workspace, mut document) = open(&pictures(2, 1));
    let objects = document.file().shared().borrow().objects.len();
    let mut clip = copy_both(&mut document, 0);
    for _ in 0..5 {
        document.paste_objects(0, &mut clip).expect("same page");
        document.paste_objects(1, &mut clip).expect("other page");
    }
    assert_eq!(drawn(&mut document, 0), 12);
    assert_eq!(drawn(&mut document, 1), 12);
    assert_eq!(heavy(&mut document), 2, "one image and one font program");
    assert!(
        !content(&mut document, 0).contains("_c1"),
        "the names stay as they are"
    );
    // each page's two direct buckets and its resources became objects; nothing else did
    let now = document.file().shared().borrow().objects.len();
    assert_eq!(now, objects + 6);
}

#[test]
fn a_clip_read_from_the_clipboard_is_recognised_in_its_own_file() {
    let (_workspace, mut document) = open(&pictures(1, 1));
    let bytes = clip_to_bytes(&copy_both(&mut document, 0)).expect("written");
    let mut clip = clip_from_bytes(&bytes).expect("read");
    document.paste_objects(0, &mut clip).expect("it pastes");
    assert_eq!(heavy(&mut document), 2);
    assert_eq!(drawn(&mut document, 0), 4);
}

#[test]
fn another_file_gets_one_copy_however_often_and_wherever_it_is_pasted() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    let image = image_bytes(&source, 0, "Im1");
    drop(source); // the clip outlives the document it came from

    let mut target = Document::open(&workspace, &pictures(2, 2)).expect("it opens");
    let own = image_bytes(&target, 0, "Im1");
    for page in [0, 0, 1, 1] {
        target.paste_objects(page, &mut clip).expect("it pastes");
    }
    assert_eq!(heavy(&mut target), 4, "its own two and one copy of each");
    for page in 0..2 {
        assert_eq!(drawn(&mut target, page), 6);
        // the same name for other content: the page keeps its own, the paste gets a new one
        assert_eq!(image_bytes(&target, page, "Im1"), own);
        assert_eq!(image_bytes(&target, page, "Im1_c1"), image);
    }
}

#[test]
fn undoing_pastes_leaves_nothing_in_the_file_and_redo_draws_them_again() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    let image = image_bytes(&source, 0, "Im1");
    let mut target = Document::open(&workspace, &pictures(2, 2)).expect("it opens");
    for page in [0, 0, 1] {
        target.paste_objects(page, &mut clip).expect("it pastes");
    }
    // the copy stays for as long as one page still uses it
    target.undo().expect("undo");
    target.undo().expect("undo");
    assert_eq!(heavy(&mut target), 4);
    assert_eq!(drawn(&mut target, 0), 4);
    target.undo().expect("undo");
    assert_eq!(heavy(&mut target), 2, "only what the file had");
    assert_eq!(content(&mut target, 0), PICTURE);

    drop(clip); // redo needs neither the clip nor the source
    drop(source);
    for _ in 0..3 {
        target.redo().expect("redo");
    }
    assert_eq!(heavy(&mut target), 4);
    assert_eq!(drawn(&mut target, 0), 6);
    assert_eq!(drawn(&mut target, 1), 4);
    assert_eq!(image_bytes(&target, 0, "Im1_c1"), image);
    assert_eq!(image_bytes(&target, 1, "Im1_c1"), image);
}

#[test]
fn a_paste_is_redone_after_the_file_was_reloaded_in_between() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    let mut target = Document::open(&workspace, &pictures(2, 2)).expect("it opens");
    target.rotate_pages(&[0], 90).expect("a page operation");
    target.paste_objects(0, &mut clip).expect("it pastes");
    target.rotate_pages(&[1], 90).expect("a page operation");
    for _ in 0..3 {
        target.undo().expect("undo");
    }
    assert_eq!(heavy(&mut target), 2);
    for _ in 0..3 {
        target.redo().expect("redo");
    }
    assert_eq!(heavy(&mut target), 4);
    assert_eq!(drawn(&mut target, 0), 4);
    // and back down again, through the reloaded file
    for _ in 0..3 {
        target.undo().expect("undo");
    }
    assert_eq!(heavy(&mut target), 2);
}

#[test]
fn a_batch_of_pastes_is_undone_and_redone_with_its_resources() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    let mut target = Document::open(&workspace, &pictures(1, 2)).expect("it opens");
    let trial = target.begin_trial().expect("a trial");
    target.paste_objects(0, &mut clip).expect("it pastes");
    target.paste_objects(0, &mut clip).expect("it pastes");
    assert!(target.keep_trial(trial).expect("kept"));
    target.undo().expect("undo");
    assert_eq!(heavy(&mut target), 2);
    target.redo().expect("redo");
    assert_eq!(heavy(&mut target), 4);
    assert_eq!(drawn(&mut target, 0), 6);
}

#[test]
fn a_paste_that_fails_leaves_no_resource_behind() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    clip.body = b"/Im1 gs".to_vec(); // names nothing it draws
    let mut target = Document::open(&workspace, &pictures(1, 2)).expect("it opens");
    assert!(target.paste_objects(0, &mut clip).is_err());
    assert_eq!(heavy(&mut target), 2);
    assert_eq!(content(&mut target, 0), PICTURE);
}

#[test]
fn a_source_that_changed_since_the_copy_is_not_mistaken_for_it() {
    let (_workspace, mut document) = open(&pictures(2, 1));
    let mut clip = copy_both(&mut document, 0);
    let copied = image_bytes(&document, 0, "Im1");
    // one byte of the original, under the same object number and the same name
    let changed = {
        let shared = document.file().shared();
        let mut file = shared.borrow_mut();
        let stream = file
            .objects
            .values_mut()
            .filter_map(|object| object.as_stream_mut().ok())
            .find(|stream| stream.content == copied)
            .expect("the image");
        stream.content[HEAVY - 1] ^= 1;
        stream.content.clone()
    };
    document.paste_objects(0, &mut clip).expect("it pastes");
    assert_eq!(image_bytes(&document, 0, "Im1"), changed);
    assert_eq!(image_bytes(&document, 0, "Im1_c1"), copied);
    assert_eq!(heavy(&mut document), 3, "the font is still the same one");
}

#[test]
fn a_font_that_differs_only_in_its_program_is_another_font() {
    let (_workspace, mut document) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut document, 0);
    {
        // deep behind the font dictionary: /FontDescriptor, then /FontFile2
        let image = image_bytes(&document, 0, "Im1");
        let shared = document.file().shared();
        let mut file = shared.borrow_mut();
        file.objects
            .values_mut()
            .filter_map(|object| object.as_stream_mut().ok())
            .find(|stream| stream.content.len() == HEAVY && stream.content != image)
            .expect("the font program")
            .content[0] ^= 1;
    }
    document.paste_objects(0, &mut clip).expect("it pastes");
    assert!(content(&mut document, 0).contains("/F1_c1"));
    assert_eq!(heavy(&mut document), 3);
}

#[test]
fn the_source_page_may_be_deleted_and_brought_back_before_the_paste() {
    // only page 1 uses the first file's image and font, so deleting it drops both
    let (workspace, mut document) = open(&pictures(1, 2));
    let other = PdfFile::open(&workspace, &pictures(1, 1)).expect("it opens");
    document.insert_pages_from(1, &other, &[0]).expect("pages");
    let mut clip = copy_both(&mut document, 1);
    let image = image_bytes(&document, 1, "Im1");

    document.delete_pages(&[1]).expect("deleted");
    assert_eq!(heavy(&mut document), 2);
    document.paste_objects(0, &mut clip).expect("it pastes");
    assert_eq!(image_bytes(&document, 0, "Im1_c1"), image);
    assert_eq!(heavy(&mut document), 4);

    // the page back again: the paste finds the original on it
    document.undo().expect("undo the paste");
    document.undo().expect("undo the deletion");
    document.paste_objects(0, &mut clip).expect("it pastes");
    assert_eq!(image_bytes(&document, 0, "Im1_c1"), image);
    assert_eq!(heavy(&mut document), 4);
    assert_eq!(drawn(&mut document, 0), 4);
}

#[test]
fn editing_one_paste_leaves_the_original_and_the_other_paste_alone() {
    let (_workspace, mut document) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut document, 0);
    let image = image_bytes(&document, 0, "Im1");
    document.paste_objects(0, &mut clip).expect("it pastes");
    document.paste_objects(0, &mut clip).expect("it pastes");
    let before = document.editor(0).expect("the page").objects().to_vec();
    document
        .edit(0, |editor| {
            editor.set_opacity(2, 0.5)?;
            editor.delete_object(3)
        })
        .expect("one paste is edited");
    let after = document.editor(0).expect("the page").objects().to_vec();
    assert_eq!(after.len(), 5);
    for (was, now) in [(0, 0), (1, 1), (4, 3), (5, 4)] {
        assert_eq!(before[was].kind(), after[now].kind());
        assert_eq!(before[was].state.ctm, after[now].state.ctm);
    }
    assert_eq!(image_bytes(&document, 0, "Im1"), image);
    assert_eq!(drawn(&mut document, 0), 5);
}

#[test]
fn a_page_that_shares_its_resources_sees_what_was_pasted_on_the_other() {
    let (workspace, mut source) = open(&pictures(1, 1));
    let mut clip = copy_both(&mut source, 0);
    let mut target = Document::open(&workspace, &file_of(2)).expect("it opens");
    {
        let ids = [0, 1].map(|page| target.file().page_id(page).expect("a page"));
        let shared = target.file().shared();
        let mut file = shared.borrow_mut();
        let resources = file.add_object(lopdf::Dictionary::new());
        for id in ids {
            let page = file.get_dictionary_mut(id).expect("a page");
            page.set("Resources", lopdf::Object::Reference(resources));
        }
    }
    target.editor(1).expect("an editor from before the paste");
    target.paste_objects(0, &mut clip).expect("it pastes");
    target.paste_objects(1, &mut clip).expect("it pastes");
    assert_eq!(target.editor(1).expect("the page").objects().len(), 3);
    assert_eq!(heavy(&mut target), 2);
    // the entry belongs to the first paste, so undoing the second keeps it
    target.undo().expect("undo");
    assert_eq!(drawn(&mut target, 0), 3);
    target.undo().expect("undo");
    assert_eq!(heavy(&mut target), 0);
}

#[test]
fn a_copied_resource_is_freed_with_the_last_clip_that_holds_it() {
    let (_workspace, mut document) = open(&pictures(1, 1));
    let clip = copy_both(&mut document, 0);
    let holders: Vec<_> = clip
        .resources
        .iter()
        .filter_map(|resource| resource.source.as_ref()?.holder())
        .map(Rc::downgrade)
        .collect();
    assert_eq!(holders.len(), 2);
    let second = clip.clone();
    drop(clip);
    assert!(holders.iter().all(|holder| holder.strong_count() == 1));
    drop(second);
    assert!(holders.iter().all(|holder| holder.strong_count() == 0));

    // pasting keeps no hold on it either
    let mut clip = copy_both(&mut document, 0);
    document.paste_objects(0, &mut clip).expect("it pastes");
    for resource in &clip.resources {
        let holder = resource.source.as_ref().and_then(|source| source.holder());
        assert_eq!(holder.map(Rc::strong_count), Some(1));
    }
}

// ------------------------------------------------------------- one stream on two pages

#[test]
fn pages_that_share_a_content_stream_do_not_undo_each_other_s_edits() {
    let (_workspace, mut document) = open(&file_of(2));
    {
        let ids = [0, 1].map(|page| document.file().page_id(page).expect("a page"));
        let shared = document.file().shared();
        let mut file = shared.borrow_mut();
        let contents = file
            .get_dictionary(ids[0])
            .and_then(|page| page.get(b"Contents"))
            .cloned()
            .expect("contents");
        let page = file.get_dictionary_mut(ids[1]).expect("a page");
        page.set("Contents", contents);
    }
    document.editor(1).expect("page 2 is read before the edit");
    let start = content(&mut document, 0);
    let versions = [0, 1].map(|page| document.page_version(page));
    for (page, drawn) in [(0, b"1 1 5 5 re f"), (1, b"2 2 5 5 re f")] {
        document
            .edit(page, |editor| editor.append(drawn))
            .expect("the edit runs");
    }
    for (page, version) in versions.into_iter().enumerate() {
        // both pages changed twice, so a picture of either is out of date
        assert_eq!(document.page_version(page).page, version.page + 2);
        let now = content(&mut document, page);
        assert!(now.contains("1 1 5 5 re"), "page 1's edit is lost: {now}");
        assert!(now.contains("2 2 5 5 re"), "{now}");
    }
    let end = content(&mut document, 0);
    document.undo().expect("undo");
    assert!(content(&mut document, 0).contains("1 1 5 5 re"));
    document.undo().expect("undo");
    assert_eq!(content(&mut document, 0), start);
    assert_eq!(content(&mut document, 1), start);
    document.redo().expect("redo");
    document.redo().expect("redo");
    assert_eq!(content(&mut document, 0), end);
    assert_eq!(content(&mut document, 1), end);
}

// ------------------------------------------------------- adding text and images, and back

/// How many font programs and how many images a saved copy of the document holds.
fn embedded(document: &mut Document) -> (usize, usize) {
    let data = document.to_bytes().expect("the document saves");
    let (_, saved) = open(&data);
    let shared = saved.file().shared();
    let file = shared.borrow();
    let streams = || {
        file.objects
            .values()
            .filter_map(|object| object.as_stream().ok())
    };
    let fonts = streams()
        .filter(|stream| stream.dict.has(b"Length1"))
        .count();
    let images = streams()
        .filter(|stream| {
            stream
                .dict
                .get(b"Subtype")
                .and_then(|name| name.as_name())
                .ok()
                == Some(b"Image")
        })
        .count();
    (fonts, images)
}

/// How many objects a saved copy of the document holds.
fn saved_objects(document: &mut Document) -> usize {
    let data = document.to_bytes().expect("the document saves");
    let (_, saved) = open(&data);
    let shared = saved.file().shared();
    let file = shared.borrow();
    file.objects.len()
}

fn placed(x: f64, y: f64) -> Placement {
    Placement {
        origin: Point::new(x, y),
        right: Point::new(1.0, 0.0),
        up: Point::new(0.0, 1.0),
    }
}

/// Add text in a font built here, embedding it the way the window and the tools do.
fn add_word(document: &mut Document, page: usize, word: &str) -> pdftouch_doc::Result<()> {
    let font = ttf::font(&ttf::Builder {
        chars: "ABHi".chars().collect(),
        ..ttf::Builder::default()
    });
    let handle = document.file().embed_font(&font).expect("embedded");
    document.edit(page, |editor| {
        insert::add_text(
            editor,
            handle,
            word,
            12.0,
            Rgb::new(0.0, 0.0, 0.0),
            &placed(20.0, 50.0),
        )
    })?;
    Ok(())
}

fn add_picture(document: &mut Document, page: usize) {
    let jpeg = encode_jpeg(4, 4, &[200u8; 48], 96.0, 90).expect("a JPEG");
    let image = load_image(&jpeg).expect("loaded");
    let handle = document.file().embed_image(&image).expect("embedded");
    document
        .edit(page, |editor| {
            insert::add_image(editor, handle, &placed(30.0, 30.0), 20.0, 20.0)
        })
        .expect("added");
}

#[test]
fn undoing_added_text_and_images_takes_them_out_of_the_file() {
    let (_workspace, mut document) = open(&file_of(1));
    let size = document.to_bytes().expect("saves").len();
    add_word(&mut document, 0, "Hi").expect("added");
    add_picture(&mut document, 0);
    assert_eq!(embedded(&mut document), (1, 1));
    let full = document.to_bytes().expect("saves").len();
    let text = content(&mut document, 0);

    document.undo().expect("undo");
    assert_eq!(embedded(&mut document), (1, 0));
    document.undo().expect("undo");
    assert_eq!(embedded(&mut document), (0, 0));
    let empty = document.to_bytes().expect("saves").len();
    assert!(empty < size + 300, "{empty} from {size}");

    for _ in 0..2 {
        document.redo().expect("redo");
    }
    assert_eq!(embedded(&mut document), (1, 1));
    assert_eq!(drawn(&mut document, 0), 3);
    assert_eq!(content(&mut document, 0), text);
    let again = document.to_bytes().expect("saves").len();
    assert!(again.abs_diff(full) < 100, "{again} from {full}");

    // and round once more
    for _ in 0..2 {
        document.undo().expect("undo");
    }
    assert_eq!(embedded(&mut document), (0, 0));
}

#[test]
fn a_font_two_added_texts_share_stays_while_one_of_them_does() {
    let (_workspace, mut document) = open(&file_of(2));
    add_word(&mut document, 0, "Hi").expect("added");
    let one = saved_objects(&mut document);
    add_word(&mut document, 1, "AB").expect("added");
    assert_eq!(embedded(&mut document), (1, 0));
    let both = saved_objects(&mut document);
    document.undo().expect("undo");
    assert_eq!(embedded(&mut document), (1, 0));
    assert_eq!(drawn(&mut document, 0), 2);
    document.redo().expect("redo");
    assert_eq!(embedded(&mut document), (1, 0));
    assert_eq!(drawn(&mut document, 1), 2);
    assert_eq!(saved_objects(&mut document), both, "no second copy");
    // both gone, then both back: still one font
    document.undo().expect("undo");
    document.undo().expect("undo");
    assert_eq!(embedded(&mut document), (0, 0));
    assert!(saved_objects(&mut document) < one);
    document.redo().expect("redo");
    document.redo().expect("redo");
    assert_eq!(embedded(&mut document), (1, 0));
    assert_eq!(saved_objects(&mut document), both);
    assert_eq!(drawn(&mut document, 0), 2);
    assert_eq!(drawn(&mut document, 1), 2);
    // a later text finds the redone font
    add_word(&mut document, 0, "BA").expect("added");
    assert_eq!(embedded(&mut document), (1, 0));
}

#[test]
fn text_that_cannot_be_added_leaves_no_font_behind() {
    let (_workspace, mut document) = open(&file_of(1));
    assert!(add_word(&mut document, 0, "xyz").is_err());
    assert_eq!(embedded(&mut document), (0, 0));
    assert!(!document.can_undo());
}

#[test]
fn an_added_image_is_still_drawn_after_undo_and_redo_across_a_page_operation() {
    let (_workspace, mut document) = open(&file_of(2));
    add_picture(&mut document, 0);
    document.rotate_pages(&[0], 90).expect("rotated");
    for _ in 0..2 {
        for _ in 0..2 {
            document.undo().expect("undo");
        }
        assert_eq!(embedded(&mut document), (0, 0));
        for _ in 0..2 {
            document.redo().expect("redo");
        }
        assert_eq!(embedded(&mut document), (0, 1));
        assert_eq!(drawn(&mut document, 0), 2);
    }
}

#[test]
fn a_batch_of_added_objects_is_undone_and_redone_with_its_resources() {
    let (_workspace, mut document) = open(&file_of(1));
    let trial = document.begin_trial().expect("a trial");
    add_word(&mut document, 0, "Hi").expect("added");
    add_picture(&mut document, 0);
    assert!(document.keep_trial(trial).expect("kept"));
    document.undo().expect("undo");
    assert_eq!(embedded(&mut document), (0, 0));
    document.redo().expect("redo");
    assert_eq!(embedded(&mut document), (1, 1));
    assert_eq!(drawn(&mut document, 0), 3);
}
