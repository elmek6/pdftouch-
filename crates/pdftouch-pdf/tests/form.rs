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
        FormError::NotAnOption { .. }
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

/// A one-page file with one widget field made from `entries` (the widget's own
/// dictionary), 100 x 20 pt at (10, 10).
fn one_field(entries: Vec<(&str, Object)>) -> PdfFile {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let mut widget = dict(vec![
        ("Type", name("Annot")),
        ("Subtype", name("Widget")),
        ("T", string("f")),
        ("Rect", rect(10, 10, 110, 30)),
    ]);
    for (key, value) in entries {
        widget.set(key, value);
    }
    let widget = doc.add_object(Object::Dictionary(widget));
    doc.objects.insert(
        page_id,
        Object::Dictionary(dict(vec![
            ("Type", name("Page")),
            ("Parent", Object::Reference(pages_id)),
            ("MediaBox", rect(0, 0, 200, 100)),
            ("Annots", Object::Array(vec![Object::Reference(widget)])),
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
            Object::Dictionary(dict(vec![(
                "Fields",
                Object::Array(vec![Object::Reference(widget)]),
            )])),
        ),
    ])));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("saves");
    open(&bytes)
}

/// The text of the first widget's normal appearance, after a save and reopen.
fn appearance_text(file: &mut PdfFile) -> String {
    let bytes = file.to_bytes().expect("saves");
    let doc = lopdf::Document::load_mem(&bytes).expect("loads");
    for object in doc.objects.values() {
        if let Object::Stream(stream) = object
            && let Ok(text) = std::str::from_utf8(&stream.content)
            && text.starts_with("/Tx BMC")
        {
            return text.to_owned();
        }
    }
    String::new()
}

/// The x of the first `Td` in an appearance.
fn first_x(appearance: &str) -> f64 {
    let line = appearance
        .lines()
        .find(|line| line.contains(" Td"))
        .expect("a Td line");
    line.split_whitespace()
        .next()
        .and_then(|x| x.parse().ok())
        .expect("a number")
}

#[test]
fn quadding_moves_the_text_by_its_real_width() {
    let mut xs = Vec::new();
    for q in 0..=2 {
        let mut file = one_field(vec![
            ("FT", name("Tx")),
            ("Q", Object::Integer(q)),
            ("DA", string("/Helv 10 Tf 0 g")),
        ]);
        file.fill_form(&[("f".to_owned(), text("iiii"))])
            .expect("fills");
        xs.push(first_x(&appearance_text(&mut file)));
    }
    // Width of "iiii" at 10 pt in Helvetica: 4 * 0.222 * 10 = 8.88; the box is 100 wide.
    assert!((xs[0] - 2.0).abs() < 0.01, "left {xs:?}");
    assert!(
        (xs[1] - (2.0 + (96.0 - 8.88) / 2.0)).abs() < 0.05,
        "centre {xs:?}"
    );
    assert!((xs[2] - (2.0 + 96.0 - 8.88)).abs() < 0.05, "right {xs:?}");
    // Wide letters start further left than narrow ones.
    let mut file = one_field(vec![
        ("FT", name("Tx")),
        ("Q", Object::Integer(2)),
        ("DA", string("/Helv 10 Tf 0 g")),
    ]);
    file.fill_form(&[("f".to_owned(), text("WWWW"))])
        .expect("fills");
    assert!(first_x(&appearance_text(&mut file)) < xs[2]);
}

#[test]
fn da_colour_and_size_reach_the_appearance() {
    let cases = [
        ("/Helv 14 Tf 1 0 0 rg", "14 Tf 1 0 0 rg"),
        ("/Helv 9 Tf 0.5 g", "9 Tf 0.5 g"),
        ("/Helv 11 Tf 0 1 1 0 k", "11 Tf 0 1 1 0 k"),
    ];
    for (da, expected) in cases {
        let mut file = one_field(vec![("FT", name("Tx")), ("DA", string(da))]);
        file.fill_form(&[("f".to_owned(), text("x"))])
            .expect("fills");
        let appearance = appearance_text(&mut file);
        assert!(appearance.contains(expected), "{da}: {appearance}");
    }
    // A broken /DA falls back to black and a fitted size.
    let mut file = one_field(vec![("FT", name("Tx")), ("DA", string("/Helv x Tf nan g"))]);
    file.fill_form(&[("f".to_owned(), text("x"))])
        .expect("fills");
    assert!(appearance_text(&mut file).contains(" Tf 0 g"));
}

#[test]
fn size_zero_shrinks_a_long_line_to_fit_the_width() {
    let mut file = one_field(vec![("FT", name("Tx")), ("DA", string("/Helv 0 Tf 0 g"))]);
    let long = "W".repeat(40);
    file.fill_form(&[("f".to_owned(), text(&long))])
        .expect("fills");
    let appearance = appearance_text(&mut file);
    let size: f64 = appearance
        .split("/Helv ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|size| size.parse().ok())
        .expect("a size");
    // 40 * 0.944 em in 96 pt is about 2.5 pt, held at the 4 pt floor.
    assert!((size - 4.0).abs() < 0.01, "size {size}");
    let mut file = one_field(vec![("FT", name("Tx")), ("DA", string("/Helv 0 Tf 0 g"))]);
    file.fill_form(&[("f".to_owned(), text("hi"))])
        .expect("fills");
    assert!(appearance_text(&mut file).contains("/Helv 12 Tf"));
}

fn list_box(flags: i64) -> PdfFile {
    one_field(vec![
        ("FT", name("Ch")),
        ("Ff", Object::Integer(flags)),
        (
            "Opt",
            Object::Array(vec![string("red"), string("green"), string("blue")]),
        ),
    ])
}

fn list_of(items: &[&str]) -> FormValue {
    FormValue::List(items.iter().map(|item| (*item).to_owned()).collect())
}

#[test]
fn a_multi_select_list_box_takes_several_choices() {
    let mut file = list_box(1 << 21);
    file.fill_form(&[("f".to_owned(), list_of(&["blue", "red"]))])
        .expect("fills");
    let bytes = file.to_bytes().expect("saves");
    let field = open(&bytes).form_fields().remove(0);
    assert!(field.multi_select);
    assert_eq!(field.kind, FormFieldKind::ListBox);
    assert_eq!(field.value, "red, blue");
    let doc = lopdf::Document::load_mem(&bytes).expect("loads");
    let widget = doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find(|dict| dict.get(b"I").is_ok())
        .expect("the field has /I");
    let indices: Vec<i64> = widget
        .get(b"I")
        .and_then(Object::as_array)
        .expect("array")
        .iter()
        .filter_map(|item| item.as_i64().ok())
        .collect();
    assert_eq!(indices, [0, 2]);
    assert!(appearance_text(&mut file).contains("0.6 0.75 0.85 rg"));
    // Empty clears it.
    file.fill_form(&[("f".to_owned(), list_of(&[]))])
        .expect("fills");
    assert_eq!(file.form_fields()[0].value, "");
}

#[test]
fn a_single_select_list_box_refuses_several_and_unknown_choices() {
    let single = list_box(0);
    assert!(!single.form_fields()[0].multi_select);
    let error = single.fill_form(&[("f".to_owned(), list_of(&["red", "blue"]))]);
    assert!(matches!(
        error,
        Err(pdftouch_pdf::FileError::Form(FormError::WrongType { .. }))
    ));
    single
        .fill_form(&[("f".to_owned(), list_of(&["green"]))])
        .expect("one is fine");
    assert_eq!(single.form_fields()[0].value, "green");
    let multi = list_box(1 << 21);
    let error = multi.fill_form(&[("f".to_owned(), list_of(&["red", "pink"]))]);
    assert!(matches!(
        error,
        Err(pdftouch_pdf::FileError::Form(FormError::NotAnOption { .. }))
    ));
    assert_eq!(multi.form_fields()[0].value, "", "nothing was kept");
    // A list is not text for a text box.
    let text_box = one_field(vec![("FT", name("Tx"))]);
    assert!(
        text_box
            .fill_form(&[("f".to_owned(), list_of(&["a"]))])
            .is_err()
    );
}

#[test]
fn turkish_letters_are_drawn_with_their_own_glyphs_not_question_marks() {
    let mut file = one_field(vec![("FT", name("Tx")), ("DA", string("/Helv 12 Tf 0 g"))]);
    file.fill_form(&[("f".to_owned(), text("ğĞşŞıİ\u{FFFD}"))])
        .expect("fills");
    let appearance = appearance_text(&mut file);
    // Codes 1..=6 for the six Turkish letters, `?` (3F) for what WinAnsi lacks.
    assert!(appearance.contains("<0102030405063F>"), "{appearance}");
    let bytes = file.to_bytes().expect("saves");
    let doc = lopdf::Document::load_mem(&bytes).expect("loads");
    let glyphs: Vec<String> = doc
        .objects
        .values()
        .filter_map(|object| {
            let Object::Stream(stream) = object else {
                return None;
            };
            let Ok(Object::Dictionary(resources)) = stream.dict.get(b"Resources") else {
                return None;
            };
            let Ok(Object::Dictionary(fonts)) = resources.get(b"Font") else {
                return None;
            };
            let Ok(Object::Dictionary(font)) = fonts.get(b"Helv") else {
                return None;
            };
            let Ok(Object::Dictionary(encoding)) = font.get(b"Encoding") else {
                return None;
            };
            let Ok(Object::Array(items)) = encoding.get(b"Differences") else {
                return None;
            };
            Some(
                items
                    .iter()
                    .filter_map(|item| match item {
                        Object::Name(glyph) => String::from_utf8(glyph.clone()).ok(),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        })
        .collect();
    assert!(
        glyphs
            .iter()
            .any(|g| g == "gbreve Gbreve scedilla Scedilla dotlessi Idotaccent"),
        "{glyphs:?}"
    );
}

#[test]
fn turkish_letters_count_with_their_glyph_widths() {
    let mut file = one_field(vec![
        ("FT", name("Tx")),
        ("DA", string("/Helv 10 Tf 0 g")),
        ("Q", Object::Integer(2)),
    ]);
    // Right-aligned: x = 2 + 96 - width; ı is 278, ğ 556, Ş 667 -> 1.501 em at 10 pt.
    file.fill_form(&[("f".to_owned(), text("ığŞ"))])
        .expect("fills");
    let x = first_x(&appearance_text(&mut file));
    assert!((x - (2.0 + 96.0 - 15.01)).abs() < 0.05, "x {x}");
}

#[test]
fn winansi_high_characters_get_their_own_codes_and_widths() {
    let mut file = one_field(vec![("FT", name("Tx")), ("DA", string("/Helv 12 Tf 0 g"))]);
    file.fill_form(&[("f".to_owned(), text("€…™–Ÿž"))])
        .expect("fills");
    let appearance = appearance_text(&mut file);
    assert!(appearance.contains("<808599969F9E>"), "{appearance}");
    // Right-aligned width: € 556 + … 1000 + ™ 1000 = 2.556 em at 10 pt.
    let mut file = one_field(vec![
        ("FT", name("Tx")),
        ("DA", string("/Helv 10 Tf 0 g")),
        ("Q", Object::Integer(2)),
    ]);
    file.fill_form(&[("f".to_owned(), text("€…™"))])
        .expect("fills");
    let x = first_x(&appearance_text(&mut file));
    assert!((x - (2.0 + 96.0 - 25.56)).abs() < 0.05, "x {x}");
}

fn tall_list(q: i64, count: usize) -> PdfFile {
    let options: Vec<Object> = (0..count).map(|n| string(&format!("o{n}"))).collect();
    one_field(vec![
        ("FT", name("Ch")),
        ("Q", Object::Integer(q)),
        ("DA", string("/Helv 10 Tf 0 g")),
        ("Opt", Object::Array(options)),
    ])
}

fn has_ti(file: &mut PdfFile) -> Option<i64> {
    let bytes = file.to_bytes().expect("saves");
    let doc = lopdf::Document::load_mem(&bytes).expect("loads");
    doc.objects
        .values()
        .filter_map(|object| object.as_dict().ok())
        .find_map(|dict| dict.get(b"TI").ok().and_then(|ti| ti.as_i64().ok()))
}

#[test]
fn a_list_box_scrolls_to_the_chosen_option_and_writes_ti() {
    // 20 pt high, 10 pt font: one line is visible (floor(16 / 11.5) = 1).
    let mut file = tall_list(0, 10);
    file.fill_form(&[("f".to_owned(), list_of(&["o7"]))])
        .expect("fills");
    let appearance = appearance_text(&mut file);
    assert!(appearance.contains("<6F37>"), "{appearance}");
    assert!(!appearance.contains("<6F30>"), "{appearance}");
    assert!(appearance.contains("0.6 0.75 0.85 rg"), "{appearance}");
    assert_eq!(has_ti(&mut file), Some(7));
    // A chosen first option needs no scrolling and clears /TI.
    file.fill_form(&[("f".to_owned(), list_of(&["o0"]))])
        .expect("fills");
    assert_eq!(has_ti(&mut file), None);
}

#[test]
fn a_list_box_aligns_its_lines_by_q() {
    let mut xs = Vec::new();
    for q in 0..=2 {
        let mut file = tall_list(q, 3);
        file.fill_form(&[("f".to_owned(), list_of(&["o0"]))])
            .expect("fills");
        xs.push(first_x(&appearance_text(&mut file)));
    }
    // "o0" at 10 pt: (556 + 556) / 100 = 11.12; the usable width is 92.
    assert!((xs[0] - 4.0).abs() < 0.01, "{xs:?}");
    assert!(
        (xs[1] - (4.0 + (92.0 - 11.12) / 2.0)).abs() < 0.05,
        "{xs:?}"
    );
    assert!((xs[2] - (4.0 + 92.0 - 11.12)).abs() < 0.05, "{xs:?}");
}

/// A check box of two widgets, "nein" and "ja" (not a radio group): one page, `/DV` "nein",
/// required.
fn two_state_check() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let field = doc.add_object(Object::Dictionary(dict(vec![
        ("FT", name("Btn")),
        ("Ff", Object::Integer(1 << 1)),
        ("T", string("zuzug")),
        ("DV", name("nein")),
        ("V", name("Off")),
    ])));
    let mut kids = Vec::new();
    for (state, left) in [("nein", 50), ("ja", 100)] {
        let appearance = on_off_appearance(&mut doc, state);
        let widget = doc.add_object(Object::Dictionary(dict(vec![
            ("Type", name("Annot")),
            ("Subtype", name("Widget")),
            ("Parent", Object::Reference(field)),
            ("AS", name("Off")),
            ("AP", appearance),
            ("Rect", rect(left, 600, left + 14, 614)),
        ])));
        kids.push(Object::Reference(widget));
    }
    if let Ok(dict) = doc.get_dictionary_mut(field) {
        dict.set("Kids", Object::Array(kids.clone()));
    }
    doc.objects.insert(
        page_id,
        Object::Dictionary(dict(vec![
            ("Type", name("Page")),
            ("Parent", Object::Reference(pages_id)),
            ("MediaBox", rect(0, 0, 612, 792)),
            ("Annots", Object::Array(kids)),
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
            Object::Dictionary(dict(vec![(
                "Fields",
                Object::Array(vec![Object::Reference(field)]),
            )])),
        ),
    ])));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("saves");
    bytes
}

#[test]
fn a_check_box_of_two_widgets_takes_the_on_state_of_the_second() {
    let file = open(&two_state_check());
    let field = &file.form_fields()[0];
    assert_eq!(field.kind, FormFieldKind::CheckBox);
    assert_eq!(field.options, ["nein", "ja"]);
    assert!(field.required);
    assert_eq!(field.default, "nein");
    let states: Vec<Option<&str>> = field
        .widgets
        .iter()
        .map(|widget| widget.on_state.as_deref())
        .collect();
    assert_eq!(states, [Some("nein"), Some("ja")]);
    assert_eq!(field.widgets[1].rect, Some([100.0, 600.0, 114.0, 614.0]));
    assert_eq!(field.widgets[1].page, Some(0));

    file.fill_form(&[("zuzug".into(), text("ja"))]).expect("ja");
    assert_eq!(file.form_fields()[0].value, "ja");
    file.fill_form(&[("zuzug".into(), text(""))]).expect("off");
    assert_eq!(file.form_fields()[0].value, "");
    assert!(matches!(
        file.fill_form(&[("zuzug".into(), text("vielleicht"))]),
        Err(pdftouch_pdf::FileError::Form(FormError::NotAnOption { .. }))
    ));
}

#[test]
fn a_viewer_redraw_is_asked_for_only_when_needed() {
    let asks = |file: &PdfFile| {
        let bytes = file.bytes().expect("bytes");
        String::from_utf8_lossy(&bytes).contains("NeedAppearances")
    };
    let fill = |file: &PdfFile, value: &str| {
        file.fill_form(&[(String::from("f"), text(value))])
            .expect("filled");
    };
    let entries = || vec![("FT", name("Tx")), ("Rect", rect(0, 0, 100, 20))];
    let plain = one_field(entries());
    fill(&plain, "Berlin \u{15F}?");
    assert!(!asks(&plain), "the simple appearance draws these");
    fill(&plain, "\u{4E2D}");
    assert!(asks(&plain), "Helvetica has no glyph for this one");
    let mut framed = entries();
    let border = Object::Array(vec![Object::Integer(0)]);
    framed.push(("MK", Object::Dictionary(dict(vec![("BC", border)]))));
    let framed = one_field(framed);
    fill(&framed, "Berlin");
    assert!(asks(&framed), "a viewer redraws the frame");
}
