//! New page objects: text, image, line, rectangle.
//!
//! Verified byte for byte against the Python `insert.py` with the `dump_inserts` example
//! over 1560 insertions; these tests keep the behaviour pinned from here on.

use std::collections::BTreeMap;

use pdftouch_core::editor::{EditError, NewObject, PageEditor, PageModel, ResourceCategory, Rgb};
use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::insert::{
    LEADING, Placement, Point, RectStyle, SCREEN_DPI, Stroke, add_image, add_line, add_rect,
    add_text, image_dpi, upright,
};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::lexer::Name;
use pdftouch_core::matrix::Matrix;

/// The fonts a document owns, by the index the tests use as a resource handle.
const HELVETICA: usize = 0;
const TWO_BYTE: usize = 1;

/// A page whose `/Font` and `/XObject` buckets start empty unless a test fills them.
#[derive(Default)]
struct TestModel {
    fonts: BTreeMap<String, usize>,
    xobjects: BTreeMap<String, usize>,
    loaded: BTreeMap<String, FontInfo>,
    gstates: Vec<String>,
}

/// The two fonts the document owns.
fn owned_font(index: usize) -> FontInfo {
    let simple = FontInfo {
        base_font: "Helvetica".to_owned(),
        has_widths: true,
        cmap_supported: true,
        code_bytes: CodeBytes::One,
        widths: (32..=126).map(|code| (code, 500.0)).collect(),
        simple_map: (32..=126)
            .map(|code| (code, char::from(code as u8).to_string()))
            .collect(),
        ..FontInfo::default()
    };
    if index == HELVETICA {
        return simple;
    }
    FontInfo {
        base_font: "Gomulu".to_owned(),
        is_type0: true,
        code_bytes: CodeBytes::Two,
        to_unicode: [(3, "A"), (4, "B")]
            .into_iter()
            .map(|(code, text)| (code, text.to_owned()))
            .collect(),
        ..simple
    }
}

impl TestModel {
    /// The page's fonts, read again the way the Python original reloads them.
    fn load_fonts(&mut self) {
        self.loaded = self
            .fonts
            .iter()
            .map(|(name, index)| {
                let mut info = owned_font(*index);
                info.resource_name = name.clone();
                (name.clone(), info)
            })
            .collect();
    }
}

impl Resources for TestModel {
    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.loaded.get(name)
    }
}

impl PageModel for TestModel {
    type Resource = usize;

    fn add_resource(&mut self, category: ResourceCategory, resource: usize) -> Name {
        let bucket = match category {
            ResourceCategory::Font => &mut self.fonts,
            // insert only ever adds a font or an XObject
            _ => &mut self.xobjects,
        };
        if let Some((name, _)) = bucket.iter().find(|(_, index)| **index == resource) {
            return Name::new(name.clone());
        }
        let name = (1usize..)
            .map(|n| {
                format!(
                    "{}{n}",
                    category
                        .prefix()
                        .expect("insert adds only fonts and xobjects")
                )
            })
            .find(|name| !bucket.contains_key(name))
            .expect("there is always a free number");
        bucket.insert(name.clone(), resource);
        if category == ResourceCategory::Font {
            self.load_fonts();
        }
        Name::new(name)
    }

    fn alpha_state(&mut self, _fill: f64, _stroke: f64) -> Name {
        let name = (1usize..)
            .map(|n| format!("GSa{n}"))
            .find(|name| !self.gstates.contains(name))
            .expect("there is always a free number");
        self.gstates.push(name.clone());
        Name::new(name)
    }
}

/// An editor over a page with this content and no resources of its own.
fn open(content: &str) -> PageEditor<TestModel> {
    PageEditor::new(TestModel::default(), content.as_bytes().to_vec())
        .expect("content must tokenize")
}

/// The working content as text, which makes a failing assertion readable.
fn text(editor: &PageEditor<TestModel>) -> String {
    String::from_utf8_lossy(editor.data()).into_owned()
}

/// Black, the colour most of these tests use.
const BLACK: Rgb = Rgb::new(0.0, 0.0, 0.0);

/// The origin most of these tests place at.
fn at() -> Placement {
    Placement::at(Point::new(10.0, 20.0))
}

// ------------------------------------------------------------------------ text

#[test]
fn text_is_appended_with_a_full_text_state() {
    let mut editor = open("");
    let new = add_text(&mut editor, HELVETICA, "AB", 12.0, BLACK, &at()).expect("one object");
    assert_eq!(new, 0..1);
    assert_eq!(
        text(&editor),
        "q\nBT /Fpe1 12 Tf 0 Tc 0 Tw 100 Tz 0 TL 0 Ts 0 Tr 0 0 0 rg \
         1 0 0 1 10 20 Tm (AB) Tj ET\nQ"
    );
}

#[test]
fn every_line_after_the_first_moves_down_by_the_leading() {
    let mut editor = open("");
    add_text(&mut editor, HELVETICA, "A\nB", 10.0, BLACK, &at()).expect("two objects");
    assert!(text(&editor).contains("(A) Tj 0 -12 Td (B) Tj"));
    assert_eq!(LEADING, 1.2);
}

#[test]
fn an_empty_line_still_moves_down() {
    let mut editor = open("");
    let new = add_text(&mut editor, HELVETICA, "A\n\nB", 10.0, BLACK, &at()).expect("objects");
    assert!(text(&editor).contains("(A) Tj 0 -12 Td 0 -12 Td (B) Tj"));
    assert_eq!(new.len(), 2); // the blank line draws nothing
}

#[test]
fn the_three_line_endings_are_all_the_same_ending() {
    let one = |content: &str| {
        let mut editor = open("");
        add_text(&mut editor, HELVETICA, content, 10.0, BLACK, &at()).expect("objects");
        text(&editor)
    };
    assert_eq!(one("A\r\nB"), one("A\nB"));
    assert_eq!(one("A\rB"), one("A\nB"));
}

#[test]
fn a_two_byte_font_writes_its_text_as_hex() {
    let mut editor = open("");
    add_text(&mut editor, TWO_BYTE, "AB", 12.0, BLACK, &at()).expect("one object");
    assert!(text(&editor).contains("<00030004> Tj"));
}

#[test]
fn the_colour_is_clamped_and_text_with_no_text_is_refused() {
    let mut editor = open("");
    add_text(
        &mut editor,
        HELVETICA,
        "A",
        12.0,
        Rgb::new(2.0, -1.0, 0.5),
        &at(),
    )
    .expect("one object");
    assert!(text(&editor).contains("1 0 0.5 rg"));

    for empty in ["", "\n", "\n\n\n"] {
        assert_eq!(
            add_text(&mut editor, HELVETICA, empty, 12.0, BLACK, &at()),
            Err(EditError::NoText)
        );
    }
}

#[test]
fn a_font_size_of_zero_or_less_is_refused() {
    let mut editor = open("");
    for size in [0.0, -3.0] {
        assert_eq!(
            add_text(&mut editor, HELVETICA, "A", size, BLACK, &at()),
            Err(EditError::NonPositiveSize(NewObject::Text))
        );
    }
}

#[test]
fn a_character_the_font_has_no_glyph_for_is_refused() {
    let mut editor = open("");
    assert!(matches!(
        add_text(&mut editor, HELVETICA, "Sarı", 12.0, BLACK, &at()),
        Err(EditError::Glyphs(_))
    ));
    // nothing was written: the content is still empty
    assert_eq!(text(&editor), "");
}

#[test]
fn a_rotated_page_gets_an_upright_text_matrix() {
    let mut editor = open("");
    let placement = Placement {
        origin: Point::new(10.0, 20.0),
        right: Point::new(0.0, 1.0),
        up: Point::new(-1.0, 0.0),
    };
    add_text(&mut editor, HELVETICA, "A", 12.0, BLACK, &placement).expect("one object");
    assert!(text(&editor).contains("0 1 -1 0 10 20 Tm"));
}

// ----------------------------------------------------------------- resources

#[test]
fn a_new_resource_gets_this_programs_own_name_and_is_reused() {
    let mut editor = open("");
    add_text(&mut editor, HELVETICA, "A", 12.0, BLACK, &at()).expect("one object");
    add_text(&mut editor, HELVETICA, "B", 12.0, BLACK, &at()).expect("one object");
    add_text(&mut editor, TWO_BYTE, "A", 12.0, BLACK, &at()).expect("one object");
    assert_eq!(
        editor.model().fonts.keys().cloned().collect::<Vec<_>>(),
        vec!["Fpe1".to_owned(), "Fpe2".to_owned()]
    );
    assert_eq!(editor.model().fonts["Fpe1"], HELVETICA);
}

#[test]
fn a_name_the_page_already_uses_is_stepped_over() {
    let mut model = TestModel::default();
    model.fonts.insert("Fpe1".to_owned(), TWO_BYTE);
    model.xobjects.insert("Impe1".to_owned(), 0);
    model.xobjects.insert("Impe3".to_owned(), 1);
    model.load_fonts();
    let mut editor = PageEditor::new(model, Vec::new()).expect("empty content");

    add_text(&mut editor, HELVETICA, "A", 12.0, BLACK, &at()).expect("one object");
    assert!(editor.model().fonts.contains_key("Fpe2"));
    add_image(&mut editor, 7, &at(), 10.0, 10.0).expect("one object");
    assert!(editor.model().xobjects.contains_key("Impe2"));
}

// ----------------------------------------------------------------------- image

#[test]
fn an_image_is_placed_by_a_matrix_that_carries_its_size() {
    let mut editor = open("");
    assert_eq!(add_image(&mut editor, 0, &at(), 100.0, 50.0), Ok(0));
    assert_eq!(text(&editor), "q\n100 0 0 50 10 20 cm /Impe1 Do\nQ");
}

#[test]
fn a_rotated_page_gets_an_upright_image_matrix() {
    let mut editor = open("");
    let placement = Placement {
        origin: Point::new(10.0, 20.0),
        right: Point::new(0.0, 1.0),
        up: Point::new(-1.0, 0.0),
    };
    add_image(&mut editor, 0, &placement, 100.0, 50.0).expect("one object");
    assert!(text(&editor).contains("0 100 -50 0 10 20 cm"));
}

#[test]
fn an_image_with_no_size_is_refused() {
    let mut editor = open("");
    for (width, height) in [(0.0, 50.0), (100.0, 0.0), (-1.0, 50.0)] {
        assert_eq!(
            add_image(&mut editor, 0, &at(), width, height),
            Err(EditError::NonPositiveSize(NewObject::Image))
        );
    }
}

// --------------------------------------------------------------------- shapes

#[test]
fn a_line_is_drawn_with_a_plain_solid_stroke() {
    let mut editor = open("");
    let stroke = Stroke {
        color: Rgb::new(1.0, 0.0, 0.0),
        width: 3.5,
    };
    assert_eq!(
        add_line(
            &mut editor,
            Point::new(0.0, 0.0),
            Point::new(100.0, 50.0),
            stroke
        ),
        Ok(0)
    );
    assert_eq!(
        text(&editor),
        "q\n3.5 w [] 0 d 0 J 0 j 1 0 0 RG 0 0 m 100 50 l S\nQ"
    );
}

#[test]
fn a_negative_stroke_width_is_drawn_as_the_thinnest_line() {
    let mut editor = open("");
    add_line(
        &mut editor,
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Stroke {
            width: -2.0,
            ..Stroke::default()
        },
    )
    .expect("one object");
    assert!(text(&editor).contains("0 w ["));
}

#[test]
fn a_line_of_no_length_is_still_an_object() {
    let mut editor = open("");
    // Invariant 2 drops a lone moveto; a moveto with a lineto is a path even when the
    // two points are the same, so the guard in `add_line` is only a safety net
    assert_eq!(
        add_line(
            &mut editor,
            Point::new(10.0, 10.0),
            Point::new(10.0, 10.0),
            Stroke::default()
        ),
        Ok(0)
    );
    assert!(text(&editor).contains("10 10 m 10 10 l S"));
}

#[test]
fn a_rectangle_is_painted_the_way_its_two_colours_say() {
    let paint = |style: RectStyle| {
        let mut editor = open("");
        add_rect(
            &mut editor,
            Point::new(0.0, 0.0),
            Point::new(100.0, 50.0),
            &style,
        )
        .expect("one object");
        text(&editor)
    };
    let stroke = Some(Stroke::default());
    let fill = Some(Rgb::new(1.0, 0.0, 0.0));
    assert!(paint(RectStyle { stroke, fill: None }).ends_with("0 0 100 50 re S\nQ"));
    assert!(paint(RectStyle { stroke: None, fill }).ends_with("0 0 100 50 re f\nQ"));
    assert!(paint(RectStyle { stroke, fill }).ends_with("0 0 100 50 re B\nQ"));
    // neither colour: stroked in whatever colour the page ends in
    assert!(
        paint(RectStyle {
            stroke: None,
            fill: None
        })
        .ends_with("0 0 100 50 re S\nQ")
    );
}

#[test]
fn a_rectangle_is_measured_from_whichever_corners_it_is_given() {
    let mut editor = open("");
    add_rect(
        &mut editor,
        Point::new(100.0, 50.0),
        Point::new(0.0, 0.0),
        &RectStyle {
            stroke: Some(Stroke::default()),
            fill: None,
        },
    )
    .expect("one object");
    assert!(text(&editor).contains("0 0 100 50 re"));
}

#[test]
fn a_rectangle_with_one_side_is_still_a_rectangle_but_a_point_is_not() {
    let mut editor = open("");
    let style = RectStyle {
        stroke: Some(Stroke::default()),
        fill: None,
    };
    assert_eq!(
        add_rect(
            &mut editor,
            Point::new(10.0, 10.0),
            Point::new(60.0, 10.0),
            &style
        ),
        Ok(0)
    );
    assert_eq!(
        add_rect(
            &mut editor,
            Point::new(10.0, 10.0),
            Point::new(10.0, 10.0),
            &style
        ),
        Err(EditError::NonPositiveSize(NewObject::Rect))
    );
}

// ------------------------------------------------------------------ placement

#[test]
fn an_unrotated_page_points_right_and_up_the_way_the_page_does() {
    let (right, up) = upright(Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, 100.0)).expect("invertible");
    assert_eq!(right, Point::new(1.0, 0.0));
    assert_eq!(up, Point::new(0.0, 1.0));
}

#[test]
fn a_quarter_turned_page_points_right_along_the_page_s_y_axis() {
    // a page shown rotated 90 degrees: screen right is page up
    let (right, up) = upright(Matrix::new(0.0, 1.0, 1.0, 0.0, 0.0, 0.0)).expect("invertible");
    assert_eq!(right, Point::new(0.0, 1.0));
    assert_eq!(up, Point::new(-1.0, 0.0));
}

#[test]
fn a_page_with_no_inverse_has_no_upright_directions() {
    assert_eq!(upright(Matrix::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)), None);
    assert_eq!(
        Placement::upright_on(
            Point::new(0.0, 0.0),
            Matrix::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        ),
        None
    );
}

// ----------------------------------------------------------------- image size

#[test]
fn an_image_file_that_says_nothing_sensible_is_placed_at_screen_resolution() {
    assert_eq!(image_dpi(Some((300.0, 300.0))), (300.0, 300.0));
    assert_eq!(image_dpi(None), (SCREEN_DPI, SCREEN_DPI));
    assert_eq!(image_dpi(Some((0.0, 0.0))), (SCREEN_DPI, SCREEN_DPI));
    assert_eq!(image_dpi(Some((1.0, 300.0))), (SCREEN_DPI, SCREEN_DPI));
    assert_eq!(image_dpi(Some((300.0, 9.0))), (SCREEN_DPI, SCREEN_DPI));
    // a zero on one axis only still falls back to the screen on that axis
    assert_eq!(image_dpi(Some((0.0, 300.0))), (SCREEN_DPI, 300.0));
}

// -------------------------------------------------------- isolation from the page

#[test]
fn a_new_object_is_isolated_from_the_transform_the_page_leaves_behind() {
    let mut editor = open("2 0 0 2 10 20 cm 0 0 5 5 re f");
    add_line(
        &mut editor,
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Stroke::default(),
    )
    .expect("one object");
    // the appended block cancels the CTM before it draws
    assert!(text(&editor).contains("q\n0.5 0 0 0.5 -5 -10 cm\n1 w"));
}

#[test]
fn a_new_object_is_isolated_from_the_opacity_the_page_leaves_behind() {
    let mut editor = open("/GS0 gs 0 0 5 5 re f");
    add_line(
        &mut editor,
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Stroke::default(),
    )
    .expect("one object");
    assert!(text(&editor).contains("/GSa1 gs"));
}
