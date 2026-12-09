//! Hostile files above the core: broken PDFs built in code with `lopdf`, pushed through the
//! file, page and document layers. The answer may be an error or a blank read-only page;
//! it may never be a panic.
//!
//! Every file is built here; nothing is read from disk.

use lopdf::{Dictionary, Object, ObjectId, Stream};
use pdftouch_core::editor::TextEdit;
use pdftouch_core::matrix::Matrix;
use pdftouch_doc::Document;
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{PdfFile, PdfWorkspace};

// --------------------------------------------------------------------- building files

fn name(text: &str) -> Object {
    Object::Name(text.as_bytes().to_vec())
}

fn numbers(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|v| Object::Real(*v as f32)).collect())
}

/// One page with `content`; `shape` may bend the document and the page dictionary before
/// the page is stored. Returns the saved bytes.
fn build(
    content: &[u8],
    shape: impl FnOnce(&mut lopdf::Document, &mut Dictionary, ObjectId),
) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Object::Stream(Stream::new(
        Dictionary::new(),
        content.to_vec(),
    )));
    let mut page = Dictionary::new();
    page.set("Type", name("Page"));
    page.set("Parent", Object::Reference(pages_id));
    page.set("Contents", Object::Reference(content_id));
    page.set("MediaBox", numbers(&[0.0, 0.0, 200.0, 100.0]));
    page.set("Resources", Object::Dictionary(Dictionary::new()));
    shape(&mut doc, &mut page, pages_id);
    let page_id = doc.add_object(Object::Dictionary(page));
    let mut tree = Dictionary::new();
    tree.set("Type", name("Pages"));
    tree.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    tree.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(tree));
    let mut catalog = Dictionary::new();
    catalog.set("Type", name("Catalog"));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("a built file saves");
    out
}

fn plain(content: &[u8]) -> Vec<u8> {
    build(content, |_, _, _| {})
}

// ----------------------------------------------------------------------- exercising

/// Use a file the way the program does: open, read every page, edit it, run page
/// operations, save, open the result. Errors are fine; panics are not.
fn exercise(data: &[u8]) {
    let workspace = PdfWorkspace::new();
    let Ok(file) = PdfFile::open(&workspace, data) else {
        return;
    };
    for page in 0..file.page_count().min(8) {
        let _ = file.page_boxes(page);
        let _ = file.page_boxes_effective(page);
        let _ = file.page_crop_box(page);
        let _ = file.page_rotation(page);
        let _ = file.surface(page);
        if let Ok(mut editor) = file.editor(page) {
            let count = editor.objects().len().min(64);
            for index in 0..count {
                let _ = editor.edit_text(index, &TextEdit::new().with_text("x"));
                let _ = editor.transform_object(index, Matrix::translate(5.0, 5.0));
                let _ = editor.transform_object(index, Matrix::scale(f64::NAN, 1.0));
                let _ = editor.transform_object(index, Matrix::translate(f64::INFINITY, 0.0));
                let _ = editor.set_opacity(index, f64::NAN);
                let _ = editor.delete_object(index);
            }
            editor.commit();
        }
        let _ = file.extract_pages(&[page]);
    }
    let _ = file.rotate_pages(&[0], 90);
    let _ = file.duplicate_page(0);
    let _ = file.insert_blank(0, BlankPage::of_size(100.0, 100.0), 1);
    let _ = file.delete_pages(&[0]);
    let _ = file.form_fields();
    let mut file = file;
    if let Ok(bytes) = file.to_bytes() {
        let _ = PdfFile::open(&workspace, &bytes);
    }
}

/// The same through the document layer, which keeps editors and undo steps.
fn exercise_document(data: &[u8]) {
    let workspace = PdfWorkspace::new();
    let Ok(mut document) = Document::open(&workspace, data) else {
        return;
    };
    for page in 0..document.page_count().min(8) {
        let _ = document.editor(page).map(|editor| editor.objects().len());
        let _ = document.edit(page, |editor| editor.delete_object(0));
    }
    let _ = document.insert_blank(0, BlankPage::of_size(100.0, 100.0), 1);
    let _ = document.undo();
    let _ = document.redo();
    let _ = document.to_bytes();
}

fn both(data: &[u8]) {
    exercise(data);
    exercise_document(data);
}

// ------------------------------------------------------------------ content streams

#[test]
fn a_cut_content_stream_never_panics() {
    let good: &[u8] =
        b"q 1 0 0 1 10 10 cm 0 0 1 RG 5 5 m 50 50 l S Q BT /F1 12 Tf 10 10 Td (Hello) Tj ET \
        BI /W 2 /H 2 /BPC 8 /CS /G ID \x01\x02\x03\x04 EI [1 2] 3 d << /A 1 >> gs";
    for cut in 0..good.len() {
        both(&plain(&good[..cut]));
    }
}

#[test]
fn unfinished_tokens_never_panic() {
    for content in [
        &b"("[..],
        b"(abc\\",
        b"<",
        b"<4",
        b"<<",
        b"<< /A",
        b"[",
        b"[1 2",
        b"/",
        b"/A#",
        b"/A#1",
        b"BI",
        b"BI /W 2 ID",
        b"BI /W 2 /H 2 ID \x00",
        b"BT",
        b"BT (x",
        b"ET ET ET",
        b"Q Q Q",
        b"q q q q",
        b"Tj",
        b"' \" TJ",
        b"1 0 0 rg 5 5 10",
        b"\x00\xff\xfe",
        b"",
    ] {
        both(&plain(content));
    }
}

#[test]
fn nan_and_enormous_numbers_never_panic() {
    for content in [
        &b"1e400 0 m 5 5 l S"[..],
        b"99999999999999999999999999 0 m 5 5 l S",
        b"-99999999999999999999999999 -1 m 1 1 l S",
        b"0 0 m 1e308 1e308 l S",
        b"1 0 0 1 1e308 1e308 cm 0 0 m 1 1 l S",
        b"0 0 0 0 0 0 cm 0 0 m 1 1 l S",
        b"1e-400 1e-400 m 1 1 l S",
        b"-0 -0 m -0 -0 l S",
        b"1 0 0 1 1e308 -1e308 cm BT /F1 1e308 Tf (x) Tj ET",
        b"BT /F1 0 Tf 0 Tc 0 Tw 0 Tz 0 TL (x) Tj ET",
        b"BT /F1 12 Tf 1e308 Tz 1e308 TL (x) ' ET",
        b"0 0 1e308 1e308 re f",
        b"..... -.-. +-+ 1..2 --3 m",
        b"2147483648 4294967296 18446744073709551616 m",
        b"[1e400] 0 d",
        b"1e400 w",
    ] {
        both(&plain(content));
    }
}

#[test]
fn a_content_stream_of_one_enormous_run_never_panics() {
    let many_q = b"q ".repeat(50_000);
    both(&plain(&many_q));
    let many_big_q = b"Q ".repeat(50_000);
    both(&plain(&many_big_q));
    let many_arrays = b"[".repeat(20_000);
    both(&plain(&many_arrays));
    let many_dicts = b"<<".repeat(20_000);
    both(&plain(&many_dicts));
}

// ------------------------------------------------------------------------ cycles

#[test]
fn a_page_tree_that_contains_itself_never_panics() {
    // The /Pages node lists itself among its own kids.
    let data = build(b"0 0 m 5 5 l S", |doc, _page, pages_id| {
        let mut tree = Dictionary::new();
        tree.set("Type", name("Pages"));
        tree.set("Kids", Object::Array(vec![Object::Reference(pages_id)]));
        tree.set("Count", Object::Integer(1));
        doc.objects.insert(pages_id, Object::Dictionary(tree));
    });
    both(&data);
}

#[test]
fn a_page_whose_parent_is_itself_never_panics() {
    // /Parent points at the page, so inherited keys loop for ever.
    let mut doc_bytes = None;
    let data = build(b"0 0 m 5 5 l S", |doc, page, _| {
        let id = (doc.max_id + 2, 0);
        page.set("Parent", Object::Reference(id));
        page.remove(b"MediaBox");
        page.remove(b"Resources");
        doc_bytes = Some(id);
    });
    assert!(doc_bytes.is_some());
    both(&data);
}

#[test]
fn two_pages_nodes_that_are_each_others_parent_never_panic() {
    let data = build(b"0 0 m 5 5 l S", |doc, page, pages_id| {
        let other = doc.new_object_id();
        let mut node = Dictionary::new();
        node.set("Type", name("Pages"));
        node.set("Parent", Object::Reference(pages_id));
        node.set("Kids", Object::Array(vec![Object::Reference(pages_id)]));
        doc.objects.insert(other, Object::Dictionary(node));
        page.set("Parent", Object::Reference(other));
        page.remove(b"MediaBox");
        page.remove(b"Resources");
    });
    both(&data);
}

#[test]
fn resources_that_refer_to_themselves_never_panic() {
    let data = build(b"/Fm0 Do /F1 12 Tf BT (x) Tj ET", |doc, page, _| {
        let id = doc.new_object_id();
        let mut resources = Dictionary::new();
        resources.set("Self", Object::Reference(id));
        resources.set("Font", Object::Reference(id));
        resources.set("XObject", Object::Reference(id));
        doc.objects.insert(id, Object::Dictionary(resources));
        page.set("Resources", Object::Reference(id));
    });
    both(&data);
}

#[test]
fn a_form_xobject_that_draws_itself_never_panics() {
    let data = build(b"q /Fm0 Do Q", |doc, page, _| {
        let id = doc.new_object_id();
        let mut xobjects = Dictionary::new();
        xobjects.set("Fm0", Object::Reference(id));
        let mut resources = Dictionary::new();
        resources.set("XObject", Object::Dictionary(xobjects));
        let mut dict = Dictionary::new();
        dict.set("Type", name("XObject"));
        dict.set("Subtype", name("Form"));
        dict.set("BBox", numbers(&[0.0, 0.0, 10.0, 10.0]));
        dict.set("Resources", Object::Dictionary(resources.clone()));
        doc.objects.insert(
            id,
            Object::Stream(Stream::new(dict, b"q /Fm0 Do Q 0 0 m 5 5 l S".to_vec())),
        );
        page.set("Resources", Object::Dictionary(resources));
    });
    both(&data);
}

#[test]
fn contents_that_list_themselves_never_panic() {
    let data = build(b"0 0 m 5 5 l S", |doc, page, _| {
        let id = doc.new_object_id();
        doc.objects
            .insert(id, Object::Array(vec![Object::Reference(id)]));
        page.set("Contents", Object::Reference(id));
    });
    both(&data);
    let data = build(b"0 0 m 5 5 l S", |doc, page, _| {
        let a = doc.new_object_id();
        let b = doc.new_object_id();
        doc.objects.insert(a, Object::Reference(b));
        doc.objects.insert(b, Object::Reference(a));
        page.set("Contents", Object::Reference(a));
        page.set("MediaBox", Object::Reference(a));
        page.set("Rotate", Object::Reference(b));
    });
    both(&data);
}

// ------------------------------------------------------------------------- nesting

#[test]
fn deeply_nested_arrays_and_dictionaries_never_panic() {
    for depth in [10_usize, 100, 1_000] {
        let data = build(b"0 0 m 5 5 l S", |_, page, _| {
            let mut value = Object::Integer(1);
            for _ in 0..depth {
                value = Object::Array(vec![value]);
            }
            // Dropping and saving a deep tree is itself recursive, so deeper ones are
            // written as bytes in the next test.
            page.set("Deep", value);
        });
        both(&data);
    }
}

#[test]
fn deep_nesting_written_as_bytes_never_panics() {
    // Hand-written file: the page dictionary holds a very deep array and dictionary.
    for depth in [50_usize, 500, 5_000] {
        let mut file = Vec::new();
        file.extend_from_slice(b"%PDF-1.7\n");
        let mut offsets = Vec::new();
        let mut push = |file: &mut Vec<u8>, body: Vec<u8>| {
            offsets.push(file.len());
            file.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
            file.extend_from_slice(&body);
            file.extend_from_slice(b"\nendobj\n");
        };
        push(&mut file, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        push(
            &mut file,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        );
        let mut page = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Deep ".to_vec();
        page.extend(std::iter::repeat_n(b'[', depth));
        page.extend(std::iter::repeat_n(b']', depth));
        page.extend_from_slice(b" /Deep2 ");
        for _ in 0..depth {
            page.extend_from_slice(b"<< /K ");
        }
        page.extend_from_slice(b"1");
        for _ in 0..depth {
            page.extend_from_slice(b" >>");
        }
        page.extend_from_slice(b" >>");
        push(&mut file, page);
        let xref = file.len();
        file.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
        );
        for offset in &offsets {
            file.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        file.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                offsets.len() + 1
            )
            .as_bytes(),
        );
        both(&file);
    }
}

// ------------------------------------------------------------------- page geometry

#[test]
fn a_page_without_a_media_box_never_panics() {
    let data = build(b"0 0 m 5 5 l S", |_, page, _| {
        page.remove(b"MediaBox");
    });
    both(&data);
}

#[test]
fn nonsense_boxes_and_rotations_never_panic() {
    let boxes: [Object; 8] = [
        Object::Array(vec![]),
        numbers(&[0.0, 0.0, 0.0, 0.0]),
        numbers(&[100.0, 100.0, 0.0, 0.0]),
        numbers(&[0.0, 0.0, -50.0, -50.0]),
        numbers(&[0.0, 0.0, 1e30, 1e30]),
        Object::Array(vec![Object::Integer(1), name("x"), Object::Null]),
        Object::Integer(7),
        Object::Array(vec![Object::Integer(i64::MAX); 4]),
    ];
    for media in boxes {
        for rotate in [
            Object::Integer(90),
            Object::Integer(-90),
            Object::Integer(i64::MAX),
            Object::Integer(i64::MIN),
            Object::Real(f32::NAN),
            name("x"),
        ] {
            let data = build(b"0 0 m 5 5 l S", |_, page, _| {
                page.set("MediaBox", media.clone());
                page.set("CropBox", media.clone());
                page.set("Rotate", rotate.clone());
            });
            both(&data);
        }
    }
}

// ------------------------------------------------------------------------- images

fn with_image(dict: Dictionary, data: Vec<u8>) -> Vec<u8> {
    build(
        b"q 100 0 0 100 0 0 cm /Im1 Do Q BI /W -1 /H 0 /BPC 8 /CS /G ID abc EI",
        move |doc, page, _| {
            let mut dict = dict;
            dict.set("Type", name("XObject"));
            dict.set("Subtype", name("Image"));
            let id = doc.add_object(Object::Stream(Stream::new(dict, data)));
            let mut xobjects = Dictionary::new();
            xobjects.set("Im1", Object::Reference(id));
            let mut resources = Dictionary::new();
            resources.set("XObject", Object::Dictionary(xobjects));
            page.set("Resources", Object::Dictionary(resources));
        },
    )
}

#[test]
fn image_xobjects_with_bad_sizes_never_panic() {
    for (w, h) in [
        (0_i64, 0_i64),
        (0, 10),
        (10, 0),
        (-1, -1),
        (-10, 10),
        (10, -10),
        (i64::MAX, i64::MAX),
        (i64::MIN, i64::MIN),
        (1_000_000, 1_000_000),
        (65_536, 65_536),
    ] {
        for bpc in [0_i64, 1, 8, 16, -8, 1000] {
            let mut dict = Dictionary::new();
            dict.set("Width", Object::Integer(w));
            dict.set("Height", Object::Integer(h));
            dict.set("BitsPerComponent", Object::Integer(bpc));
            dict.set("ColorSpace", name("DeviceRGB"));
            both(&with_image(dict, vec![0, 1, 2, 3]));
        }
    }
}

#[test]
fn image_xobjects_with_missing_or_wrong_keys_never_panic() {
    let mut cases = Vec::new();
    cases.push(Dictionary::new());
    let mut d = Dictionary::new();
    d.set("Width", name("x"));
    d.set("Height", Object::Array(vec![]));
    d.set("ColorSpace", Object::Integer(3));
    d.set("Filter", Object::Integer(1));
    cases.push(d);
    let mut d = Dictionary::new();
    d.set("Width", Object::Integer(2));
    d.set("Height", Object::Integer(2));
    d.set("ColorSpace", Object::Array(vec![name("Indexed")]));
    d.set("Filter", name("FlateDecode"));
    cases.push(d);
    let mut d = Dictionary::new();
    d.set("Width", Object::Integer(2));
    d.set("Height", Object::Integer(2));
    d.set(
        "ColorSpace",
        Object::Array(vec![name("ICCBased"), Object::Null]),
    );
    d.set(
        "Filter",
        Object::Array(vec![name("DCTDecode"), name("Nope")]),
    );
    d.set("Decode", numbers(&[f64::NAN]));
    d.set("SMask", Object::Integer(5));
    d.set("ImageMask", Object::Boolean(true));
    cases.push(d);
    for dict in cases {
        both(&with_image(dict.clone(), vec![]));
        both(&with_image(dict, b"\xff\xd8\xff\xe0garbage".to_vec()));
    }
}

// --------------------------------------------------------------------------- fonts

fn with_font(font: Dictionary, extra: Option<Object>) -> Vec<u8> {
    build(
        b"BT /F1 12 Tf 10 10 Td (Hello \xe9\xff) Tj [(a) -100 (b)] TJ ET",
        move |doc, page, _| {
            let mut font = font;
            if let Some(extra) = extra {
                let id = doc.add_object(extra);
                font.set("ToUnicode", Object::Reference(id));
                font.set("FontDescriptor", Object::Reference(id));
            }
            let mut fonts = Dictionary::new();
            fonts.set("F1", Object::Dictionary(font));
            let mut resources = Dictionary::new();
            resources.set("Font", Object::Dictionary(fonts));
            page.set("Resources", Object::Dictionary(resources));
        },
    )
}

#[test]
fn broken_font_tables_never_panic() {
    let garbage = |bytes: &[u8]| Object::Stream(Stream::new(Dictionary::new(), bytes.to_vec()));
    let mut fonts = Vec::new();

    let mut f = Dictionary::new();
    f.set("Type", name("Font"));
    fonts.push(f.clone());
    f.set("Subtype", name("TrueType"));
    f.set("FirstChar", Object::Integer(-5));
    f.set("LastChar", Object::Integer(i64::MAX));
    f.set("Widths", numbers(&[1.0, f64::NAN]));
    fonts.push(f.clone());
    f.set("FirstChar", Object::Integer(250));
    f.set("LastChar", Object::Integer(10));
    f.set("Widths", Object::Integer(3));
    fonts.push(f.clone());
    f.set("Widths", Object::Array(vec![name("x"), Object::Null]));
    f.set(
        "Encoding",
        Object::Dictionary({
            let mut e = Dictionary::new();
            e.set("BaseEncoding", name("Nonsense"));
            e.set(
                "Differences",
                Object::Array(vec![
                    Object::Integer(-1),
                    name("A"),
                    Object::Integer(300),
                    name("B"),
                    Object::Integer(i64::MAX),
                    name("uniFFFFFFFF"),
                    name(""),
                    Object::Null,
                ]),
            );
            e
        }),
    );
    fonts.push(f.clone());
    let mut g = Dictionary::new();
    g.set("Type", name("Font"));
    g.set("Subtype", name("Type0"));
    g.set("Encoding", name("Identity-H"));
    g.set("DescendantFonts", Object::Array(vec![Object::Integer(1)]));
    fonts.push(g.clone());
    g.set("DescendantFonts", Object::Array(vec![]));
    fonts.push(g.clone());
    g.set("DescendantFonts", Object::Reference((9999, 0)));
    fonts.push(g);

    let extras = [
        None,
        Some(garbage(b"")),
        Some(garbage(b"beginbfchar <00")),
        Some(garbage(
            b"1 begincodespacerange <00> <FFFFFFFFFFFF> endcodespacerange \
              1 beginbfrange <FFFF> <0000> <0041> endbfrange 1 beginbfchar <41> <D800> endbfchar",
        )),
        Some(garbage(b"\x00\x01\x00\x00\x00\x40\xff\xff\xff\xff")),
        Some(Object::Dictionary({
            let mut d = Dictionary::new();
            d.set("FontFile2", Object::Reference((9999, 0)));
            d.set("FontFile", Object::Integer(1));
            d
        })),
    ];
    for font in fonts {
        for extra in &extras {
            both(&with_font(font.clone(), extra.clone()));
        }
    }
}

#[test]
fn a_font_file_with_a_broken_table_directory_never_panics() {
    // A TrueType file that claims a million tables, and one whose tables point past its end.
    let mut many = vec![0, 1, 0, 0, 0xf4, 0x24, 0, 0, 0, 0, 0, 0];
    many.extend_from_slice(&[
        b'c', b'm', b'a', b'p', 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 9,
    ]);
    let mut stream_dict = Dictionary::new();
    stream_dict.set("Length1", Object::Integer(many.len() as i64));
    for bytes in [
        many,
        vec![0, 1, 0, 0],
        vec![0xff; 64],
        b"true".to_vec(),
        b"OTTO".to_vec(),
    ] {
        let stream = Object::Stream(Stream::new(stream_dict.clone(), bytes));
        let mut descriptor = Dictionary::new();
        descriptor.set("Type", name("FontDescriptor"));
        let data = build(b"BT /F1 12 Tf (Hello) Tj ET", move |doc, page, _| {
            let file_id = doc.add_object(stream);
            descriptor.set("FontFile2", Object::Reference(file_id));
            let descriptor_id = doc.add_object(Object::Dictionary(descriptor));
            let mut font = Dictionary::new();
            font.set("Type", name("Font"));
            font.set("Subtype", name("TrueType"));
            font.set("FontDescriptor", Object::Reference(descriptor_id));
            let mut fonts = Dictionary::new();
            fonts.set("F1", Object::Dictionary(font));
            let mut resources = Dictionary::new();
            resources.set("Font", Object::Dictionary(fonts));
            page.set("Resources", Object::Dictionary(resources));
        });
        both(&data);
    }
}

// ----------------------------------------------------------------- whole-file damage

#[test]
fn a_good_file_cut_or_bent_anywhere_never_panics() {
    let good = plain(b"q 0 0 1 RG 5 5 m 50 50 l S Q BT /F1 12 Tf 10 10 Td (Hi) Tj ET");
    let step = (good.len() / 150).max(1);
    for cut in (0..good.len()).step_by(step) {
        both(&good[..cut]);
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..150 {
        let mut data = good.clone();
        for _ in 0..4 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let at = (seed % data.len() as u64) as usize;
            if let Some(byte) = data.get_mut(at) {
                *byte = (seed >> 24) as u8;
            }
        }
        both(&data);
    }
}
