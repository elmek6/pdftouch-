//! The PDF object model behind the core: resources, added resources, opacity states,
//! page boxes and the way edited bytes find their way back into a page.
//!
//! Every file these tests read is built here in code; nothing is read from disk.

use pdftouch_core::clipboard::{ClipResource, copy_object};
use pdftouch_core::editor::{PageModel, ResourceCategory};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::Object;
use pdftouch_pdf::convert::{Unresolved, to_core};
use pdftouch_pdf::{PdfFile, PdfWorkspace};

// --------------------------------------------------------------------- building files

/// How a built file holds a page's content: one stream, several, or a compressed one.
enum Content<'a> {
    One(&'a [u8]),
    Several(&'a [&'a [u8]]),
    Compressed(&'a [u8]),
}

/// A one-page file with these contents and these resource buckets.
fn file_with(content: Content<'_>, resources: lopdf::Dictionary) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let contents = match content {
        Content::One(data) => vec![stream_id(&mut doc, data, false)],
        Content::Several(parts) => parts
            .iter()
            .map(|part| stream_id(&mut doc, part, false))
            .collect(),
        Content::Compressed(data) => vec![stream_id(&mut doc, data, true)],
    };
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
    page.set(
        "Contents",
        match contents.as_slice() {
            [only] => lopdf::Object::Reference(*only),
            many => lopdf::Object::Array(
                many.iter()
                    .map(|id| lopdf::Object::Reference(*id))
                    .collect(),
            ),
        },
    );
    let page_id = doc.add_object(lopdf::Object::Dictionary(page));
    finish(&mut doc, pages_id, &[page_id], lopdf::Dictionary::new());
    bytes(&mut doc)
}

/// A two-page file whose resources sit on the `/Pages` node, so both pages inherit them.
fn file_inheriting(resources: lopdf::Dictionary) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut page_ids = Vec::new();
    for text in ["BT /F1 12 Tf (one) Tj ET", "BT /F1 12 Tf (two) Tj ET"] {
        let content = stream_id(&mut doc, text.as_bytes(), false);
        let mut page = lopdf::Dictionary::new();
        page.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        page.set("Parent", lopdf::Object::Reference(pages_id));
        page.set("Contents", lopdf::Object::Reference(content));
        page_ids.push(doc.add_object(lopdf::Object::Dictionary(page)));
    }
    let mut shared = lopdf::Dictionary::new();
    shared.set(
        "Resources",
        lopdf::Object::Reference(doc.add_object(lopdf::Object::Dictionary(resources))),
    );
    shared.set(
        "MediaBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
    );
    finish(&mut doc, pages_id, &page_ids, shared);
    bytes(&mut doc)
}

fn stream_id(doc: &mut lopdf::Document, data: &[u8], compress: bool) -> lopdf::ObjectId {
    let mut stream = lopdf::Stream::new(lopdf::Dictionary::new(), data.to_vec());
    if compress {
        stream.compress().expect("a stream compresses");
    }
    doc.add_object(lopdf::Object::Stream(stream))
}

/// The page tree, the catalog and the trailer, with extra entries on the `/Pages` node.
fn finish(
    doc: &mut lopdf::Document,
    pages_id: lopdf::ObjectId,
    page_ids: &[lopdf::ObjectId],
    extra: lopdf::Dictionary,
) {
    let mut pages = extra;
    pages.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
    pages.set(
        "Kids",
        lopdf::Object::Array(
            page_ids
                .iter()
                .map(|id| lopdf::Object::Reference(*id))
                .collect(),
        ),
    );
    pages.set("Count", lopdf::Object::Integer(page_ids.len() as i64));
    doc.objects
        .insert(pages_id, lopdf::Object::Dictionary(pages));
    let mut catalog = lopdf::Dictionary::new();
    catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", lopdf::Object::Reference(pages_id));
    let catalog_id = doc.add_object(lopdf::Object::Dictionary(catalog));
    doc.trailer
        .set("Root", lopdf::Object::Reference(catalog_id));
}

fn bytes(doc: &mut lopdf::Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("a built file saves");
    out
}

/// A `/Font` bucket with one simple font that has widths, so text is editable.
fn font_bucket() -> lopdf::Dictionary {
    let mut font = lopdf::Dictionary::new();
    font.set("Type", lopdf::Object::Name(b"Font".to_vec()));
    font.set("Subtype", lopdf::Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", lopdf::Object::Name(b"Helvetica".to_vec()));
    font.set("FirstChar", lopdf::Object::Integer(65));
    font.set(
        "Widths",
        lopdf::Object::Array(vec![lopdf::Object::Integer(722)]),
    );
    let mut fonts = lopdf::Dictionary::new();
    fonts.set("F1", lopdf::Object::Dictionary(font));
    let mut resources = lopdf::Dictionary::new();
    resources.set("Font", lopdf::Object::Dictionary(fonts));
    resources
}

/// An `/XObject` bucket with one image and one form.
fn xobject_bucket() -> lopdf::Dictionary {
    let mut image = lopdf::Dictionary::new();
    image.set("Subtype", lopdf::Object::Name(b"Image".to_vec()));
    image.set("Width", lopdf::Object::Integer(4));
    image.set("Height", lopdf::Object::Integer(2));
    let mut form = lopdf::Dictionary::new();
    form.set("Subtype", lopdf::Object::Name(b"Form".to_vec()));
    form.set(
        "BBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 10.0, 20.0]),
    );
    let mut bucket = lopdf::Dictionary::new();
    bucket.set("Im1", lopdf::Object::Dictionary(image));
    bucket.set("Fm1", lopdf::Object::Dictionary(form));
    let mut resources = lopdf::Dictionary::new();
    resources.set("XObject", lopdf::Object::Dictionary(bucket));
    resources
}

const DRAW: &[u8] = b"1 0 0 RG 10 10 m 90 90 l S";

/// What two pieces of content are joined with, as a page's streams are.
const NEWLINE: u8 = 10;

// --------------------------------------------------------------------- reading a page

#[test]
fn a_page_with_several_content_streams_reads_as_one() {
    let data = file_with(
        Content::Several(&[b"1 0 0 RG", b"10 10 m 90 90 l S"]),
        lopdf::Dictionary::new(),
    );
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    // joined with a newline, so an instruction split across streams still reads
    assert_eq!(
        file.surface(0).expect("page one").content(),
        b"1 0 0 RG\n10 10 m 90 90 l S"
    );
    assert_eq!(file.editor(0).expect("an editor").objects().len(), 1);
}

#[test]
fn a_compressed_content_stream_is_decompressed_before_it_is_edited() {
    let data = file_with(Content::Compressed(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    assert_eq!(file.surface(0).expect("page one").content(), DRAW);
}

#[test]
fn a_page_that_is_not_there_is_named_in_the_error() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    assert_eq!(file.page_count(), 1);
    assert!(file.surface(1).is_err());
}

#[test]
fn the_resources_a_page_inherits_are_the_resources_it_has() {
    let data = file_inheriting(font_bucket());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    for page in 0..2 {
        let surface = file.surface(page).expect("a page");
        let font = surface.font("F1").expect("the inherited font loads");
        assert_eq!(font.width(u32::from(b'A')), 722.0);
    }
}

#[test]
fn an_xobject_is_an_image_or_a_form_by_what_its_dictionary_says() {
    let data = file_with(Content::One(DRAW), xobject_bucket());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let surface = file.surface(0).expect("page one");
    assert_eq!(surface.xobject_kind("Im1"), Kind::Image);
    assert_eq!(surface.xobject_kind("Fm1"), Kind::Form);
    // and a name that is not there is a form, as in the Python original
    assert_eq!(surface.xobject_kind("Nope"), Kind::Form);
    let image = surface.xobject_dict("Im1").expect("the image dictionary");
    assert_eq!(image.get("Width").and_then(Object::as_f64), Some(4.0));
}

// --------------------------------------------------------------------- adding resources

#[test]
fn an_added_resource_is_named_in_order_and_the_same_object_keeps_its_name() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut surface = file.surface(0).expect("page one");
    let first = new_object(&file, "one");
    let second = new_object(&file, "two");
    assert_eq!(
        surface
            .add_resource(ResourceCategory::XObject, first.clone())
            .as_str(),
        "Impe1"
    );
    assert_eq!(
        surface
            .add_resource(ResourceCategory::XObject, second)
            .as_str(),
        "Impe2"
    );
    // the very same object again is not added twice
    assert_eq!(
        surface
            .add_resource(ResourceCategory::XObject, first)
            .as_str(),
        "Impe1"
    );
    // a font goes into its own bucket with its own prefix
    let font = new_object(&file, "font");
    assert_eq!(
        surface.add_resource(ResourceCategory::Font, font).as_str(),
        "Fpe1"
    );
}

#[test]
fn adding_to_a_page_that_inherits_its_resources_leaves_the_other_page_alone() {
    let data = file_inheriting(font_bucket());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut first = file.surface(0).expect("page one");
    let added = new_object(&file, "added");
    assert_eq!(
        first
            .add_resource(ResourceCategory::XObject, added)
            .as_str(),
        "Impe1"
    );
    // page one now has its own resources; page two still has only the inherited font
    assert!(first.xobject_dict("Impe1").is_some());
    let second = file.surface(1).expect("page two");
    assert!(second.xobject_dict("Impe1").is_none());
    assert!(second.font("F1").is_some());
    assert!(first.font("F1").is_some(), "the inherited font came along");
}

/// An object of this file, so a test can hand the model something to add.
fn new_object(file: &PdfFile, label: &str) -> pdftouch_pdf::ResourceHandle {
    let mut dict = lopdf::Dictionary::new();
    dict.set("Label", lopdf::Object::Name(label.as_bytes().to_vec()));
    let id = file
        .shared()
        .borrow_mut()
        .add_object(lopdf::Object::Dictionary(dict));
    pdftouch_pdf::ResourceHandle::new(file.id(), id)
}

// --------------------------------------------------------------------- opacity states

#[test]
fn an_opacity_state_is_made_once_and_then_used_again() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut surface = file.surface(0).expect("page one");
    assert_eq!(surface.alpha_state(0.5, 0.5).as_str(), "GSa1");
    assert_eq!(surface.alpha_state(0.5, 0.5).as_str(), "GSa1");
    assert_eq!(surface.alpha_state(0.25, 1.0).as_str(), "GSa2");
    assert_eq!(surface.alpha_state(0.5, 0.5).as_str(), "GSa1");
    // and the state the page now holds is the one the core reads back
    let state = surface.ext_gstate("GSa2").expect("the second state");
    assert_eq!(state.get("ca").and_then(Object::as_f64), Some(0.25));
    assert_eq!(state.get("CA").and_then(Object::as_f64), Some(1.0));
}

#[test]
fn a_gsa_name_that_is_not_ours_is_stepped_over_and_not_overwritten() {
    // a file whose /GSa1 holds more than the three keys: it is somebody else's
    let mut foreign = lopdf::Dictionary::new();
    foreign.set("Type", lopdf::Object::Name(b"ExtGState".to_vec()));
    foreign.set("ca", lopdf::Object::Real(0.5));
    foreign.set("CA", lopdf::Object::Real(0.5));
    foreign.set("BM", lopdf::Object::Name(b"Multiply".to_vec()));
    let mut bucket = lopdf::Dictionary::new();
    bucket.set("GSa1", lopdf::Object::Dictionary(foreign));
    let mut resources = lopdf::Dictionary::new();
    resources.set("ExtGState", lopdf::Object::Dictionary(bucket));

    let data = file_with(Content::One(DRAW), resources);
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut surface = file.surface(0).expect("page one");
    assert_eq!(surface.alpha_state(0.5, 0.5).as_str(), "GSa2");
    assert_eq!(
        surface
            .ext_gstate("GSa1")
            .and_then(|dict| dict.get("BM"))
            .and_then(Object::as_name),
        Some("Multiply"),
        "the foreign state is still there untouched"
    );
}

// --------------------------------------------------------------------- writing back

#[test]
fn an_edit_is_written_into_the_one_stream_the_page_had() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut editor = file.editor(0).expect("an editor");
    editor
        .append(b"0 0 1 RG 20 20 m 80 20 l S")
        .expect("appending works");
    assert_eq!(editor.objects().len(), 2);
    editor.commit();
    let saved = file.to_bytes().expect("the file saves");

    let reopened = PdfFile::open(&workspace, &saved).expect("the saved file opens");
    let surface = reopened.surface(0).expect("page one");
    assert_eq!(surface.content(), editor.data());
    assert_eq!(
        reopened.editor(0).expect("an editor").objects().len(),
        2,
        "the second path is there after a save and a reopen"
    );
}

#[test]
fn a_page_with_several_streams_keeps_one_after_an_edit() {
    let data = file_with(
        Content::Several(&[b"1 0 0 RG", b"10 10 m 90 90 l S"]),
        lopdf::Dictionary::new(),
    );
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut editor = file.editor(0).expect("an editor");
    let joined = editor.data().to_vec();
    editor
        .append(b"20 20 m 80 20 l S")
        .expect("appending works");
    editor.commit();
    let saved = file.to_bytes().expect("the file saves");

    let reopened = PdfFile::open(&workspace, &saved).expect("the saved file opens");
    let content = reopened.surface(0).expect("page one").content();
    assert!(
        content.starts_with(&joined),
        "the old content is kept as it was"
    );
    assert_eq!(reopened.editor(0).expect("an editor").objects().len(), 2);
}

#[test]
fn a_compressed_stream_is_still_compressed_after_an_edit() {
    // long enough that compressing it is worth the filter, as it is in a real document
    let long = [DRAW; 40].join(&NEWLINE);
    let data = file_with(Content::Compressed(&long), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut editor = file.editor(0).expect("an editor");
    editor
        .append(b"20 20 m 80 20 l S")
        .expect("appending works");
    editor.commit();
    let saved = file.to_bytes().expect("the file saves");
    assert!(
        !saved
            .windows(long.len())
            .any(|window| window == long.as_slice()),
        "the content went back in compressed, not as plain bytes"
    );
    let reopened = PdfFile::open(&workspace, &saved).expect("the saved file opens");
    assert_eq!(
        reopened.editor(0).expect("an editor").objects().len(),
        41,
        "every path of the long content is still there, and the new one with it"
    );
}

#[test]
fn the_page_boxes_are_written_as_the_core_asks() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let mut surface = file.surface(0).expect("page one");
    surface.set_page_box(
        Some([0.0, 0.0, 595.28, 841.89]),
        Some([10.0, 10.0, 585.0, 831.0]),
    );
    let saved = file.to_bytes().expect("the file saves");

    let reopened = PdfFile::open(&workspace, &saved).expect("the saved file opens");
    let page = reopened.page_id(0).expect("page one");
    let shared = reopened.shared();
    let doc = shared.borrow();
    let dict = doc.get_dictionary(page).expect("the page dictionary");
    let media = to_core(&*doc, dict.get(b"MediaBox").expect("a media box"));
    assert_eq!(
        media,
        Object::Array(vec![
            Object::Int(0),
            Object::Int(0),
            Object::Real(595.28),
            Object::Real(841.89),
        ]),
        "a whole number stays whole and a fraction keeps its digits"
    );
}

// --------------------------------------------------------------------- the clipboard

#[test]
fn a_copied_resource_outlives_the_file_it_came_from() {
    let workspace = PdfWorkspace::new();
    let handle = {
        let data = file_with(Content::One(b"/Fm1 Do"), xobject_bucket());
        let source = PdfFile::open(&workspace, &data).expect("the built file opens");
        let surface = source.surface(0).expect("page one");
        surface
            .resource(ResourceCategory::XObject, "Fm1")
            .expect("the form is handed over")
        // the source file is dropped here
    };

    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let target = PdfFile::open(&workspace, &data).expect("the target opens");
    let mut surface = target.surface(0).expect("page one");
    let resource = ClipResource {
        category: ResourceCategory::XObject,
        name: String::from("Fm1"),
        source: Some(handle),
    };
    assert_eq!(surface.add_clip_resource(&resource).as_str(), "Fm1");
    let form = surface.xobject_dict("Fm1").expect("the pasted form");
    assert_eq!(form.get("Subtype").and_then(Object::as_name), Some("Form"));
}

#[test]
fn a_pasted_resource_whose_name_is_taken_gets_the_next_one() {
    let workspace = PdfWorkspace::new();
    let data = file_with(Content::One(b"/Im1 Do"), xobject_bucket());
    let source = PdfFile::open(&workspace, &data).expect("the built file opens");
    let handle = source
        .surface(0)
        .expect("page one")
        .resource(ResourceCategory::XObject, "Im1")
        .expect("the image is handed over");

    // the target already has a different /Im1
    let mut other = lopdf::Dictionary::new();
    other.set("Subtype", lopdf::Object::Name(b"Image".to_vec()));
    other.set("Width", lopdf::Object::Integer(99));
    let mut bucket = lopdf::Dictionary::new();
    bucket.set("Im1", lopdf::Object::Dictionary(other));
    let mut resources = lopdf::Dictionary::new();
    resources.set("XObject", lopdf::Object::Dictionary(bucket));

    let target_data = file_with(Content::One(DRAW), resources);
    let target = PdfFile::open(&workspace, &target_data).expect("the target opens");
    let mut surface = target.surface(0).expect("page one");
    let resource = ClipResource {
        category: ResourceCategory::XObject,
        name: String::from("Im1"),
        source: Some(handle),
    };
    assert_eq!(surface.add_clip_resource(&resource).as_str(), "Im1_c1");
    assert_eq!(
        surface
            .xobject_dict("Im1")
            .and_then(|dict| dict.get("Width"))
            .and_then(Object::as_f64),
        Some(99.0),
        "the page's own image is untouched"
    );
    assert_eq!(
        surface
            .xobject_dict("Im1_c1")
            .and_then(|dict| dict.get("Width"))
            .and_then(Object::as_f64),
        Some(4.0)
    );
}

#[test]
fn copying_an_object_off_a_real_page_names_the_resources_it_uses() {
    let workspace = PdfWorkspace::new();
    let data = file_with(
        Content::One(b"q 10 0 0 20 5 5 cm /Im1 Do Q"),
        xobject_bucket(),
    );
    let file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let editor = file.editor(0).expect("an editor");
    assert_eq!(editor.objects().len(), 1);
    let clip = copy_object(&editor, 0, [5.0, 5.0, 15.0, 25.0], None).expect("the image copies");
    assert_eq!(clip.kind, Kind::Image);
    assert_eq!(clip.resources.len(), 1);
    assert_eq!(clip.resources[0].name, "Im1");
    assert_eq!(clip.resources[0].category, ResourceCategory::XObject);
    assert!(
        clip.resources[0].source.is_some(),
        "the model handed the image over, so a paste can carry it"
    );
}

// --------------------------------------------------------------------- conversion

#[test]
fn a_reference_that_points_in_a_circle_reads_as_null() {
    let mut doc = lopdf::Document::with_version("1.7");
    let id = doc.new_object_id();
    doc.objects.insert(id, lopdf::Object::Reference(id));
    assert_eq!(to_core(&doc, &lopdf::Object::Reference(id)), Object::Null);
}

#[test]
fn a_reference_to_an_object_that_is_not_there_reads_as_null() {
    let doc = lopdf::Document::with_version("1.7");
    assert_eq!(
        to_core(&doc, &lopdf::Object::Reference((9, 0))),
        Object::Null
    );
}

#[test]
fn a_real_number_keeps_the_digits_the_file_wrote() {
    // lopdf holds a real as f32; widening it straight through would give 419.5299987792969
    assert_eq!(
        to_core(&Unresolved, &lopdf::Object::Real(419.53)),
        Object::Real(419.53)
    );
}

#[test]
fn a_stream_reads_as_its_own_dictionary() {
    let mut dict = lopdf::Dictionary::new();
    dict.set("Subtype", lopdf::Object::Name(b"Image".to_vec()));
    let stream = lopdf::Object::Stream(lopdf::Stream::new(dict, b"xx".to_vec()));
    let converted = to_core(&Unresolved, &stream);
    let Object::Dict(dict) = converted else {
        panic!("a stream converts to a dictionary");
    };
    assert_eq!(dict.get("Subtype").and_then(Object::as_name), Some("Image"));
}

// --------------------------------------------------------------------- saving

#[test]
fn a_file_that_is_opened_and_saved_still_holds_what_it_held() {
    let data = file_inheriting(font_bucket());
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let before: Vec<Vec<u8>> = (0..file.page_count())
        .map(|page| file.surface(page).expect("a page").content())
        .collect();
    let saved = file.to_bytes().expect("the file saves");

    let reopened = PdfFile::open(&workspace, &saved).expect("the saved file opens");
    assert_eq!(reopened.page_count(), 2);
    let after: Vec<Vec<u8>> = (0..reopened.page_count())
        .map(|page| reopened.surface(page).expect("a page").content())
        .collect();
    assert_eq!(
        before, after,
        "no content stream changed on the way through"
    );
    assert!(reopened.surface(0).expect("page one").font("F1").is_some());
}

#[test]
fn a_save_to_disk_leaves_no_temporary_file_behind() {
    let data = file_with(Content::One(DRAW), lopdf::Dictionary::new());
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open(&workspace, &data).expect("the built file opens");
    let folder = std::env::temp_dir().join("pdftouch-pdf-test-save");
    std::fs::create_dir_all(&folder).expect("the folder is made");
    let path = folder.join("out.pdf");
    file.save_path(&path).expect("the file is written");
    let written = std::fs::read(&path).expect("the file is there");
    assert!(written.starts_with(b"%PDF"));
    let left_over: Vec<_> = std::fs::read_dir(&folder)
        .expect("the folder is read")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "out.pdf")
        .collect();
    assert!(left_over.is_empty(), "left behind: {left_over:?}");
    std::fs::remove_dir_all(&folder).expect("the folder is removed");
}
