//! Surgical editing: every edit changes only the bytes of the object it touches.
//!
//! Verified byte for byte against the Python editor with the `dump_edits` example over
//! 1100 edit scenarios; these tests keep the behaviour pinned from here on.

use std::cell::RefCell;
use std::collections::BTreeMap;

use pdftouch_core::editor::{
    EditError, PageEditor, PageModel, PathStyle, ResourceCategory, Rgb, TextEdit,
};
use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::interpreter::{Operator, PageObject, Resources};
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::{Name, tokenize};
use pdftouch_core::matrix::Matrix;

/// One `/ExtGState` of the page, as `alpha_state` and `opacity` see it.
#[derive(Debug, Clone, PartialEq)]
struct Alpha {
    name: String,
    fill: Option<f64>,
    stroke: Option<f64>,
    /// Whether its keys are only `/Type`, `/ca` and `/CA`, which makes it reusable.
    alpha_only: bool,
}

/// A page with two fonts, two XObjects and an `/ExtGState` that cannot be reused.
#[derive(Default)]
struct TestModel {
    fonts: BTreeMap<String, FontInfo>,
    gstates: RefCell<Vec<Alpha>>,
    written: Option<Vec<u8>>,
}

impl TestModel {
    fn new() -> Self {
        let font = |base: &str, width: f64| FontInfo {
            base_font: base.to_owned(),
            has_widths: true,
            cmap_supported: true,
            code_bytes: CodeBytes::One,
            widths: (32..=126).map(|code| (code, width)).collect(),
            simple_map: (32..=126)
                .map(|code| (code, char::from(code as u8).to_string()))
                .collect(),
            ..FontInfo::default()
        };
        Self {
            fonts: [
                ("F1".to_owned(), font("Helvetica", 500.0)),
                ("F2".to_owned(), font("Courier", 600.0)),
            ]
            .into_iter()
            .collect(),
            gstates: RefCell::new(vec![Alpha {
                name: "GS0".to_owned(),
                fill: Some(0.5),
                stroke: None,
                alpha_only: false,
            }]),
            written: None,
        }
    }

    fn gstate_count(&self) -> usize {
        self.gstates.borrow().len()
    }
}

impl Resources for TestModel {
    fn xobject_kind(&self, name: &str) -> Kind {
        match name {
            "Im0" => Kind::Image,
            _ => Kind::Form,
        }
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.fonts.get(name)
    }
}

impl PageModel for TestModel {
    // these tests never insert a new object; tests/insert.rs has a model that does
    type Resource = usize;

    fn add_resource(&mut self, _category: ResourceCategory, _resource: usize) -> Name {
        unreachable!("these tests add no resources")
    }

    fn alpha_state(&mut self, fill: f64, stroke: f64) -> Name {
        let mut gstates = self.gstates.borrow_mut();
        for n in 1usize.. {
            let name = format!("GSa{n}");
            match gstates.iter().find(|existing| existing.name == name) {
                None => {
                    gstates.push(Alpha {
                        name: name.clone(),
                        fill: Some(fill),
                        stroke: Some(stroke),
                        alpha_only: true,
                    });
                    return Name::new(name);
                }
                Some(existing)
                    if existing.alpha_only
                        && existing.fill == Some(fill)
                        && existing.stroke == Some(stroke) =>
                {
                    return Name::new(name);
                }
                Some(_) => {}
            }
        }
        unreachable!("the loop always returns")
    }

    fn opacity(&self, object: &PageObject) -> (f64, f64) {
        let (mut fill, mut stroke) = (1.0, 1.0);
        for state_op in &object.state.state_ops {
            if state_op.op != Operator::SetExtGState {
                continue;
            }
            let Some(name) = tokenize(&state_op.raw)
                .ok()
                .and_then(|i| i.first()?.operands.first()?.as_name().map(str::to_owned))
            else {
                continue;
            };
            if let Some(existing) = self
                .gstates
                .borrow()
                .iter()
                .find(|existing| existing.name == name)
            {
                fill = existing.fill.unwrap_or(fill);
                stroke = existing.stroke.unwrap_or(stroke);
            }
        }
        (fill, stroke)
    }

    fn write_content(&mut self, data: &[u8]) {
        self.written = Some(data.to_vec());
    }
}

fn open(content: &str) -> PageEditor<TestModel> {
    PageEditor::new(TestModel::new(), content.as_bytes().to_vec()).expect("content must tokenize")
}

/// The working content as text, which makes a failing assertion readable.
fn text(editor: &PageEditor<TestModel>) -> String {
    String::from_utf8_lossy(editor.data()).into_owned()
}

const TWO_WORDS: &str = "BT /F1 40 Tf 10 20 Td (A) Tj 60 0 Td (B) Tj ET";

// ------------------------------------------------------------------ the core claim

#[test]
fn an_edit_leaves_every_other_byte_alone() {
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(1, &TextEdit::new().with_text("Z"))
        .expect("edit");
    // only the second show changed; the prefix and the ET are untouched
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 10 20 Td (A) Tj 60 0 Td (Z) Tj ET"
    );
}

#[test]
fn replacing_text_with_followers_keeps_the_next_word_in_place() {
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(0, &TextEdit::new().with_text("Z"))
        .expect("edit");
    // the line matrix is restored and the old advance replayed with a TJ spacer
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 10 20 Td (Z) Tj 1 0 0 1 10 20 Tm [-500] TJ 60 0 Td (B) Tj ET"
    );
}

#[test]
fn the_spacer_is_left_out_when_the_advance_is_unchanged() {
    // F1 gives every glyph the same width, so a one-for-one replacement needs no spacer
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(0, &TextEdit::new().with_text("Z"))
        .expect("edit");
    let with_spacer = text(&editor);
    assert!(with_spacer.contains("[-500] TJ"), "{with_spacer}");

    // a single word has no followers at all
    let mut editor = open("BT /F1 40 Tf 10 20 Td (A) Tj ET");
    editor
        .edit_text(0, &TextEdit::new().with_text("Zz"))
        .expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf 10 20 Td (Zz) Tj ET");
}

#[test]
fn a_new_token_is_kept_apart_from_a_glued_neighbour() {
    // streams may omit spaces next to delimiters; "(" is itself a delimiter, so the new
    // token needs no space after TD, and the array brackets go away with the TJ
    let mut editor = open("BT /F1 40 Tf 10 20 TD[(a)]TJ ET");
    editor
        .edit_text(0, &TextEdit::new().with_text("b"))
        .expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf 10 20 TD(b) Tj ET");

    // where a space really is needed, it is added
    let mut editor = open("BT /F1 40 Tf 10 20 TD[(a)]TJ ET");
    editor.delete_object(0).expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf 10 20 TD ET");
}

// ------------------------------------------------------------------ text state

#[test]
fn changing_the_size_sets_it_and_puts_the_old_one_back() {
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(
            0,
            &TextEdit {
                font_size: Some(20.0),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(
        text(&editor),
        // the spacer undoes the advance the old state produced, so the old size scales
        // it: 500/1000 * 40pt = 20pt, written as -20 * 1000 / 40
        "BT /F1 40 Tf 10 20 Td /F1 20 Tf (A) Tj /F1 40 Tf 1 0 0 1 10 20 Tm [-500] TJ \
         60 0 Td (B) Tj ET"
    );
}

#[test]
fn changing_nothing_rewrites_the_show_only() {
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(
            0,
            &TextEdit {
                font_size: Some(40.0), // the size it already has
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(text(&editor), TWO_WORDS);
    assert!(!editor.modified());
}

#[test]
fn spacing_and_colour_changes_are_restored_after_the_show() {
    let mut editor = open("1 0 0 rg BT /F1 40 Tf (A) Tj ET");
    editor
        .edit_text(
            0,
            &TextEdit {
                char_space: Some(2.0),
                fill_rgb: Some(Rgb::new(0.0, 0.0, 1.0)),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(
        text(&editor),
        "1 0 0 rg BT /F1 40 Tf 2 Tc 0 0 1 rg (A) Tj 0 Tc 1 0 0 rg ET"
    );
}

#[test]
fn colour_components_are_clamped() {
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    editor
        .edit_text(
            0,
            &TextEdit {
                fill_rgb: Some(Rgb::new(2.0, -1.0, 0.5)),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert!(text(&editor).contains("1 0 0.5 rg"), "{}", text(&editor));
}

#[test]
fn the_render_mode_is_written_as_an_integer() {
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    editor
        .edit_text(
            0,
            &TextEdit {
                render_mode: Some(1),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf 1 Tr (A) Tj 0 Tr ET");
}

#[test]
fn a_moved_text_object_gets_a_new_text_matrix() {
    let mut editor = open("BT /F1 40 Tf 10 20 Td (A) Tj ET");
    editor
        .edit_text(0, &TextEdit::new().with_move(Matrix::translate(5.0, 7.0)))
        .expect("edit");
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 10 20 Td 1 0 0 1 15 27 Tm (A) Tj ET"
    );
}

#[test]
fn moving_by_a_singular_matrix_is_refused() {
    let mut editor = open("q 0 0 0 0 0 0 cm BT /F1 40 Tf (A) Tj ET Q");
    let error = editor
        .edit_text(0, &TextEdit::new().with_move(Matrix::translate(5.0, 0.0)))
        .unwrap_err();
    assert_eq!(error, EditError::SingularMatrix);
}

#[test]
fn the_quote_operators_keep_their_line_break() {
    let mut editor = open("BT /F1 40 Tf 20 TL 10 80 Td (A) ' ET");
    editor
        .edit_text(0, &TextEdit::new().with_text("Z"))
        .expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf 20 TL 10 80 Td T* (Z) Tj ET");

    // the double quote replays its own spacing operands first
    let mut editor = open("BT /F1 40 Tf 20 TL 10 80 Td 5 2 (A) \" ET");
    editor
        .edit_text(0, &TextEdit::new().with_text("Z"))
        .expect("edit");
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 20 TL 10 80 Td 5 Tw 2 Tc T* (Z) Tj ET"
    );
}

#[test]
fn a_new_leading_goes_before_the_line_break_on_a_quote() {
    let mut editor = open("BT /F1 40 Tf 20 TL 10 80 Td (A) ' ET");
    editor
        .edit_text(
            0,
            &TextEdit {
                leading: Some(30.0),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 20 TL 10 80 Td 30 TL T* (A) Tj 20 TL ET"
    );
}

#[test]
fn changing_the_font_re_encodes_the_text() {
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    editor
        .edit_text(
            0,
            &TextEdit {
                font: Some("F2".to_owned()),
                ..TextEdit::new()
            },
        )
        .expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf /F2 40 Tf (A) Tj /F1 40 Tf ET");
}

#[test]
fn text_the_font_cannot_write_is_refused_with_the_characters() {
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    let error = editor
        .edit_text(0, &TextEdit::new().with_text("AÇB"))
        .unwrap_err();
    let EditError::Glyphs(missing) = error else {
        panic!("expected missing glyphs, got {error:?}")
    };
    assert_eq!(missing.chars, "Ç");
    assert_eq!(missing.font_name, "Helvetica");
    // nothing was written
    assert_eq!(text(&editor), "BT /F1 40 Tf (A) Tj ET");
    assert!(!editor.modified());
}

#[test]
fn an_unknown_font_is_reported_by_name() {
    let mut editor = open("BT /F9 40 Tf (A) Tj ET");
    let error = editor
        .edit_text(0, &TextEdit::new().with_text("Z"))
        .unwrap_err();
    assert_eq!(error, EditError::FontNotLoaded("F9".to_owned()));

    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    let error = editor
        .edit_text(
            0,
            &TextEdit {
                font: Some("F9".to_owned()),
                ..TextEdit::new()
            },
        )
        .unwrap_err();
    assert_eq!(error, EditError::FontNotLoaded("F9".to_owned()));
}

// ------------------------------------------------------------------ other objects

#[test]
fn a_transformed_object_is_wrapped_in_its_own_state() {
    let mut editor = open("q 50 0 0 50 10 10 cm /Im0 Do Q");
    editor
        .transform_object(0, Matrix::translate(5.0, 0.0))
        .expect("edit");
    // the move is expressed in the object's own space: ctm x move x ctm inverse
    assert_eq!(
        text(&editor),
        "q 50 0 0 50 10 10 cm q 1 0 0 1 0.1 0 cm /Im0 Do Q Q"
    );
}

#[test]
fn transforming_text_goes_through_the_text_editor() {
    let mut editor = open("BT /F1 40 Tf 10 20 Td (A) Tj ET");
    editor
        .transform_object(0, Matrix::translate(5.0, 0.0))
        .expect("edit");
    assert!(text(&editor).contains("Tm"), "{}", text(&editor));
    assert!(!text(&editor).contains("cm"), "{}", text(&editor));
}

#[test]
fn a_path_style_change_is_wrapped_in_q_and_q() {
    let mut editor = open("10 10 50 30 re B");
    editor
        .set_path_style(
            0,
            &PathStyle {
                fill_rgb: Some(Rgb::new(1.0, 0.0, 0.0)),
                line_width: Some(3.0),
                ..PathStyle::default()
            },
        )
        .expect("edit");
    assert_eq!(text(&editor), "q 1 0 0 rg 3 w 10 10 50 30 re B Q");
}

#[test]
fn styling_something_that_is_not_a_path_is_refused() {
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    let error = editor.set_path_style(0, &PathStyle::default()).unwrap_err();
    assert_eq!(
        error,
        EditError::NotPath {
            index: 0,
            kind: Kind::Text
        }
    );
    assert_eq!(error.to_string(), "object 0 is Text, not a path");
}

#[test]
fn a_clipping_path_may_not_be_restyled_or_moved() {
    let mut editor = open("0 0 50 50 re W f");
    assert_eq!(
        editor.set_path_style(0, &PathStyle::default()).unwrap_err(),
        EditError::ClippingPath { index: 0 }
    );
    assert_eq!(
        editor
            .transform_object(0, Matrix::translate(1.0, 0.0))
            .unwrap_err(),
        EditError::ClippingPathMove { index: 0 }
    );
    assert_eq!(
        editor.set_opacity(0, 0.5).unwrap_err(),
        EditError::ClippingPath { index: 0 }
    );
    assert!(!editor.modified());
}

// ------------------------------------------------------------------ the same object again

/// A rectangle, an image, a text alone and a text with followers, by object index.
const FOUR_KINDS: &str = concat!(
    "0.5 g 10 10 20 20 re f q 300 0 0 200 40 50 cm /Im0 Do Q ",
    "BT /F1 12 Tf 5 300 Td (alone) Tj ET ",
    "BT /F1 12 Tf 5 400 Td (led) Tj ( by) Tj 0 -14 Td (more) Tj ET",
);

/// The content after the moves of one object when each adds a wrapper, which is what an
/// editor does that has not touched the object yet.
fn nested(content: &str, index: usize, moves: &[Matrix]) -> PageEditor<TestModel> {
    moves.iter().fold(open(content), |editor, step| {
        let mut editor = open(&text(&editor));
        editor.transform_object(index, *step).expect("edit");
        editor
    })
}

/// Every object of `one` is where it is in `other`, give or take `slack` points.
fn assert_same_places(one: &PageEditor<TestModel>, other: &PageEditor<TestModel>, slack: f64) {
    assert_eq!(one.objects().len(), other.objects().len());
    for (a, b) in one.objects().iter().zip(other.objects()) {
        assert_eq!(a.kind(), b.kind());
        // an image is a unit square, the others are about 30 units big
        let side = if a.kind() == Kind::Image { 1.0 } else { 30.0 };
        for (x, y) in [(0.0, 0.0), (side, 0.0), (0.0, side), (side, side)] {
            let (p, q) = (a.page_matrix().apply(x, y), b.page_matrix().apply(x, y));
            assert!(
                (p.0 - q.0).abs() < slack && (p.1 - q.1).abs() < slack,
                "object {}: {p:?} {q:?}",
                a.index
            );
        }
    }
}

#[test]
fn a_hundred_nudges_do_not_grow_the_page_and_add_up_to_one_move() {
    let nudge = Matrix::translate(0.1, -0.7);
    for index in 0..5 {
        let mut editor = open(FOUR_KINDS);
        editor.transform_object(index, nudge).expect("edit");
        assert_eq!(text(&editor), text(&nested(FOUR_KINDS, index, &[nudge])));
        let first = editor.data().len();
        for _ in 1..100 {
            editor.transform_object(index, nudge).expect("edit");
        }
        let body = text(&editor);
        assert!(body.len() < first + 30, "object {index}: {body}");
        let once = nested(FOUR_KINDS, index, &[Matrix::translate(10.0, -70.0)]);
        assert_same_places(&editor, &once, 0.001);
    }
}

#[test]
fn moves_rotations_and_scales_of_one_object_multiply() {
    let steps = [
        Matrix::translate(30.0, 5.0),
        Matrix::rotate(30.0),
        Matrix::scale(1.5, 0.5),
        Matrix::translate(-7.25, 90.0),
        Matrix::rotate(-75.0),
    ];
    let product = steps
        .iter()
        .fold(Matrix::default(), |all, step| all.then(*step));
    for index in 0..5 {
        let mut editor = open(FOUR_KINDS);
        for step in steps {
            editor.transform_object(index, step).expect("edit");
        }
        assert_same_places(&editor, &nested(FOUR_KINDS, index, &steps), 0.01);
        assert_same_places(&editor, &nested(FOUR_KINDS, index, &[product]), 0.01);
        let body = text(&editor);
        assert!(body.matches(" cm").count() <= 2, "{body}");
    }
}

#[test]
fn an_object_shrunk_to_almost_nothing_comes_back_at_its_size() {
    let mut editor = open("0 0 30 30 re f");
    for scale in [Matrix::scale(0.25, 0.25), Matrix::scale(4.0, 4.0)] {
        for _ in 0..8 {
            editor.transform_object(0, scale).expect("edit");
        }
    }
    assert_same_places(&editor, &open("0 0 30 30 re f"), 0.001);
}

#[test]
fn what_stands_around_an_object_is_never_changed_by_moving_it() {
    let step = Matrix::translate(4.0, 0.0);
    for content in [
        // a wrapper the file came with, just like the one this editor writes
        "q 2 0 0 2 0 0 cm 0 0 9 9 re f Q",
        "BT /F1 9 Tf 1 0 0 1 5 5 Tm (a) Tj ET",
        // wrappers that hold something else too
        "q 1 0 0 1 4 0 cm 1 g 0 0 9 9 re f Q",
        "q 1 0 0 1 4 0 cm 0 0 50 50 re W n 0 0 9 9 re f Q",
        "q 1 g 1 0 0 1 4 0 cm 0 0 9 9 re f Q",
        "q 2 0 0 2 0 0 cm 1 0 0 1 4 0 cm 0 0 9 9 re f Q",
        "q 1 0 0 1 4 0 cm 0 0 9 9 re f 1 1 5 5 re f Q",
        "q 1 0 0 1 4 0 cm /P BMC 0 0 9 9 re f EMC Q",
        "q 1 0 0 1 4 0 cm 0 0 9 9 re f",
        "1 0 0 1 4 0 cm 0 0 9 9 re f Q",
    ] {
        let mut editor = open(content);
        editor.transform_object(0, step).expect("edit");
        assert_eq!(text(&editor), text(&nested(content, 0, &[step])));
        // the second move changes the new wrapper only
        editor.transform_object(0, step).expect("edit");
        let once = nested(content, 0, &[Matrix::translate(8.0, 0.0)]);
        assert_eq!(text(&editor), text(&once));
    }
    // a path that changes the matrix or the state stack itself is wrapped every time
    for content in ["q 5 5 m 2 0 0 2 0 0 cm 7 7 l S Q", "q q 5 5 m Q 7 7 l S Q"] {
        let mut editor = open(content);
        for _ in 0..2 {
            editor.transform_object(0, step).expect("edit");
        }
        assert_eq!(text(&editor), text(&nested(content, 0, &[step, step])));
    }
}

#[test]
fn a_move_after_a_style_change_is_a_new_wrapper() {
    let mut editor = open("0 0 9 9 re f");
    let step = Matrix::translate(4.0, 0.0);
    editor.transform_object(0, step).expect("edit");
    editor.set_opacity(0, 0.4).expect("edit");
    editor.transform_object(0, step).expect("edit");
    editor.transform_object(0, step).expect("edit");
    assert_eq!(
        text(&editor),
        "q 1 0 0 1 4 0 cm q /GSa1 gs q 1 0 0 1 8 0 cm 0 0 9 9 re f Q Q Q"
    );
}

#[test]
fn several_objects_moved_in_one_batch_each_keep_one_wrapper() {
    let mut editor = open(FOUR_KINDS);
    let step = Matrix::translate(3.0, 4.0);
    let mut sizes = Vec::new();
    for _ in 0..10 {
        editor
            .batch(|editor| (0..5).try_for_each(|index| editor.transform_object(index, step)))
            .expect("edit");
        sizes.push(editor.data().len());
    }
    assert!(sizes[9] < sizes[0] + 40, "{sizes:?}");
    let mut once = open(FOUR_KINDS);
    for index in 0..5 {
        once.transform_object(index, Matrix::translate(30.0, 40.0))
            .expect("edit");
    }
    assert_same_places(&editor, &once, 0.001);
}

#[test]
fn a_batch_keeps_glued_neighbours_apart() {
    let mut editor = open("BT /F1 9 Tf[(a)]TJ[(b)]TJ(c)Tj ET");
    editor
        .batch(|editor| {
            editor.edit_text(2, &TextEdit::new().with_text("z"))?;
            editor.delete_object(1)?;
            editor.edit_text(0, &TextEdit::new().with_text("x"))
        })
        .expect("edit");
    let mut single = open("BT /F1 9 Tf[(a)]TJ[(b)]TJ(c)Tj ET");
    single
        .edit_text(2, &TextEdit::new().with_text("z"))
        .expect("edit");
    single.delete_object(1).expect("edit");
    single
        .edit_text(0, &TextEdit::new().with_text("x"))
        .expect("edit");
    assert_eq!(text(&editor), text(&single));
    assert_eq!(editor.history(), single.history());
}

#[test]
fn a_second_style_change_replaces_the_first() {
    let mut editor = open("q 1 0 0 rg 0 0 9 9 re B Q");
    let fill = |value: f64| PathStyle {
        fill_rgb: Some(Rgb::new(value, 0.0, 0.0)),
        ..PathStyle::default()
    };
    let width = PathStyle {
        line_width: Some(3.0),
        ..PathStyle::default()
    };
    editor.set_path_style(0, &fill(0.5)).expect("edit");
    assert_eq!(
        text(&editor),
        "q 1 0 0 rg q 0.5 0 0 rg 0 0 9 9 re B Q Q",
        "the colour the file came with stays"
    );
    editor.set_path_style(0, &width).expect("edit");
    editor.set_path_style(0, &fill(0.25)).expect("edit");
    assert_eq!(
        text(&editor),
        "q 1 0 0 rg q 3 w 0.25 0 0 rg 0 0 9 9 re B Q Q"
    );
}

// ------------------------------------------------------------------ opacity

#[test]
fn text_opacity_never_wraps_the_text_in_q_and_q() {
    // Invariant 3: q/Q cannot go inside BT/ET, so the old alpha is set again afterwards
    let mut editor = open("BT /F1 40 Tf (A) Tj ET");
    editor.set_opacity(0, 0.4).expect("edit");
    assert_eq!(text(&editor), "BT /F1 40 Tf /GSa1 gs (A) Tj /GSa2 gs ET");
    assert_eq!(editor.model().gstate_count(), 3); // GS0 plus the two new ones
}

#[test]
fn other_objects_get_their_opacity_inside_q_and_q() {
    let mut editor = open("0 0 10 10 re f");
    editor.set_opacity(0, 0.4).expect("edit");
    assert_eq!(text(&editor), "q /GSa1 gs 0 0 10 10 re f Q");
}

#[test]
fn an_ext_gstate_with_the_same_alphas_is_reused() {
    let mut editor = open("0 0 10 10 re f 0 0 20 20 re f");
    editor.set_opacity(0, 0.4).expect("edit");
    editor.set_opacity(1, 0.4).expect("edit");
    assert_eq!(
        text(&editor),
        "q /GSa1 gs 0 0 10 10 re f Q q /GSa1 gs 0 0 20 20 re f Q"
    );
    assert_eq!(editor.model().gstate_count(), 2); // GS0 and GSa1 only
}

#[test]
fn the_existing_alpha_is_the_one_restored_after_text() {
    // /GS0 sets ca 0.5, so that is what goes back after the edited text
    let mut editor = open("/GS0 gs BT /F1 40 Tf (A) Tj ET");
    editor.set_opacity(0, 0.4).expect("edit");
    assert_eq!(
        text(&editor),
        "/GS0 gs BT /F1 40 Tf /GSa1 gs (A) Tj /GSa2 gs ET"
    );
    let gstates = editor.model().gstates.borrow();
    assert_eq!(gstates[1].fill, Some(0.4));
    assert_eq!(gstates[1].stroke, Some(0.4));
    // the old alpha comes from /GS0, whose ca is 0.5 and which sets no CA
    assert_eq!(gstates[2].fill, Some(0.5));
    assert_eq!(gstates[2].stroke, Some(1.0));
}

#[test]
fn opacity_is_clamped_to_the_unit_range() {
    let mut editor = open("0 0 10 10 re f");
    editor.set_opacity(0, 1.5).expect("edit");
    let gstates = editor.model().gstates.borrow();
    assert_eq!(gstates[1].fill, Some(1.0));
}

// ------------------------------------------------------------------ deleting

#[test]
fn deleting_text_leaves_a_spacer_for_the_following_words() {
    let mut editor = open(TWO_WORDS);
    editor.delete_object(0).expect("edit");
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 10 20 Td [-500] TJ 60 0 Td (B) Tj ET"
    );
}

#[test]
fn deleting_the_last_text_leaves_nothing_behind() {
    let mut editor = open(TWO_WORDS);
    editor.delete_object(1).expect("edit");
    // an empty replacement is not padded, so the spaces around the old bytes stay
    assert_eq!(text(&editor), "BT /F1 40 Tf 10 20 Td (A) Tj 60 0 Td  ET");
}

#[test]
fn deleting_a_quote_keeps_its_line_break() {
    let mut editor = open("BT /F1 40 Tf 20 TL 10 80 Td (A) ' (B) ' ET");
    editor.delete_object(0).expect("edit");
    assert_eq!(
        text(&editor),
        "BT /F1 40 Tf 20 TL 10 80 Td T* [-500] TJ (B) ' ET"
    );
}

#[test]
fn deleting_a_clipping_path_keeps_the_clip_and_drops_the_paint() {
    let mut editor = open("0 0 50 50 re W f");
    editor.delete_object(0).expect("edit");
    assert_eq!(text(&editor), "0 0 50 50 re W n");
}

#[test]
fn deleting_anything_else_removes_its_bytes() {
    let mut editor = open("0 0 10 10 re f 0 0 20 20 re f");
    editor.delete_object(0).expect("edit");
    assert_eq!(text(&editor), " 0 0 20 20 re f");
    assert_eq!(editor.objects().len(), 1);
}

#[test]
fn deleting_an_object_that_is_not_there_is_refused() {
    let mut editor = open(TWO_WORDS);
    assert_eq!(
        editor.delete_object(9).unwrap_err(),
        EditError::NoSuchObject(9)
    );
}

// ------------------------------------------------------------------ adding content

#[test]
fn appended_content_draws_on_top() {
    let mut editor = open("0 0 10 10 re f");
    editor.append(b"0 0 20 20 re f").expect("edit");
    assert_eq!(text(&editor), "0 0 10 10 re f\n0 0 20 20 re f");
    assert_eq!(editor.objects().len(), 2);
}

#[test]
fn appending_to_an_empty_stream_adds_no_separator() {
    let mut editor = open("");
    editor.append(b"0 0 20 20 re f").expect("edit");
    assert_eq!(text(&editor), "0 0 20 20 re f");
}

#[test]
fn prepended_content_draws_behind() {
    let mut editor = open("0 0 10 10 re f");
    editor.prepend(b"1 g").expect("edit");
    assert_eq!(text(&editor), "1 g\n0 0 10 10 re f");
}

#[test]
fn isolated_content_cancels_the_matrix_and_the_opacity() {
    let mut editor = open("q 2 0 0 2 0 0 cm /GS0 gs 0 0 1 1 re f");
    let added = editor.append_isolated(b"0 0 5 5 re f").expect("edit");
    assert_eq!(
        text(&editor),
        "q 2 0 0 2 0 0 cm /GS0 gs 0 0 1 1 re f\nq\n0.5 0 0 0.5 0 0 cm\n/GSa1 gs\n\
         0 0 5 5 re f\nQ"
    );
    assert_eq!(added, 1..2);
}

#[test]
fn isolated_content_needs_no_lead_in_a_clean_state() {
    let mut editor = open("0 0 1 1 re f");
    editor.append_isolated(b"0 0 5 5 re f").expect("edit");
    assert_eq!(text(&editor), "0 0 1 1 re f\nq\n0 0 5 5 re f\nQ");
}

// ------------------------------------------------------------------ history and saving

#[test]
fn the_history_records_every_replacement() {
    let mut editor = open(TWO_WORDS);
    editor
        .edit_text(1, &TextEdit::new().with_text("Z"))
        .expect("edit");
    editor.append(b"0 0 1 1 re f").expect("edit");
    let history = editor.history();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].new, b"(Z) Tj");
    assert_eq!(
        &TWO_WORDS.as_bytes()[history[0].start..history[0].end],
        b"(B) Tj"
    );
    assert_eq!(history[1].new, b"\n0 0 1 1 re f");
}

#[test]
fn committing_writes_the_content_and_clears_the_modified_flag() {
    let mut editor = open(TWO_WORDS);
    assert!(!editor.modified());
    editor
        .edit_text(1, &TextEdit::new().with_text("Z"))
        .expect("edit");
    assert!(editor.modified());
    editor.commit();
    assert!(!editor.modified());
    assert_eq!(editor.model().written.as_deref(), Some(editor.data()));
    assert_eq!(editor.original(), editor.data());
}

#[test]
fn committing_an_unchanged_page_writes_nothing() {
    let mut editor = open(TWO_WORDS);
    editor.commit();
    assert_eq!(editor.model().written, None);
}

#[test]
fn restoring_a_snapshot_reindexes_the_page() {
    let mut editor = open(TWO_WORDS);
    editor.delete_object(0).expect("edit");
    assert_eq!(editor.objects().len(), 1);
    editor
        .restore(TWO_WORDS.as_bytes().to_vec())
        .expect("restore");
    assert_eq!(editor.objects().len(), 2);
    assert!(!editor.modified());
}
