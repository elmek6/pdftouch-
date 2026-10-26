//! One page alone in a new file: what the renderer gets after an edit of one page.
//!
//! Every file these tests read is built here in code; nothing is read from disk.

use pdftouch_pdf::{PdfFile, PdfWorkspace};

// --------------------------------------------------------------------- building files

/// What goes on the page, besides its contents.
#[derive(Default)]
struct Extras {
    /// Entries of the page dictionary itself.
    page: Vec<(&'static str, lopdf::Object)>,
    /// Entries of the `/Pages` node, which the page inherits.
    tree: Vec<(&'static str, lopdf::Object)>,
    /// Entries of the catalog.
    catalog: Vec<(&'static str, lopdf::Object)>,
}

/// A two-page file; page 0 carries `extras`, page 1 is plain.
fn file_with(extras: Extras) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::new();
    for (index, text) in ["BT (one) Tj ET", "BT (two) Tj ET"].iter().enumerate() {
        let content = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            text.as_bytes().to_vec(),
        )));
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set("Contents", lopdf::Object::Reference(content));
        if index == 0 {
            for (key, value) in &extras.page {
                page.set(*key, value.clone());
            }
        }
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
    // the boxes live here, so both pages inherit them
    tree.set(
        "MediaBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
    );
    for (key, value) in &extras.tree {
        tree.set(*key, value.clone());
    }
    doc.objects
        .insert(pages_id, lopdf::Object::Dictionary(tree));
    let mut catalog = lopdf::Dictionary::new();
    catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", lopdf::Object::Reference(pages_id));
    for (key, value) in &extras.catalog {
        catalog.set(*key, value.clone());
    }
    let catalog_id = doc.add_object(lopdf::Object::Dictionary(catalog));
    doc.trailer
        .set("Root", lopdf::Object::Reference(catalog_id));
    let mut data = Vec::new();
    doc.save_to(&mut data).expect("the file is written");
    data
}

/// A name, for an entry of a built file.
fn name(text: &str) -> lopdf::Object {
    lopdf::Object::Name(text.as_bytes().to_vec())
}

/// The one page of a single-page copy, read back.
fn only_page(data: &[u8]) -> (lopdf::Document, lopdf::Dictionary) {
    let copy = lopdf::Document::load_mem(data).expect("the copy is a readable file");
    let pages = copy.get_pages();
    assert_eq!(pages.len(), 1, "the copy holds one page");
    let id = *pages.values().next().expect("the page is there");
    let dict = copy.get_dictionary(id).expect("the page is a dictionary");
    (copy.clone(), dict.clone())
}

// --------------------------------------------------------------------- tests

#[test]
fn the_copy_carries_the_contents_and_the_inherited_boxes() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &file_with(Extras::default())).expect("the file opens");
    let data = file
        .single_page(0)
        .expect("the page can be copied")
        .expect("a page without form fields is copied");
    let (copy, page) = only_page(&data);
    assert_eq!(
        page.get(b"MediaBox")
            .and_then(|object| object.as_array())
            .expect("the inherited box is written into the page")
            .len(),
        4
    );
    let content =
        copy.get_page_content(*copy.get_pages().values().next().expect("the page is there"));
    assert_eq!(content.trim_ascii_end(), b"BT (one) Tj ET");
}

#[test]
fn the_page_keeps_its_own_group_and_user_unit() {
    let workspace = PdfWorkspace::new();
    let mut group = lopdf::Dictionary::new();
    group.set("S", name("Transparency"));
    let extras = Extras {
        page: vec![
            ("Group", lopdf::Object::Dictionary(group)),
            ("UserUnit", lopdf::Object::Real(2.0)),
            ("Rotate", lopdf::Object::Integer(90)),
        ],
        ..Extras::default()
    };
    let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
    let data = file
        .single_page(0)
        .expect("the page can be copied")
        .expect("a page without form fields is copied");
    let (_, page) = only_page(&data);
    assert!(page.get(b"Group").is_ok(), "the group is carried over");
    assert_eq!(
        page.get(b"UserUnit").and_then(|o| o.as_float()).ok(),
        Some(2.0)
    );
    assert_eq!(page.get(b"Rotate").and_then(|o| o.as_i64()).ok(), Some(90));
}

#[test]
fn an_annotation_is_carried_over_without_its_links_into_the_file() {
    let workspace = PdfWorkspace::new();
    let mut annot = lopdf::Dictionary::new();
    annot.set("Type", name("Annot"));
    annot.set("Subtype", name("Square"));
    annot.set(
        "Rect",
        pdftouch_pdf::convert::box_array([1.0, 2.0, 3.0, 4.0]),
    );
    annot.set("Dest", lopdf::Object::Array(vec![name("XYZ")]));
    annot.set("P", lopdf::Object::Reference((1, 0)));
    let extras = Extras {
        page: vec![(
            "Annots",
            lopdf::Object::Array(vec![lopdf::Object::Dictionary(annot)]),
        )],
        ..Extras::default()
    };
    let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
    let data = file
        .single_page(0)
        .expect("the page can be copied")
        .expect("a page without form fields is copied");
    let (copy, page) = only_page(&data);
    let annots = page
        .get(b"Annots")
        .and_then(|object| object.as_array())
        .expect("the annotation is carried over");
    assert_eq!(annots.len(), 1);
    let kept = annots
        .first()
        .and_then(|object| copy.dereference(object).ok()?.1.as_dict().ok())
        .expect("the annotation is a dictionary");
    assert!(kept.get(b"Rect").is_ok(), "what is drawn is kept");
    assert!(
        kept.get(b"Dest").is_err() && kept.get(b"P").is_err(),
        "what points back into the file is left out"
    );
}

#[test]
fn the_optional_content_configuration_is_carried_over() {
    let workspace = PdfWorkspace::new();
    let mut properties = lopdf::Dictionary::new();
    properties.set("OCGs", lopdf::Object::Array(Vec::new()));
    let extras = Extras {
        catalog: vec![("OCProperties", lopdf::Object::Dictionary(properties))],
        ..Extras::default()
    };
    let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
    let data = file
        .single_page(0)
        .expect("the page can be copied")
        .expect("a page without form fields is copied");
    let copy = lopdf::Document::load_mem(&data).expect("the copy is a readable file");
    let root = copy
        .trailer
        .get(b"Root")
        .and_then(|object| copy.dereference(object).map(|(_, value)| value.clone()))
        .and_then(|object| object.as_dict().cloned())
        .expect("the copy has a catalog");
    assert!(
        root.get(b"OCProperties").is_ok(),
        "a page whose layers are configured keeps the configuration"
    );
}

#[test]
fn a_page_with_form_fields_is_not_copied() {
    let workspace = PdfWorkspace::new();
    let mut widget = lopdf::Dictionary::new();
    widget.set("Type", name("Annot"));
    widget.set("Subtype", name("Widget"));
    let extras = Extras {
        page: vec![(
            "Annots",
            lopdf::Object::Array(vec![lopdf::Object::Dictionary(widget)]),
        )],
        catalog: vec![(
            "AcroForm",
            lopdf::Object::Dictionary(lopdf::Dictionary::new()),
        )],
        ..Extras::default()
    };
    let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
    assert_eq!(
        file.single_page(0).expect("the question is answered"),
        None,
        "a form field draws through the document, so the whole file is reloaded"
    );
}

#[test]
fn a_widget_without_a_form_and_a_form_without_a_widget_are_still_copied() {
    let workspace = PdfWorkspace::new();
    let mut widget = lopdf::Dictionary::new();
    widget.set("Type", name("Annot"));
    widget.set("Subtype", name("Widget"));
    let only_widget = Extras {
        page: vec![(
            "Annots",
            lopdf::Object::Array(vec![lopdf::Object::Dictionary(widget)]),
        )],
        ..Extras::default()
    };
    let only_form = Extras {
        catalog: vec![(
            "AcroForm",
            lopdf::Object::Dictionary(lopdf::Dictionary::new()),
        )],
        ..Extras::default()
    };
    for extras in [only_widget, only_form] {
        let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
        assert!(
            file.single_page(0)
                .expect("the question is answered")
                .is_some(),
            "both halves have to be there before the copy is given up"
        );
    }
}

#[test]
fn a_malformed_annotation_asks_for_a_full_reload() {
    let workspace = PdfWorkspace::new();
    let extras = Extras {
        page: vec![(
            "Annots",
            lopdf::Object::Array(vec![lopdf::Object::Integer(7)]),
        )],
        ..Extras::default()
    };
    let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
    assert_eq!(
        file.single_page(0).expect("the question is answered"),
        None,
        "anything unusual falls back to reloading the file"
    );
}

#[test]
fn annots_that_are_not_an_array_are_no_annotations() {
    // qpdf (the Python original's reader) drops such an `/Annots`; the copy goes ahead
    // without it (tools/karsilastir_tek_sayfa.py, cases annots-sayi and annots-sozluk)
    let workspace = PdfWorkspace::new();
    for annots in [
        lopdf::Object::Integer(7),
        lopdf::Object::Dictionary(lopdf::Dictionary::new()),
    ] {
        let extras = Extras {
            page: vec![("Annots", annots)],
            ..Extras::default()
        };
        let file = PdfFile::open(&workspace, &file_with(extras)).expect("the file opens");
        let data = file
            .single_page(0)
            .expect("the question is answered")
            .expect("the page is copied");
        let (copy, _) = only_page(&data);
        let page = copy
            .get_dictionary(*copy.get_pages().values().next().expect("the page is there"))
            .expect("the page is a dictionary");
        assert!(page.get(b"Annots").is_err(), "nothing is carried over");
    }
}

#[test]
fn a_page_that_is_not_there_is_an_error() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &file_with(Extras::default())).expect("the file opens");
    assert!(file.single_page(5).is_err());
}

#[test]
fn the_second_page_is_copied_as_itself() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &file_with(Extras::default())).expect("the file opens");
    let data = file
        .single_page(1)
        .expect("the page can be copied")
        .expect("a page without form fields is copied");
    let (copy, _) = only_page(&data);
    let content =
        copy.get_page_content(*copy.get_pages().values().next().expect("the page is there"));
    assert_eq!(
        content.trim_ascii_end(),
        b"BT (two) Tj ET",
        "page 1, not page 0"
    );
}
