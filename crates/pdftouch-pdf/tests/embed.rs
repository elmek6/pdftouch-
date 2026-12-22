//! Embedding a whole TrueType font into a file, and finding one that is already there.
//!
//! Every font here is built in code by the shared builder of `pdftouch-core`'s tests, and
//! every file is built here: nothing is read from the system.

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::{Placement, Point, add_text};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::truetype::{EMBED_MARKERS, TrueTypeFont, embedding};
use pdftouch_pdf::{FileError, PdfFile, PdfWorkspace, find_embedded};

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

use ttf::{Builder, font};

/// The colour the inserted text is written in.
const BLACK: Rgb = Rgb::new(0.0, 0.0, 0.0);

// --------------------------------------------------------------------- building files

/// A one-page file with an empty page, and a `/Font` bucket if one is given.
fn blank(fonts: Option<lopdf::Dictionary>) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let content = doc.add_object(lopdf::Object::Stream(lopdf::Stream::new(
        lopdf::Dictionary::new(),
        Vec::new(),
    )));
    let mut resources = lopdf::Dictionary::new();
    if let Some(fonts) = fonts {
        resources.set(
            "Font",
            lopdf::Object::Reference(doc.add_object(lopdf::Object::Dictionary(fonts))),
        );
    }
    let mut page = lopdf::Dictionary::new();
    page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
    page.set("Parent", lopdf::Object::Reference(pages_id));
    page.set(
        "MediaBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
    );
    page.set(
        "Resources",
        lopdf::Object::Reference(doc.add_object(lopdf::Object::Dictionary(resources))),
    );
    page.set("Contents", lopdf::Object::Reference(content));
    let page_id = doc.add_object(lopdf::Object::Dictionary(page));
    let mut pages = lopdf::Dictionary::new();
    pages.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
    pages.set(
        "Kids",
        lopdf::Object::Array(vec![lopdf::Object::Reference(page_id)]),
    );
    pages.set("Count", lopdf::Object::Integer(1));
    doc.objects
        .insert(pages_id, lopdf::Object::Dictionary(pages));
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

/// A file with a page whose only font is a Type0 font someone else embedded.
fn with_foreign_type0(font: &TrueTypeFont) -> Vec<u8> {
    let data = blank(None);
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let handle = file.embed_font(font).expect("the font embeds");
    {
        let shared = file.shared();
        let mut doc = shared.borrow_mut();
        let descriptor = descriptor_id(&doc, handle.object);
        let dict = doc
            .get_dictionary_mut(descriptor)
            .expect("the descriptor is there");
        for marker in EMBED_MARKERS {
            dict.remove(marker.as_bytes());
        }
        let pages: Vec<lopdf::ObjectId> = doc.get_pages().into_values().collect();
        let page = pages[0];
        let resources = doc
            .get_dictionary(page)
            .and_then(|dict| dict.get(b"Resources"))
            .and_then(lopdf::Object::as_reference)
            .expect("the page has its own resources");
        let mut fonts = lopdf::Dictionary::new();
        fonts.set("F1", lopdf::Object::Reference(handle.object));
        let bucket = doc.add_object(lopdf::Object::Dictionary(fonts));
        doc.get_dictionary_mut(resources)
            .expect("the resources are there")
            .set("Font", lopdf::Object::Reference(bucket));
    }
    file.to_bytes().expect("the file saves")
}

// ------------------------------------------------------------------------ helpers

fn open(data: &[u8]) -> (PdfWorkspace, PdfFile) {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, data).expect("the built file opens");
    (workspace, file)
}

/// Write a line of text on the first page with an embedded font, which is what puts the
/// font into the page's `/Font` bucket.
fn write_text(file: &PdfFile, font: pdftouch_pdf::ResourceHandle) {
    let mut editor = file.editor(0).expect("the page opens");
    add_text(
        &mut editor,
        font,
        "AB",
        12.0,
        BLACK,
        &Placement::at(Point::new(10.0, 20.0)),
    )
    .expect("the text is added");
    editor.commit();
}

/// The font dictionary of an embedded font, as a copy.
fn font_dict(file: &PdfFile, object: lopdf::ObjectId) -> lopdf::Dictionary {
    file.shared()
        .borrow()
        .get_dictionary(object)
        .expect("the font is there")
        .clone()
}

fn name_of(dict: &lopdf::Dictionary, key: &[u8]) -> String {
    match dict.get(key) {
        Ok(lopdf::Object::Name(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
        _ => String::new(),
    }
}

/// The descendant CIDFont of a Type0 font.
fn descendant(doc: &lopdf::Document, object: lopdf::ObjectId) -> lopdf::Dictionary {
    let id = doc
        .get_dictionary(object)
        .and_then(|dict| dict.get(b"DescendantFonts"))
        .and_then(lopdf::Object::as_array)
        .expect("the Type0 font has descendants")
        .first()
        .and_then(|object| object.as_reference().ok())
        .expect("the descendant is indirect");
    doc.get_dictionary(id)
        .expect("the descendant is there")
        .clone()
}

fn descriptor_id(doc: &lopdf::Document, object: lopdf::ObjectId) -> lopdf::ObjectId {
    descendant(doc, object)
        .get(b"FontDescriptor")
        .and_then(lopdf::Object::as_reference)
        .expect("the descendant has a descriptor")
}

fn descriptor(doc: &lopdf::Document, object: lopdf::ObjectId) -> lopdf::Dictionary {
    let id = descriptor_id(doc, object);
    doc.get_dictionary(id)
        .expect("the descriptor is there")
        .clone()
}

/// The contents of a stream a dictionary points at, decompressed.
fn stream_data(doc: &lopdf::Document, dict: &lopdf::Dictionary, key: &[u8]) -> Vec<u8> {
    let id = dict
        .get(key)
        .and_then(lopdf::Object::as_reference)
        .expect("the entry is an indirect stream");
    doc.get_object(id)
        .and_then(lopdf::Object::as_stream)
        .expect("the entry is a stream")
        .decompressed_content()
        .expect("the stream decompresses")
}

// ---------------------------------------------------------------------- the dictionaries

#[test]
fn a_font_is_embedded_as_an_identity_h_type0_font() {
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&font(&Builder::default())).expect("embeds");
    let dict = font_dict(&file, handle.object);
    assert_eq!(name_of(&dict, b"Type"), "Font");
    assert_eq!(name_of(&dict, b"Subtype"), "Type0");
    assert_eq!(name_of(&dict, b"BaseFont"), "Kutu-Regular");
    assert_eq!(name_of(&dict, b"Encoding"), "Identity-H");
    assert_eq!(handle.document, file.id());
}

#[test]
fn the_descendant_font_carries_the_widths_and_the_descriptor() {
    let builder = Builder::default();
    let truetype = font(&builder);
    let numbers = embedding(&truetype).expect("the font is embeddable");
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    let doc = file.shared();
    let doc = doc.borrow();
    let cid = descendant(&doc, handle.object);
    assert_eq!(name_of(&cid, b"Subtype"), "CIDFontType2");
    assert_eq!(name_of(&cid, b"BaseFont"), "Kutu-Regular");
    assert_eq!(name_of(&cid, b"CIDToGIDMap"), "Identity");
    assert_eq!(
        cid.get(b"DW").and_then(lopdf::Object::as_i64).ok(),
        Some(1000)
    );
    let widths = cid.get(b"W").and_then(lopdf::Object::as_array).expect("/W");
    assert_eq!(widths[0].as_i64().ok(), Some(0));
    let listed: Vec<i64> = widths[1]
        .as_array()
        .expect("/W holds one run")
        .iter()
        .map(|value| value.as_i64().expect("a width is a number"))
        .collect();
    assert_eq!(listed, numbers.widths);
}

#[test]
fn the_descriptor_holds_the_metrics_the_marker_and_the_font_program() {
    let truetype = font(&Builder::default());
    let numbers = embedding(&truetype).expect("the font is embeddable");
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    let doc = file.shared();
    let doc = doc.borrow();
    let dict = descriptor(&doc, handle.object);
    assert_eq!(name_of(&dict, b"Type"), "FontDescriptor");
    assert_eq!(name_of(&dict, b"FontName"), "Kutu-Regular");
    assert_eq!(
        dict.get(b"Flags").and_then(lopdf::Object::as_i64).ok(),
        Some(numbers.flags)
    );
    assert_eq!(
        dict.get(b"Ascent").and_then(lopdf::Object::as_i64).ok(),
        Some(numbers.ascent)
    );
    assert_eq!(
        dict.get(b"Descent").and_then(lopdf::Object::as_i64).ok(),
        Some(numbers.descent)
    );
    assert_eq!(
        dict.get(b"CapHeight").and_then(lopdf::Object::as_i64).ok(),
        Some(numbers.cap_height)
    );
    assert_eq!(
        dict.get(b"StemV").and_then(lopdf::Object::as_i64).ok(),
        Some(numbers.stem_v)
    );
    assert_eq!(
        dict.get(EMBED_MARKERS[0].as_bytes())
            .and_then(lopdf::Object::as_bool)
            .ok(),
        Some(true)
    );
    // the whole program is embedded, and /Length1 is its length before compression
    assert_eq!(stream_data(&doc, &dict, b"FontFile2"), numbers.program);
    let file_dict = dict
        .get(b"FontFile2")
        .and_then(lopdf::Object::as_reference)
        .and_then(|id| doc.get_object(id))
        .and_then(lopdf::Object::as_stream)
        .expect("/FontFile2 is a stream");
    assert_eq!(
        file_dict
            .dict
            .get(b"Length1")
            .and_then(lopdf::Object::as_i64)
            .ok(),
        Some(numbers.program.len() as i64)
    );
}

#[test]
fn the_to_unicode_map_is_the_one_the_core_built() {
    let truetype = font(&Builder::default());
    let numbers = embedding(&truetype).expect("the font is embeddable");
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    let doc = file.shared();
    let doc = doc.borrow();
    let dict = font_dict(&file, handle.object);
    assert_eq!(stream_data(&doc, &dict, b"ToUnicode"), numbers.to_unicode);
}

// ------------------------------------------------------------------------ reuse

#[test]
fn a_font_already_used_on_a_page_is_embedded_once() {
    let truetype = font(&Builder::default());
    let (_workspace, file) = open(&blank(None));
    let first = file.embed_font(&truetype).expect("embeds");
    write_text(&file, first.clone());
    let count = file.shared().borrow().objects.len();
    let second = file.embed_font(&truetype).expect("embeds");
    assert_eq!(first, second);
    assert_eq!(file.shared().borrow().objects.len(), count);
}

#[test]
fn a_font_no_page_names_yet_is_embedded_again() {
    // the search walks the pages, as the Python original's does, so an embedding that is
    // not named from any page cannot be found; the insertion that asked for it puts it on
    // the page straight away, so this is only the state between the two steps
    let truetype = font(&Builder::default());
    let (_workspace, file) = open(&blank(None));
    let first = file.embed_font(&truetype).expect("embeds");
    assert_ne!(first, file.embed_font(&truetype).expect("embeds"));
}

#[test]
fn two_different_fonts_are_two_embeddings() {
    let (_workspace, file) = open(&blank(None));
    let one = file.embed_font(&font(&Builder::default())).expect("embeds");
    let other = file
        .embed_font(&font(&Builder {
            ps_name: "Kutu-Bold".to_owned(),
            weight: 700,
            ..Builder::default()
        }))
        .expect("embeds");
    assert_ne!(one, other);
}

#[test]
fn an_embedding_is_found_again_after_a_save_and_a_reopen() {
    let truetype = font(&Builder::default());
    let (_workspace, mut file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    // the font has to be named from a page, which is what find_embedded walks
    let mut editor = file.editor(0).expect("the page opens");
    add_text(
        &mut editor,
        handle,
        "AB",
        12.0,
        BLACK,
        &Placement::at(Point::new(10.0, 20.0)),
    )
    .expect("the text is added");
    editor.commit();
    drop(editor);
    let data = file.to_bytes().expect("the file saves");

    let (_workspace, reopened) = open(&data);
    let numbers = embedding(&truetype).expect("the font is embeddable");
    let found =
        find_embedded(&reopened.shared().borrow(), &numbers).expect("the embedding is found");
    let dict = font_dict(&reopened, found);
    assert_eq!(name_of(&dict, b"BaseFont"), "Kutu-Regular");
    // and embedding it again in the reopened file reuses that very object
    assert_eq!(
        reopened.embed_font(&truetype).expect("embeds").object,
        found
    );
}

#[test]
fn a_type0_font_without_our_marker_is_not_ours() {
    let truetype = font(&Builder::default());
    let data = with_foreign_type0(&truetype);
    let (_workspace, file) = open(&data);
    let numbers = embedding(&truetype).expect("the font is embeddable");
    assert_eq!(find_embedded(&file.shared().borrow(), &numbers), None);
    // so a new embedding is written beside it
    let handle = file.embed_font(&truetype).expect("embeds");
    assert!(
        descriptor(&file.shared().borrow(), handle.object).has(EMBED_MARKERS[0].as_bytes()),
        "the new embedding carries the marker"
    );
}

#[test]
fn a_font_of_another_length_is_not_the_same_embedding() {
    let truetype = font(&Builder::default());
    let (_workspace, file) = open(&blank(None));
    file.embed_font(&truetype).expect("embeds");
    // the same PostScript name, a longer program: not the font that was embedded
    let other = font(&Builder {
        chars: "ABCDE".chars().collect(),
        ..Builder::default()
    });
    let numbers = embedding(&other).expect("the font is embeddable");
    assert_eq!(find_embedded(&file.shared().borrow(), &numbers), None);
}

#[test]
fn a_font_dictionary_the_bucket_holds_directly_is_stepped_over() {
    // a documented deviation: the Python original reuses a direct font dictionary too,
    // this side only ever reuses an indirect one, because a resource is handed back as an
    // object id and a direct dictionary has none. The cost is one more embedding.
    let truetype = font(&Builder::default());
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    {
        let shared = file.shared();
        let mut doc = shared.borrow_mut();
        let entry = doc
            .get_dictionary(handle.object)
            .expect("the font is there")
            .clone();
        let pages: Vec<lopdf::ObjectId> = doc.get_pages().into_values().collect();
        let resources = doc
            .get_dictionary(pages[0])
            .and_then(|dict| dict.get(b"Resources"))
            .and_then(lopdf::Object::as_reference)
            .expect("the page has its own resources");
        let mut fonts = lopdf::Dictionary::new();
        fonts.set("F1", lopdf::Object::Dictionary(entry));
        doc.get_dictionary_mut(resources)
            .expect("the resources are there")
            .set("Font", lopdf::Object::Dictionary(fonts));
    }
    let numbers = embedding(&truetype).expect("the font is embeddable");
    assert_eq!(find_embedded(&file.shared().borrow(), &numbers), None);
}

// ------------------------------------------------------------------------ the page

#[test]
fn text_can_be_written_with_a_font_that_was_just_embedded() {
    let truetype = font(&Builder::default());
    let (_workspace, file) = open(&blank(None));
    let handle = file.embed_font(&truetype).expect("embeds");
    let mut editor = file.editor(0).expect("the page opens");
    add_text(
        &mut editor,
        handle,
        "AB",
        12.0,
        BLACK,
        &Placement::at(Point::new(10.0, 20.0)),
    )
    .expect("the text is added");
    // the font is in the page's bucket under the name the content stream uses, and the
    // page knows it straight away: it is reloaded after the resource is added
    let text = String::from_utf8_lossy(editor.data()).into_owned();
    assert!(text.contains("/Fpe1 12 Tf"), "{text}");
    let info = editor
        .model()
        .font("Fpe1")
        .expect("the page knows the font");
    assert_eq!(info.code_bytes, pdftouch_core::fonts::CodeBytes::Two);
    assert!(info.is_type0 && info.embedded);
    assert_eq!(info.width(2), 600.0); // the glyph of 'A', 600/1000 em
}

#[test]
fn a_font_whose_licence_forbids_embedding_is_refused() {
    let (_workspace, file) = open(&blank(None));
    let protected = font(&Builder {
        fs_type: 0x0002,
        ..Builder::default()
    });
    match file.embed_font(&protected) {
        Err(FileError::Font(error)) => {
            assert!(error.to_string().contains("licence"), "{error}");
        }
        other => panic!("a protected font must be refused, got {other:?}"),
    }
}
