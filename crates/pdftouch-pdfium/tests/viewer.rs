//! What PDFium shows, and whether the interpreter agrees with it.
//!
//! The first invariant is checked here on real PDFium: for every file these tests build,
//! the kinds the interpreter finds have to be the same list, in the same order, as the
//! kinds PDFium reports — that is what makes a page editable.
//!
//! Every file is built here in code; nothing is read from disk but `pdfium.dll`, which
//! `vendor/` holds. Without that library the tests say so and pass, so a checkout without
//! the DLL is not a failing build.

use std::sync::OnceLock;

use pdftouch_core::clipboard::{Moved, free_from_clips};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;
use pdftouch_doc::Document;
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{PdfFile, PdfWorkspace};
use pdftouch_pdfium::{MAX_OVERLAYS, PdfiumViewer, fallback_layout, load_library};

/// The library, bound once for the whole test binary (PDFium keeps global state).
fn library() -> Option<&'static pdfium_render::prelude::Pdfium> {
    static PDFIUM: OnceLock<Option<pdfium_render::prelude::Pdfium>> = OnceLock::new();
    PDFIUM.get_or_init(|| load_library().ok()).as_ref()
}

/// Say the library is missing, once per test, and let the test pass.
macro_rules! pdfium {
    () => {
        match library() {
            Some(pdfium) => pdfium,
            None => {
                eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
                return;
            }
        }
    };
}

// --------------------------------------------------------------------- building files

/// A content stream that draws one path, one piece of text and one inline image.
const MIXED: &str = concat!(
    "0 0 1 RG 10 10 m 60 60 l S\n",
    "BT /F1 12 Tf 20 70 Td (hello) Tj ET\n",
    "q 20 0 0 20 100 20 cm BI /W 2 /H 2 /CS /G /BPC 8 ID \x01\x02\x03\x04 EI Q\n",
);

/// A file of `count` pages, each drawing a path, text and an image.
fn file_of(count: usize) -> Vec<u8> {
    file_showing(count, MIXED)
}

/// A file of `count` pages with this content; `/F1` is Helvetica.
fn file_showing(count: usize, content: &str) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::new();
    for _ in 0..count {
        let content = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            content.as_bytes().to_vec(),
        )));
        let mut font = lopdf::Dictionary::new();
        font.set("Type", lopdf::Object::Name(b"Font".to_vec()));
        font.set("Subtype", lopdf::Object::Name(b"Type1".to_vec()));
        font.set("BaseFont", lopdf::Object::Name(b"Helvetica".to_vec()));
        let font_id = doc.add_object(lopdf::Object::Dictionary(font));
        let mut fonts = lopdf::Dictionary::new();
        fonts.set("F1", lopdf::Object::Reference(font_id));
        let mut resources = lopdf::Dictionary::new();
        resources.set("Font", lopdf::Object::Dictionary(fonts));
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set("Contents", lopdf::Object::Reference(content));
        page.set("Resources", lopdf::Object::Dictionary(resources));
        page.set(
            "MediaBox",
            pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
        );
        page_ids.push(doc.add_object(lopdf::Object::Dictionary(page)));
    }
    let mut tree = lopdf::Dictionary::new();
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
    let mut data = Vec::new();
    doc.save_to(&mut data).expect("the file is written");
    data
}

/// The kinds the interpreter finds on a page, in its own order.
fn interpreter_kinds(file: &PdfFile, page: usize) -> Vec<Kind> {
    file.editor(page)
        .expect("the page can be read")
        .objects()
        .iter()
        .map(|object| object.kind())
        .collect()
}

// --------------------------------------------------------------------- tests

#[test]
fn the_interpreter_and_pdfium_report_the_same_objects_in_the_same_order() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, &data, "");
    assert!(viewer.opened(), "pdfium opens the built file");
    let kinds = interpreter_kinds(&file, 0);
    let layout = viewer.layout(0, &file).clone();
    assert_eq!(layout.error, None, "the page could be read");
    assert_eq!(
        layout.kinds, kinds,
        "the first invariant: same kinds, same order"
    );
    assert_eq!(
        layout.kinds,
        vec![Kind::Path, Kind::Text, Kind::Image],
        "and they are the three objects the page draws"
    );
    assert_eq!(layout.bounds.len(), layout.kinds.len());
    assert!(
        viewer.editable(0, &kinds, &file),
        "so the page may be edited"
    );
}

#[test]
fn a_page_is_not_editable_while_the_two_lists_disagree() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, &data, "");
    assert!(
        !viewer.editable(0, &[Kind::Text, Kind::Path, Kind::Image], &file),
        "the same kinds in another order are not the same page"
    );
    assert!(
        !viewer.editable(0, &[Kind::Path, Kind::Text], &file),
        "and neither is a shorter list"
    );
}

#[test]
fn the_page_size_and_the_device_matrix_come_from_pdfium() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, &data, "");
    let layout = viewer.layout(0, &file).clone();
    assert_eq!(layout.size, (200.0, 100.0));
    let matrix = layout.to_device;
    assert!(
        (matrix.a - 1.0).abs() < 0.01 && (matrix.d + 1.0).abs() < 0.01,
        "page space is y-up, device space is y-down: {matrix:?}"
    );
    assert!(
        matrix.b.abs() < 0.01 && matrix.c.abs() < 0.01,
        "an unrotated page is not sheared: {matrix:?}"
    );
    assert!(
        (matrix.f - 100.0).abs() < 0.01,
        "the top of the page is the origin of the device: {matrix:?}"
    );
}

#[test]
fn a_rendered_page_has_the_asked_for_size_and_is_mostly_white() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, &data, "");
    let bitmap = viewer.render(0, 2.0, true, &file);
    assert_eq!((bitmap.width, bitmap.height), (400, 200));
    assert!(bitmap.stride >= bitmap.width * 3);
    assert_eq!(bitmap.data.len(), bitmap.stride * bitmap.height);
    let white = bitmap.data.iter().filter(|byte| **byte == 255).count();
    let ink = bitmap.data.len() - white;
    assert!(
        white > ink,
        "a page with three small objects is mostly white"
    );
    assert!(ink > 0, "but something was drawn");
}

#[test]
fn an_edit_of_one_page_is_shown_from_that_page_alone() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(3);
    let mut document =
        Document::open_with(&workspace, &data, "", PdfiumViewer::open(pdfium, &data, ""))
            .expect("the document opens");
    document
        .edit(1, |editor| editor.delete_object(0))
        .expect("the edit runs");
    let viewer = document.viewer();
    assert!(
        viewer.is_overlaid(1),
        "the edited page is loaded on its own"
    );
    assert!(!viewer.is_overlaid(0) && !viewer.is_overlaid(2));
    assert_eq!(viewer.overlay_count(), 1);
}

#[test]
fn the_edited_page_shows_the_edit_and_the_others_do_not_change() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(2);
    let mut document =
        Document::open_with(&workspace, &data, "", PdfiumViewer::open(pdfium, &data, ""))
            .expect("the document opens");
    let before = {
        let file = document.file();
        let kinds = interpreter_kinds(file, 0);
        kinds.len()
    };
    document
        .edit(0, |editor| editor.delete_object(0))
        .expect("the edit runs");
    let kinds = interpreter_kinds(document.file(), 0);
    assert_eq!(kinds.len(), before - 1, "the interpreter sees one less");
    let layout = {
        let (viewer, file) = document.viewer_and_file();
        viewer.layout(0, file).clone()
    };
    assert_eq!(
        layout.kinds, kinds,
        "and so does PDFium, from the overlay — the first invariant after an edit"
    );
    let other = {
        let (viewer, file) = document.viewer_and_file();
        viewer.layout(1, file).clone()
    };
    assert_eq!(
        other.kinds,
        vec![Kind::Path, Kind::Text, Kind::Image],
        "the page that was not edited is untouched"
    );
}

/// Move objects out of the clip that frames them; the page has to look exactly like
/// `expected`, content written by hand with those objects outside the clip at their own place.
#[test]
fn an_object_moved_out_of_its_clip_keeps_its_place_in_the_stacking_order() {
    let pdfium = pdfium!();
    let measured = concat!(
        "q 10 40 60 20 re W n BT /F1 12 Tf 1 0 0 1 15 45 Tm (alt) Tj ET Q ",
        "0.9 g 12 20 150 30 re f 0 g BT /F1 12 Tf 1 0 0 1 80 45 Tm (ust) Tj ET",
    );
    // the clip is shared: one sibling before the moved one, and one after it that it cuts
    let nested = concat!(
        "0.5 0 0 0.5 0 0 cm q 1 0 0 rg q 20 20 100 100 re W n 0 0 1 RG 4 w ",
        "25 25 60 60 re f 30 30 40 40 re B 0 1 0 rg 50 50 300 40 re B Q 90 60 200 90 re f Q",
    );
    // the freed text is in the middle of one text object, among others that keep their clip
    let texts = concat!(
        "q 10 40 60 20 re W n BT /F1 12 Tf 14 TL 1 0 0 rg 1 0 0 1 12 45 Tm (abc) Tj ",
        "0 0 1 rg 1 0 0 1 20 45 Tm (def) Tj 1 0 0 1 30 58 Tm T* (ghijklmnopq) Tj ET Q ",
        "0.5 g 90 40 10 20 re f",
    );
    let page_level = "10 10 50 50 re W n 1 0 0 rg 15 15 20 20 re f 0 0 1 rg 30 5 60 40 re f";
    let cases: [(&str, &[usize], &str); 5] = [
        (
            measured,
            &[0],
            concat!(
                "BT /F1 12 Tf 1 0 0 1 75 45 Tm (alt) Tj ET ",
                "0.9 g 12 20 150 30 re f 0 g BT /F1 12 Tf 1 0 0 1 80 45 Tm (ust) Tj ET",
            ),
        ),
        (
            measured,
            &[0, 1],
            concat!(
                "BT /F1 12 Tf 1 0 0 1 75 45 Tm (alt) Tj ET ",
                "0.9 g 72 20 150 30 re f 0 g BT /F1 12 Tf 1 0 0 1 80 45 Tm (ust) Tj ET",
            ),
        ),
        (
            nested,
            &[1],
            concat!(
                "0.5 0 0 0.5 0 0 cm 1 0 0 rg 0 0 1 RG 4 w ",
                "q 20 20 100 100 re W n 25 25 60 60 re f Q 150 30 40 40 re B ",
                "q 20 20 100 100 re W n 0 1 0 rg 50 50 300 40 re B Q 90 60 200 90 re f",
            ),
        ),
        (
            texts,
            &[1],
            concat!(
                "q 10 40 60 20 re W n BT /F1 12 Tf 1 0 0 rg 1 0 0 1 12 45 Tm (abc) Tj ET Q ",
                "0 0 1 rg BT /F1 12 Tf 1 0 0 1 80 45 Tm (def) Tj ET ",
                "q 10 40 60 20 re W n BT /F1 12 Tf 1 0 0 1 30 44 Tm (ghijklmnopq) Tj ET Q ",
                "0.5 g 90 40 10 20 re f",
            ),
        ),
        (
            page_level,
            &[0],
            "1 0 0 rg 75 15 20 20 re f 10 10 50 50 re W n 0 0 1 rg 30 5 60 40 re f",
        ),
    ];
    for (content, chosen, expected) in cases {
        let workspace = PdfWorkspace::new();
        let data = file_showing(1, content);
        let viewer = PdfiumViewer::open(pdfium, &data, "");
        let mut document =
            Document::open_with(&workspace, &data, "", viewer).expect("the document opens");
        let (before, unmoved) = {
            let (viewer, file) = document.viewer_and_file();
            let layout = viewer.layout(0, file).clone();
            (layout, viewer.render(0, 2.0, false, file))
        };
        let bytes = document.editor(0).expect("a page").data().to_vec();
        let ((), _) = document
            .edit(0, |editor| {
                let mut moved = Vec::new();
                for &index in chosen {
                    editor.transform_object(index, Matrix::translate(60.0, 0.0))?;
                    let was = before.bounds[index];
                    let now = [was[0] + 60.0, was[1], was[2] + 60.0, was[3]];
                    moved.push(Moved { index, was, now });
                }
                assert_eq!(free_from_clips(editor, &moved)?, chosen, "{content}");
                Ok(())
            })
            .expect("the edit runs");

        let kinds = interpreter_kinds(document.file(), 0);
        let (viewer, file) = document.viewer_and_file();
        let after = viewer.layout(0, file).clone();
        assert_eq!(after.kinds, kinds, "the first invariant: {content}");
        assert_eq!(after.kinds, before.kinds, "{content}");
        for (index, (was, now)) in before.bounds.iter().zip(&after.bounds).enumerate() {
            let dx = if chosen.contains(&index) { 60.0 } else { 0.0 };
            assert!(
                (now[0] - was[0] - dx).abs() < 0.01 && (now[1] - was[1]).abs() < 0.01,
                "object {index} of {content}: {was:?} {now:?}"
            );
        }
        let shown = viewer.render(0, 2.0, false, file);
        let wanted_data = file_showing(1, expected);
        let wanted_file = PdfFile::open(&workspace, &wanted_data).expect("the file opens");
        let wanted =
            PdfiumViewer::open(pdfium, &wanted_data, "").render(0, 2.0, false, &wanted_file);
        assert!(shown == wanted, "looks different: {content}");
        assert!(shown != unmoved, "nothing moved: {content}");

        document.undo().expect("undone");
        assert_eq!(document.editor(0).expect("a page").data(), bytes);
    }
}

/// The file with widths for its font, which a text with followers needs to be moved.
fn with_widths(data: &[u8]) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(data).expect("the built file loads");
    for object in doc.objects.values_mut() {
        if let Ok(font) = object.as_dict_mut()
            && font.has(b"BaseFont")
        {
            font.set("FirstChar", 32);
            font.set("LastChar", 126);
            font.set("Widths", vec![lopdf::Object::Integer(500); 95]);
        }
    }
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("the file is written");
    out
}

/// How far the most different colour value of two pictures of the same size is apart.
fn worst_difference(one: &pdftouch_pdfium::Bitmap, other: &pdftouch_pdfium::Bitmap) -> u8 {
    assert_eq!(one.data.len(), other.data.len());
    let pairs = one.data.iter().zip(&other.data);
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
}

#[test]
fn repeated_edits_look_like_nested_ones_and_undo_byte_for_byte() {
    let pdfium = pdfium!();
    let content = concat!(
        "0 0 1 rg 1 0 0 RG 5 5 30 20 re B ",
        "BT /F1 12 Tf 20 70 Td (alone) Tj ET ",
        "BT /F1 12 Tf 90 70 Td (led) Tj ( by) Tj 0 -14 Td (more) Tj ET ",
        "0.5 g 30 15 40 10 re f",
    );
    let steps = [
        Matrix::translate(10.0, 5.0),
        Matrix::rotate(10.0),
        Matrix::translate(12.5, -2.25),
        Matrix::scale(1.25, 0.75),
        Matrix::translate(0.3, 0.7),
    ];
    let workspace = PdfWorkspace::new();
    let start = with_widths(&file_showing(1, content));
    let all = 0..6;
    let mut document = Document::open_with(
        &workspace,
        &start,
        "",
        PdfiumViewer::open(pdfium, &start, ""),
    )
    .expect("the document opens");
    // the same edits, each in a newly opened file: nothing is the editor's own there
    let mut reference = start.clone();
    let mut sizes = Vec::new();
    let mut contents = vec![document.editor(0).expect("a page").data().to_vec()];
    for (round, step) in steps.iter().enumerate() {
        let shift = |editor: &mut pdftouch_core::editor::PageEditor<_>| {
            editor.batch(|editor| {
                all.clone()
                    .try_for_each(|index| editor.transform_object(index, *step))
            })
        };
        document.edit(0, shift).expect("the edit runs");
        contents.push(document.editor(0).expect("a page").data().to_vec());
        sizes.push(contents[round + 1].len());

        let mut nested = Document::open_with(
            &workspace,
            &reference,
            "",
            PdfiumViewer::open(pdfium, &reference, ""),
        )
        .expect("the document opens");
        nested.edit(0, shift).expect("the edit runs");
        reference = nested.to_bytes().expect("it is written");

        let kinds = interpreter_kinds(document.file(), 0);
        let (viewer, file) = document.viewer_and_file();
        assert_eq!(viewer.layout(0, file).kinds, kinds, "the first invariant");
        let shown = viewer.render(0, 2.0, false, file);
        let (viewer, file) = nested.viewer_and_file();
        assert_eq!(viewer.layout(0, file).kinds, kinds);
        let wanted = viewer.render(0, 2.0, false, file);
        let apart = worst_difference(&shown, &wanted);
        assert!(apart == 0, "round {round}: {apart}");
    }
    assert!(sizes[4] < sizes[0] + 6 * 70, "{sizes:?}");
    for was in contents.iter().rev().skip(1) {
        document.undo().expect("undone");
        assert_eq!(document.editor(0).expect("a page").data(), was);
    }
}

#[test]
fn an_image_moved_again_and_again_looks_like_one_drawn_there() {
    // PDFium snaps a turned image to whole pixels, so the last decimals show: it is compared
    // with the exact matrix, not with nested wrappers, which are rounded at every step.
    // The first move is written with six decimals, so it is one that needs no more
    let pdfium = pdfium!();
    let image = "BI /W 2 /H 2 /CS /G /BPC 8 ID \x01\x50\x03\x74 EI";
    let drawn = |m: Matrix| {
        let [a, b, c, d, e, f] = m.values();
        format!("q {a:.10} {b:.10} {c:.10} {d:.10} {e:.10} {f:.10} cm {image} Q")
    };
    let start = Matrix::new(32.0, 0.0, 0.0, 20.0, 50.0, 10.0);
    let steps = [
        Matrix::translate(8.0, 5.0),
        Matrix::rotate(10.0),
        Matrix::translate(12.5, -2.25),
        Matrix::scale(1.25, 0.75),
        Matrix::translate(0.3, 0.7),
    ];
    let workspace = PdfWorkspace::new();
    let data = file_showing(1, &drawn(start));
    let viewer = PdfiumViewer::open(pdfium, &data, "");
    let mut document =
        Document::open_with(&workspace, &data, "", viewer).expect("the document opens");
    let mut place = start;
    for step in steps {
        place = place.then(step);
        document
            .edit(0, |editor| editor.transform_object(0, step))
            .expect("the edit runs");
        let (viewer, file) = document.viewer_and_file();
        let shown = viewer.render(0, 2.0, false, file);
        let wanted_data = file_showing(1, &drawn(place));
        let wanted_file = PdfFile::open(&workspace, &wanted_data).expect("the file opens");
        let wanted =
            PdfiumViewer::open(pdfium, &wanted_data, "").render(0, 2.0, false, &wanted_file);
        assert!(shown == wanted, "looks different at {place:?}");
    }
}

#[test]
fn a_second_opacity_replaces_the_first() {
    let pdfium = pdfium!();
    let content = "0 0 1 rg 5 5 60 40 re f BT /F1 24 Tf 20 20 Td (abc) Tj 0 30 Td (def) Tj ET";
    let workspace = PdfWorkspace::new();
    let start = file_showing(1, content);
    let open = |data: &[u8]| {
        Document::open_with(&workspace, data, "", PdfiumViewer::open(pdfium, data, ""))
            .expect("the document opens")
    };
    let set = |document: &mut Document<PdfiumViewer>, alpha: f64| {
        for index in 0..2 {
            document
                .edit(0, |editor| editor.set_opacity(index, alpha))
                .expect("the edit runs");
        }
    };
    let mut document = open(&start);
    set(&mut document, 0.2);
    let size = document.editor(0).expect("a page").data().len();
    let mut nested = open(&document.to_bytes().expect("it is written"));
    set(&mut document, 0.6);
    set(&mut nested, 0.6);
    assert_eq!(document.editor(0).expect("a page").data().len(), size);
    assert!(nested.editor(0).expect("a page").data().len() > size);
    let (viewer, file) = document.viewer_and_file();
    let shown = viewer.render(0, 2.0, false, file);
    let (viewer, file) = nested.viewer_and_file();
    assert!(shown == viewer.render(0, 2.0, false, file));
    let mut alone = open(&start);
    set(&mut alone, 0.6);
    let (viewer, file) = alone.viewer_and_file();
    assert!(shown == viewer.render(0, 2.0, false, file));
}

#[test]
fn a_page_operation_drops_every_overlay() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(3);
    let mut document =
        Document::open_with(&workspace, &data, "", PdfiumViewer::open(pdfium, &data, ""))
            .expect("the document opens");
    document
        .edit(1, |editor| editor.delete_object(0))
        .expect("the edit runs");
    assert_eq!(document.viewer().overlay_count(), 1);
    document
        .insert_blank(0, BlankPage::of_size(200.0, 100.0), 1)
        .expect("the page is added");
    assert_eq!(
        document.viewer().overlay_count(),
        0,
        "page indices moved, so nothing loaded on its own is still valid"
    );
    assert!(document.viewer().opened(), "the whole file was reloaded");
}

#[test]
fn past_the_overlay_cap_the_whole_file_is_reloaded() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let pages = MAX_OVERLAYS + 2;
    let data = file_of(pages);
    let mut document =
        Document::open_with(&workspace, &data, "", PdfiumViewer::open(pdfium, &data, ""))
            .expect("the document opens");
    for page in 0..pages {
        document
            .edit(page, |editor| editor.delete_object(0))
            .expect("the edit runs");
    }
    assert!(
        document.viewer().overlay_count() <= MAX_OVERLAYS,
        "the cap holds"
    );
    // the edit that found no room reloaded the whole file and dropped every overlay; the
    // pages edited after it start collecting overlays again
    let last = MAX_OVERLAYS;
    assert!(
        !document.viewer().is_overlaid(last),
        "the page past the cap was shown from the reloaded file"
    );
    assert_eq!(document.viewer().overlay_count(), pages - 1 - MAX_OVERLAYS);
    let kinds = interpreter_kinds(document.file(), last);
    let (viewer, file) = document.viewer_and_file();
    assert_eq!(
        viewer.layout(last, file).kinds,
        kinds,
        "and it still shows what the interpreter sees"
    );
}

#[test]
fn a_file_pdfium_will_not_open_is_shown_blank_and_read_only() {
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, b"this is not a PDF", "");
    assert!(!viewer.opened(), "pdfium refuses it");
    let layout = viewer.layout(0, &file).clone();
    assert!(layout.error.is_some(), "the page says why it is blank");
    assert_eq!(
        layout.size,
        (200.0, 100.0),
        "but it takes up the right room"
    );
    assert!(layout.kinds.is_empty(), "nothing is selectable");
    assert!(!viewer.editable(0, &[], &file), "not even an empty page");
    let bitmap = viewer.render(0, 1.0, true, &file);
    assert_eq!((bitmap.width, bitmap.height), (200, 100));
    assert!(
        bitmap.data.iter().all(|byte| *byte == 255),
        "a page that cannot be drawn is white"
    );
}

#[test]
fn the_fallback_layout_turns_the_page_the_way_rotate_says() {
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let file = PdfFile::open(&workspace, &data).expect("the file opens");
    assert_eq!(fallback_layout(&file, 0).size, (200.0, 100.0));
    file.rotate_pages(&[0], 90).expect("the page turns");
    let turned = fallback_layout(&file, 0);
    assert_eq!(turned.size, (100.0, 200.0), "a turned page is taller");
    assert_eq!(
        (turned.to_device.a, turned.to_device.b),
        (0.0, 1.0),
        "and the map turns with it"
    );
}

#[test]
fn the_pixels_come_as_red_green_blue_in_that_order() {
    // the interface turns the bytes into a texture as they are, so a page that is painted
    // blue has to give 0, 0, 255 — not the blue, green, red PDFium's own format would give
    let pdfium = pdfium!();
    let workspace = PdfWorkspace::new();
    let data = file_of(1);
    let mut file = PdfFile::open(&workspace, &data).expect("the file opens");
    let mut editor = file.editor(0).expect("an editor");
    editor
        .append(b"0 0 1 rg 0 0 200 100 re f")
        .expect("a blue page");
    editor.commit();
    let painted = file.to_bytes().expect("the file is written");

    let file = PdfFile::open(&workspace, &painted).expect("the file opens");
    let mut viewer = PdfiumViewer::open(pdfium, &painted, "");
    let bitmap = viewer.render(0, 1.0, true, &file);
    let at = bitmap.stride * (bitmap.height / 2) + 3 * (bitmap.width / 2);
    assert_eq!(&bitmap.data[at..at + 3], &[0, 0, 255], "red, green, blue");
}

#[test]
fn a_search_finds_the_text_of_every_page_ignoring_letter_case() {
    let pdfium = pdfium!();
    let data = file_of(2);
    let viewer = PdfiumViewer::open(pdfium, &data, "");
    for page in 0..2 {
        let hits = viewer.find(page, "HELLO");
        assert_eq!(hits.len(), 1, "page {page}");
        let [left, bottom, right, top] = hits[0][0];
        // the text sits at (20, 70) on a 200 x 100 page
        assert!(
            left >= 19.0 && right > left && right < 80.0,
            "{left} {right}"
        );
        assert!(
            bottom >= 60.0 && top > bottom && top <= 100.0,
            "{bottom} {top}"
        );
    }
    assert!(viewer.find(0, "absent").is_empty());
    assert!(viewer.find(0, "").is_empty());
    assert!(
        viewer.find(9, "hello").is_empty(),
        "a page that is not there has no hits"
    );
}

#[test]
fn a_regular_expression_finds_the_same_place_as_the_plain_search() {
    use pdftouch_pdfium::{FindOptions, FindPattern};
    let pdfium = pdfium!();
    let data = file_of(1);
    let viewer = PdfiumViewer::open(pdfium, &data, "");
    let plain = viewer.find(0, "hello");
    let regex = FindOptions {
        regex: true,
        ..FindOptions::default()
    };
    let pattern = FindPattern::new("h.l+o", regex).unwrap();
    let hits = viewer.find_pattern(0, &pattern);
    assert_eq!(hits.len(), 1);
    let (a, b) = (plain[0][0], hits[0][0]);
    for at in 0..4 {
        assert!((a[at] - b[at]).abs() < 2.0, "{a:?} {b:?}");
    }
    let none = FindPattern::new("^$", regex).unwrap();
    assert!(
        viewer.find_pattern(0, &none).is_empty(),
        "empty matches are no hits"
    );
    assert!(viewer.find_pattern(9, &pattern).is_empty());
    let cased = FindOptions {
        match_case: true,
        ..FindOptions::default()
    };
    let upper = FindPattern::new("HELLO", cased).unwrap();
    assert!(
        viewer.find_pattern(0, &upper).is_empty(),
        "the page says hello"
    );
}
