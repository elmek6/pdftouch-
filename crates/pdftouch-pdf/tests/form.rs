//! Form fields: listing them and filling them in. The form is built here in code.

use lopdf::{Dictionary, Object, ObjectId, Stream};
use pdftouch_pdf::{FormError, FormFieldKind, FormValue, PdfFile, PdfWorkspace};

fn name(text: &str) -> Object {
    Object::Name(text.as_bytes().to_vec())
}

fn string(text: &str) -> Object {
    Object::string_literal(text.as_bytes().to_vec())
}

fn rect(left: i64, bottom: i64, right: i64, top: i64) -> Object {
    Object::Array(
        vec![left, bottom, right, top]
            .into_iter()
            .map(Object::Integer)
            .collect(),
    )
}

fn dict(entries: Vec<(&str, Object)>) -> Dictionary {
    let mut dict = Dictionary::new();
    for (key, value) in entries {
        dict.set(key, value);
    }
    dict
}

fn on_off_appearance(doc: &mut lopdf::Document, on: &str) -> Object {
    let make = |doc: &mut lopdf::Document| {
        doc.add_object(Object::Stream(Stream::new(
            Dictionary::new(),
            b"0 0 m".to_vec(),
        )))
    };
    let (yes, off) = (make(doc), make(doc));
    Object::Dictionary(dict(vec![(
        "N",
        Object::Dictionary(dict(vec![
            (on, Object::Reference(yes)),
            ("Off", Object::Reference(off)),
        ])),
    )]))
}

/// One page with: `name` (text, max 10), `agree` (check box), `size` (radio, two
/// widgets), `country` (combo), `id` (read-only), and `person.first` (nested).
fn form() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let mut fields = Vec::new();
    let mut annots = Vec::new();
    fn add(
        doc: &mut lopdf::Document,
        annots: &mut Vec<Object>,
        fields: &mut Vec<Object>,
        widget: Dictionary,
    ) -> ObjectId {
        let id = doc.add_object(Object::Dictionary(widget));
        annots.push(Object::Reference(id));
        fields.push(Object::Reference(id));
        id
    }
    let text = dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("FT", name("Tx")),
        ("T", string("name")),
        ("MaxLen", Object::Integer(10)),
        ("Rect", rect(50, 700, 200, 720)),
        ("P", Object::Reference(page_id)),
    ]);
    add(&mut doc, &mut annots, &mut fields, text);
    let appearance = on_off_appearance(&mut doc, "Yes");
    let check = dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("FT", name("Btn")),
        ("T", string("agree")),
        ("V", name("Off")),
        ("AS", name("Off")),
        ("AP", appearance),
        ("Rect", rect(50, 650, 64, 664)),
    ]);
    add(&mut doc, &mut annots, &mut fields, check);
    // radio group: the field has two widget kids without names
    let radio = doc.add_object(Object::Dictionary(dict(vec![
        ("FT", name("Btn")),
        ("Ff", Object::Integer(1 << 15)),
        ("T", string("size")),
    ])));
    let mut kids = Vec::new();
    for (state, top) in [("Small", 600), ("Large", 570)] {
        let appearance = on_off_appearance(&mut doc, state);
        let widget = doc.add_object(Object::Dictionary(dict(vec![
            ("Type", name("Annot")),
            ("Subtype", name("Widget")),
            ("Parent", Object::Reference(radio)),
            ("AS", name("Off")),
            ("AP", appearance),
            ("Rect", rect(50, top - 14, 64, top)),
        ])));
        annots.push(Object::Reference(widget));
        kids.push(Object::Reference(widget));
    }
    if let Ok(radio) = doc.get_dictionary_mut(radio) {
        radio.set("Kids", Object::Array(kids));
    }
    fields.push(Object::Reference(radio));
    let combo = dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("FT", name("Ch")),
        ("Ff", Object::Integer(1 << 17)),
        ("T", string("country")),
        (
            "Opt",
            Object::Array(vec![
                string("Germany"),
                Object::Array(vec![string("TR"), string("Turkey")]),
            ]),
        ),
        ("Rect", rect(50, 520, 200, 540)),
    ]);
    add(&mut doc, &mut annots, &mut fields, combo);
    let locked = dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("FT", name("Tx")),
        ("Ff", Object::Integer(1)),
        ("T", string("id")),
        ("V", string("A-1")),
        ("Rect", rect(50, 480, 200, 500)),
    ]);
    add(&mut doc, &mut annots, &mut fields, locked);
    // person.first: the parent holds the name prefix and the type
    let person = doc.new_object_id();
    let first = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("Parent", Object::Reference(person)),
        ("T", string("first")),
        ("Rect", rect(50, 440, 200, 460)),
    ])));
    annots.push(Object::Reference(first));
    doc.objects.insert(
        person,
        Object::Dictionary(dict(vec![
            ("T", string("person")),
            ("FT", name("Tx")),
            ("Kids", Object::Array(vec![Object::Reference(first)])),
        ])),
    );
    fields.push(Object::Reference(person));

    doc.objects.insert(
        page_id,
        Object::Dictionary(dict(vec![
            ("Type", name("Page")),
            ("Parent", Object::Reference(pages_id)),
            ("MediaBox", rect(0, 0, 612, 792)),
            ("Annots", Object::Array(annots)),
        ])),
    );
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dict(vec![
            ("Type", name("Pages")),
            ("Kids", Object::Array(vec![Object::Reference(page_id)])),
            ("Count", Object::Integer(1)),
        ])),
    );
    let catalog = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Catalog")),
        ("Pages", Object::Reference(pages_id)),
        (
            "AcroForm",
            Object::Dictionary(dict(vec![("Fields", Object::Array(fields))])),
        ),
    ])));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("saves");
    bytes
}

fn open(bytes: &[u8]) -> PdfFile {
    PdfFile::open(&PdfWorkspace::new(), bytes).expect("opens")
}

fn text(value: &str) -> FormValue {
    FormValue::Text(value.to_owned())
}

#[test]
fn lists_every_field_with_kind_page_and_place() {
    let file = open(&form());
    let fields = file.form_fields();
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["name", "agree", "size", "country", "id", "person.first"]
    );
    let kinds: Vec<FormFieldKind> = fields.iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            FormFieldKind::Text,
            FormFieldKind::CheckBox,
            FormFieldKind::RadioButton,
            FormFieldKind::ComboBox,
            FormFieldKind::Text,
            FormFieldKind::Text,
        ]
    );
    assert_eq!(fields[0].max_len, Some(10));
    assert_eq!(fields[0].page, Some(0));
    assert_eq!(fields[0].rect, Some([50.0, 700.0, 200.0, 720.0]));
    assert_eq!(fields[1].options, ["Yes"]);
    assert_eq!(fields[1].value, "", "an off box has no value");
    assert_eq!(fields[2].options, ["Small", "Large"]);
    assert_eq!(fields[3].options, ["Germany", "TR"]);
    assert!(fields[4].read_only);
    assert_eq!(fields[4].value, "A-1");
}

#[test]
fn fills_every_kind_and_the_values_survive_a_save() {
    let mut file = open(&form());
    file.fill_form(&[
        ("name".into(), text("Ada")),
        ("agree".into(), FormValue::Checked(true)),
        ("size".into(), text("Large")),
        ("country".into(), text("TR")),
        ("person.first".into(), text("Grace")),
    ])
    .expect("fills");
    let again = open(&file.to_bytes().expect("saves"));
    let fields = again.form_fields();
    let value = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.value.clone())
            .unwrap_or_default()
    };
    assert_eq!(value("name"), "Ada");
    assert_eq!(value("agree"), "Yes");
    assert_eq!(value("size"), "Large");
    assert_eq!(value("country"), "TR");
    assert_eq!(value("person.first"), "Grace");
    // a text widget got an appearance, so a viewer that draws /AP shows the answer
    let shared = again.shared();
    let shared = shared.borrow();
    let widget = shared
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .find(|d| d.get(b"T").ok().and_then(|t| t.as_str().ok()) == Some(b"name".as_slice()))
        .expect("the field");
    assert!(widget.get(b"AP").is_ok());
}

#[test]
fn a_box_can_be_turned_off_again_and_radio_picks_one() {
    let file = open(&form());
    file.fill_form(&[
        ("agree".into(), FormValue::Checked(true)),
        ("size".into(), text("Small")),
    ])
    .expect("on");
    file.fill_form(&[
        ("agree".into(), FormValue::Checked(false)),
        ("size".into(), text("Large")),
    ])
    .expect("off");
    let fields = file.form_fields();
    assert_eq!(fields[1].value, "");
    assert_eq!(fields[2].value, "Large");
}

#[test]
fn refuses_what_a_field_cannot_take() {
    let file = open(&form());
    let fail = |name: &str, value: FormValue| match file.fill_form(&[(name.into(), value)]) {
        Err(pdftouch_pdf::FileError::Form(error)) => error,
        other => panic!("expected a form error, got {other:?}"),
    };
    assert_eq!(
        fail("nope", text("x")),
        FormError::NoSuchField("nope".into())
    );
    assert_eq!(fail("id", text("x")), FormError::ReadOnly("id".into()));
    assert_eq!(
        fail("name", text("far too long for it")),
        FormError::TooLong {
            field: "name".into(),
            max: 10
        }
    );
    assert!(matches!(
        fail("size", text("Medium")),
        FormError::NotAnOption { .. }
    ));
    assert!(matches!(
        fail("country", text("Mars")),
        FormError::NotAnOption { .. }
    ));
    assert!(matches!(
        fail("agree", text("yes")),
        FormError::WrongType { .. }
    ));
    assert!(matches!(
        fail("name", FormValue::Checked(true)),
        FormError::WrongType { .. }
    ));
}

#[test]
fn a_file_without_a_form_has_no_fields() {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages = doc.new_object_id();
    let page = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Page")),
        ("Parent", Object::Reference(pages)),
        ("MediaBox", rect(0, 0, 100, 100)),
    ])));
    doc.objects.insert(
        pages,
        Object::Dictionary(dict(vec![
            ("Type", name("Pages")),
            ("Kids", Object::Array(vec![Object::Reference(page)])),
            ("Count", Object::Integer(1)),
        ])),
    );
    let catalog = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Catalog")),
        ("Pages", Object::Reference(pages)),
    ])));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("saves");
    assert!(open(&bytes).form_fields().is_empty());
}

#[test]
fn a_field_tree_that_loops_does_not_hang() {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages = doc.new_object_id();
    let looped = doc.new_object_id();
    doc.objects.insert(
        looped,
        Object::Dictionary(dict(vec![
            ("T", string("a")),
            ("Kids", Object::Array(vec![Object::Reference(looped)])),
        ])),
    );
    let page = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Page")),
        ("Parent", Object::Reference(pages)),
        ("MediaBox", rect(0, 0, 100, 100)),
    ])));
    doc.objects.insert(
        pages,
        Object::Dictionary(dict(vec![
            ("Type", name("Pages")),
            ("Kids", Object::Array(vec![Object::Reference(page)])),
            ("Count", Object::Integer(1)),
        ])),
    );
    let catalog = doc.add_object(Object::Dictionary(dict(vec![
        ("Type", name("Catalog")),
        ("Pages", Object::Reference(pages)),
        (
            "AcroForm",
            Object::Dictionary(dict(vec![(
                "Fields",
                Object::Array(vec![Object::Reference(looped)]),
            )])),
        ),
    ])));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("saves");
    let _ = open(&bytes).form_fields();
}
