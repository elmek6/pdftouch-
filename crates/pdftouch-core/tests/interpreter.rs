//! Interpreter behaviour, above all the two invariants that make the page editable:
//! objects come out in PDFium's order (1) and a lone moveto is no object (2).
//!
//! Verified against the Python interpreter with the `dump_objects` example over 4069
//! synthetic streams; these tests keep the behaviour pinned from here on.

use std::collections::BTreeMap;

use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::interpreter::{
    ClipRule, Interpretation, Interpreter, NoResources, ObjectData, Operator, Paint, Resources,
};
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::tokenize;
use pdftouch_core::matrix::{IDENTITY, Matrix};

/// One simple font (`F1`) and two images, so the corpus has something to refer to.
struct TestResources {
    fonts: BTreeMap<String, FontInfo>,
}

impl TestResources {
    fn new() -> Self {
        let f1 = FontInfo {
            resource_name: "F1".to_owned(),
            base_font: "Helvetica".to_owned(),
            has_widths: true,
            cmap_supported: true,
            code_bytes: CodeBytes::One,
            default_width: 500.0,
            widths: [(32, 278.0), (65, 667.0), (66, 667.0)]
                .into_iter()
                .collect(),
            simple_map: [(32, " "), (65, "A"), (66, "B")]
                .into_iter()
                .map(|(c, t)| (c, t.to_owned()))
                .collect(),
            ..FontInfo::default()
        };
        let mut widthless = f1.clone();
        widthless.resource_name = "FN".to_owned();
        widthless.has_widths = false;
        Self {
            fonts: [("F1".to_owned(), f1), ("FN".to_owned(), widthless)]
                .into_iter()
                .collect(),
        }
    }
}

impl Resources for TestResources {
    fn xobject_kind(&self, name: &str) -> Kind {
        match name {
            "Im0" | "Im1" => Kind::Image,
            _ => Kind::Form,
        }
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.fonts.get(name)
    }
}

fn run(data: &[u8]) -> Interpretation {
    let instructions = tokenize(data).expect("stream must tokenize");
    Interpreter::new(data, &instructions, &TestResources::new()).run()
}

fn run_bare(data: &[u8]) -> Interpretation {
    let instructions = tokenize(data).expect("stream must tokenize");
    Interpreter::new(data, &instructions, &NoResources).run()
}

/// Advances are sums of products, so the expected value is compared within a tolerance
/// rather than bit for bit (the Python comparison run checks the bits).
#[track_caller]
fn close(actual: Option<f64>, expected: f64) {
    let actual = actual.expect("the advance must be known");
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} is not close to {expected}"
    );
}

fn kinds(data: &[u8]) -> Vec<Kind> {
    run(data).objects.iter().map(|o| o.kind()).collect()
}

// ------------------------------------------------------------------ the invariants

#[test]
fn single_point_paths_get_no_object() {
    // PDFium creates no object for a lone moveto, so neither may the interpreter
    // (otherwise every later object index is off by one). Ported from test_lexer.py.
    let data = b"10 10 m S 5 5 m h B 0 0 m 10 10 l S 0 0 5 5 re f";
    let objects = run(data).objects;
    let painted: Vec<(Kind, Paint)> = objects
        .iter()
        .map(|o| (o.kind(), o.path().expect("all paths").paint))
        .collect();
    assert_eq!(
        painted,
        [(Kind::Path, Paint::Stroke), (Kind::Path, Paint::Fill)]
    );
}

#[test]
fn object_indices_are_the_position_in_the_list() {
    let data =
        b"0 0 1 1 re f BT /F1 12 Tf (A) Tj ET /Im0 Do /Sh0 sh BI /W 2 /H 2 /IM true ID abcdEI";
    let objects = run(data).objects;
    assert_eq!(
        objects.iter().map(|o| o.kind()).collect::<Vec<_>>(),
        [
            Kind::Path,
            Kind::Text,
            Kind::Image,
            Kind::Shading,
            Kind::Image
        ]
    );
    for (position, object) in objects.iter().enumerate() {
        assert_eq!(object.index, position);
    }
}

#[test]
fn a_show_without_glyphs_gets_no_object() {
    // PDFium creates no object for "()Tj"
    assert_eq!(kinds(b"BT /F1 12 Tf () Tj (A) Tj ET"), [Kind::Text]);
    assert_eq!(kinds(b"BT /F1 12 Tf [] TJ ET"), []);
    assert_eq!(kinds(b"BT /F1 12 Tf [-100] TJ ET"), []);
}

#[test]
fn the_paint_operator_decides_whether_a_path_is_an_object() {
    assert_eq!(kinds(b"0 0 10 10 re n"), []);
    assert_eq!(kinds(b"0 0 10 10 re f"), [Kind::Path]);
    assert_eq!(kinds(b"0 0 10 10 re"), []); // never painted
    for paint in ["S", "s", "f", "F", "f*", "B", "B*", "b", "b*"] {
        let data = format!("0 0 10 10 re {paint}");
        assert_eq!(kinds(data.as_bytes()), [Kind::Path], "{paint}");
    }
}

// ------------------------------------------------------------------ instruction ranges

#[test]
fn a_path_object_spans_from_construction_to_paint() {
    let data = b"q 10 10 m 20 20 l S Q";
    let objects = run(data).objects;
    assert_eq!((objects[0].first, objects[0].last), (1, 3));
    let instructions = tokenize(data).unwrap();
    assert_eq!(instructions[1].op, "m");
    assert_eq!(instructions[3].op, "S");
}

#[test]
fn a_text_object_is_one_instruction() {
    let data = b"BT /F1 12 Tf (A) Tj ET";
    let objects = run(data).objects;
    assert_eq!((objects[0].first, objects[0].last), (2, 2));
}

// ------------------------------------------------------------------ graphics state

#[test]
fn the_state_stack_survives_unbalanced_markers() {
    // more Q than q, then a q that is never closed: a viewer keeps going, so do we
    let page = run(b"Q Q q 2 0 0 2 0 0 cm 0 0 1 1 re f");
    assert_eq!(page.objects[0].state.ctm, Matrix::scale(2.0, 2.0));
    assert_eq!(page.end_state.ctm, Matrix::scale(2.0, 2.0));
}

#[test]
fn restoring_the_state_undoes_the_matrix() {
    let page = run(b"q 2 0 0 2 0 0 cm 0 0 1 1 re f Q 0 0 1 1 re f");
    assert_eq!(page.objects[0].state.ctm, Matrix::scale(2.0, 2.0));
    assert_eq!(page.objects[1].state.ctm, IDENTITY);
    assert_eq!(page.end_state.ctm, IDENTITY);
}

#[test]
fn matrices_concatenate_in_stream_order() {
    let page = run(b"2 0 0 2 0 0 cm 1 0 0 1 10 20 cm 0 0 1 1 re f");
    // cm applies the new matrix first, then the existing CTM
    let expected = Matrix::translate(10.0, 20.0).then(Matrix::scale(2.0, 2.0));
    assert_eq!(page.objects[0].state.ctm, expected);
    assert_eq!(page.objects[0].page_matrix(), expected);
}

#[test]
fn a_short_matrix_keeps_the_identity_defaults() {
    // Python builds the dataclass with defaults, so "1 2 3 cm" is Matrix(1, 2, 3, 1, 0, 0)
    let page = run(b"1 2 3 cm 0 0 1 1 re f");
    assert_eq!(
        page.objects[0].state.ctm,
        Matrix::new(1.0, 2.0, 3.0, 1.0, 0.0, 0.0)
    );
    // seven operands is an error, so the instruction is skipped
    let page = run(b"1 2 3 4 5 6 7 cm 0 0 1 1 re f");
    assert_eq!(page.objects[0].state.ctm, IDENTITY);
    // so is a non-numeric operand
    let page = run(b"(x) cm 0 0 1 1 re f");
    assert_eq!(page.objects[0].state.ctm, IDENTITY);
}

#[test]
fn colour_instructions_are_kept_as_raw_bytes() {
    let page = run(b"0.5 g 1 0 0 RG 0 0 1 1 re f");
    let state = &page.objects[0].state;
    assert_eq!(state.fill_color, b"0.5 g");
    assert_eq!(state.stroke_color, b"1 0 0 RG");
    assert_eq!(state.fill_restore(), b"0.5 g");
    assert_eq!(state.stroke_restore(), b"1 0 0 RG");
}

#[test]
fn a_colour_space_survives_scn_but_not_rg() {
    let page = run(b"/Cs1 cs 0.1 0.2 scn 0 0 1 1 re f");
    let state = &page.objects[0].state;
    assert_eq!(state.fill_space, b"/Cs1 cs");
    assert_eq!(state.fill_restore(), b"/Cs1 cs 0.1 0.2 scn");

    let page = run(b"/Cs1 cs 0.1 scn 0.5 g 0 0 1 1 re f");
    let state = &page.objects[0].state;
    assert!(state.fill_space.is_empty());
    assert_eq!(state.fill_restore(), b"0.5 g");
}

#[test]
fn an_unset_colour_restores_to_black() {
    let page = run(b"0 0 1 1 re f");
    assert_eq!(page.objects[0].state.fill_restore(), b"0 g");
    assert_eq!(page.objects[0].state.stroke_restore(), b"0 G");
}

#[test]
fn state_operators_keep_only_the_last_of_each_kind() {
    let page = run(b"3 w 4 w 1 J 0 0 1 1 re S");
    let ops = &page.objects[0].state.state_ops;
    assert_eq!(
        ops.iter().map(|s| s.op).collect::<Vec<_>>(),
        [Operator::SetLineWidth, Operator::SetLineCap]
    );
    assert_eq!(ops[0].raw, b"4 w");
    assert_eq!(page.objects[0].state.line_width, 4.0);
}

#[test]
fn ext_gstates_pile_up_to_eight() {
    let data = b"/G1 gs /G2 gs /G3 gs /G4 gs /G5 gs /G6 gs /G7 gs /G8 gs /G9 gs 0 0 1 1 re f";
    let state = &run(data).objects[0].state;
    assert_eq!(state.state_ops.len(), 8);
    assert_eq!(state.state_ops[0].raw, b"/G2 gs");
    assert_eq!(state.state_ops[7].raw, b"/G9 gs");
    assert!(state.has_ext_gstate());
    assert!(!run(b"0 0 1 1 re f").objects[0].state.has_ext_gstate());
}

#[test]
fn a_bad_line_width_skips_the_whole_instruction() {
    let page = run(b"(x) w 0 0 1 1 re S");
    assert_eq!(page.objects[0].state.line_width, 1.0);
    assert!(page.objects[0].state.state_ops.is_empty());
}

// ------------------------------------------------------------------ clipping

#[test]
fn a_clipping_path_is_remembered_after_it_is_painted() {
    let page = run(b"0 0 10 10 re W n 0 0 5 5 re f");
    // "re W n" paints nothing, so it is no object; the clip applies to what follows
    assert_eq!(page.objects.len(), 1);
    let clips = &page.objects[0].state.clips;
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].rule, ClipRule::NonZero);
    assert_eq!(clips[0].path, b"0 0 10 10 re");
    assert_eq!(clips[0].ctm, IDENTITY);
}

#[test]
fn a_painted_path_that_also_clips_is_marked() {
    let page = run(b"0 0 10 10 re W f");
    assert!(page.objects[0].has_clip());
    assert_eq!(page.objects[0].path().unwrap().paint, Paint::Fill);
    assert_eq!(page.end_state.clips.len(), 1);
}

#[test]
fn the_even_odd_rule_is_kept_apart() {
    let page = run(b"0 0 10 10 re W* n");
    assert_eq!(page.end_state.clips[0].rule, ClipRule::EvenOdd);
}

#[test]
fn a_clip_marker_before_the_path_is_lost() {
    // starting a new path resets the pending clip, exactly as in Python
    let page = run(b"W 0 0 10 10 re f");
    assert!(!page.objects[0].has_clip());
    assert!(page.end_state.clips.is_empty());
}

#[test]
fn a_clip_without_a_path_adds_nothing() {
    assert!(run(b"W n 0 0 10 10 re f").end_state.clips.is_empty());
}

#[test]
fn a_clip_is_dropped_when_the_state_is_restored() {
    let page = run(b"q 0 0 10 10 re W n Q 0 0 5 5 re f");
    assert!(page.objects[0].state.clips.is_empty());
}

// ------------------------------------------------------------------ text

#[test]
fn text_is_decoded_through_the_font() {
    let page = run(b"BT /F1 12 Tf (AB) Tj ET");
    let text = page.objects[0].text().unwrap();
    assert_eq!(text.text, "AB");
    assert_eq!(page.objects[0].state.font.as_deref(), Some("F1"));
    assert_eq!(page.objects[0].state.font_size, 12.0);
}

#[test]
fn text_of_an_unknown_font_stays_empty_but_the_object_is_still_there() {
    let page = run(b"BT /F9 12 Tf (AB) Tj ET");
    assert_eq!(page.objects.len(), 1);
    assert_eq!(page.objects[0].text().unwrap().text, "");
    assert_eq!(page.objects[0].text().unwrap().advance, None);
    // no resources at all behaves the same way
    assert_eq!(run_bare(b"BT /F1 12 Tf (AB) Tj ET").objects.len(), 1);
}

#[test]
fn the_advance_follows_the_spec_formula() {
    // (w0 * size + char_space + word_space) * hscale, widths in 1/1000 em
    let page = run(b"BT /F1 12 Tf (A) Tj ET");
    close(page.objects[0].text().unwrap().advance, 0.667 * 12.0);

    let page = run(b"BT /F1 12 Tf 2 Tc (AB) Tj ET");
    close(
        page.objects[0].text().unwrap().advance,
        (0.667 * 12.0 + 2.0) * 2.0,
    );

    // word spacing applies to code 32 of a one-byte font
    let page = run(b"BT /F1 12 Tf 5 Tw (A B) Tj ET");
    close(
        page.objects[0].text().unwrap().advance,
        0.667 * 12.0 * 2.0 + 0.278 * 12.0 + 5.0,
    );

    // horizontal scaling is a percentage
    let page = run(b"BT /F1 12 Tf 50 Tz (A) Tj ET");
    close(page.objects[0].text().unwrap().advance, 0.667 * 12.0 * 0.5);
}

#[test]
fn an_offset_in_a_tj_array_moves_the_text_back() {
    let page = run(b"BT /F1 12 Tf [(A) -100 (B)] TJ ET");
    close(
        page.objects[0].text().unwrap().advance,
        0.667 * 12.0 * 2.0 + 100.0 / 1000.0 * 12.0,
    );
    assert_eq!(page.objects[0].text().unwrap().text, "AB");
}

#[test]
fn a_font_without_widths_has_no_known_advance() {
    let page = run(b"BT /FN 12 Tf (A) Tj ET");
    assert_eq!(page.objects[0].text().unwrap().advance, None);
}

#[test]
fn the_text_matrix_advances_with_every_show() {
    let page = run(b"BT /F1 12 Tf (A) Tj (B) Tj ET");
    let first = page.objects[0].text().unwrap();
    let second = page.objects[1].text().unwrap();
    assert_eq!(first.tm, IDENTITY);
    assert_eq!(second.tm, Matrix::translate(0.667 * 12.0, 0.0));
    assert_eq!(second.h0, Some(0.667 * 12.0));
    // the line matrix does not move with a show
    assert_eq!(second.tlm, IDENTITY);
}

#[test]
fn a_new_line_resets_the_horizontal_offset() {
    let page = run(b"BT /F1 12 Tf (A) Tj 5 -10 Td (B) Tj ET");
    let second = page.objects[1].text().unwrap();
    assert_eq!(second.tm, Matrix::translate(5.0, -10.0));
    assert_eq!(second.tlm, Matrix::translate(5.0, -10.0));
    assert_eq!(second.h0, Some(0.0));
}

#[test]
fn td_sets_the_leading_from_its_vertical_offset() {
    let page = run(b"BT /F1 12 Tf 5 -14 TD (A) Tj ET");
    assert_eq!(page.objects[0].state.leading, 14.0);
}

#[test]
fn the_quote_operators_move_to_the_next_line_first() {
    let page = run(b"BT /F1 14 Tf 10 TL (A) ' ET");
    let text = page.objects[0].text().unwrap();
    assert_eq!(text.tlm, Matrix::translate(0.0, -10.0));
    assert_eq!(text.tm, text.tlm);

    // the double quote also sets word and character spacing
    let page = run(b"BT /F1 14 Tf 10 TL 2 3 (A) \" ET");
    assert_eq!(page.objects[0].state.word_space, 2.0);
    assert_eq!(page.objects[0].state.char_space, 3.0);
}

#[test]
fn a_quote_with_bad_spacing_operands_is_skipped_entirely() {
    let page = run(b"BT /F1 14 Tf 10 TL (x) (A) \" ET");
    assert!(page.objects.is_empty());
}

#[test]
fn followers_are_marked_when_later_text_depends_on_the_matrix() {
    // a second show in the same block depends on where the first one ended
    let page = run(b"BT /F1 12 Tf (A) Tj (B) Tj ET");
    assert!(page.objects[0].text().unwrap().followers);
    assert!(!page.objects[1].text().unwrap().followers);

    // a single show has nothing after it
    let page = run(b"BT /F1 12 Tf (A) Tj ET");
    assert!(!page.objects[0].text().unwrap().followers);

    // Td after the show also counts: the line matrix moves relative to it
    let page = run(b"BT /F1 12 Tf (A) Tj 5 0 Td ET");
    assert!(page.objects[0].text().unwrap().followers);
}

#[test]
fn an_absolute_text_matrix_frees_the_earlier_objects() {
    let page = run(b"BT /F1 12 Tf (A) Tj 1 0 0 1 5 5 Tm (B) Tj ET");
    assert!(!page.objects[0].text().unwrap().followers);
    assert_eq!(
        page.objects[1].text().unwrap().tm,
        Matrix::translate(5.0, 5.0)
    );
}

#[test]
fn a_new_text_block_starts_from_the_identity() {
    let page = run(b"BT /F1 12 Tf 5 5 Td (A) Tj ET BT (B) Tj ET");
    assert_eq!(page.objects[1].text().unwrap().tm, IDENTITY);
    assert!(!page.objects[0].text().unwrap().followers);
}

#[test]
fn text_is_placed_by_the_text_matrix_then_the_ctm() {
    let page = run(b"2 0 0 2 0 0 cm BT /F1 12 Tf 5 5 Td (A) Tj ET");
    let expected = Matrix::translate(5.0, 5.0).then(Matrix::scale(2.0, 2.0));
    assert_eq!(page.objects[0].page_matrix(), expected);
}

#[test]
fn the_render_mode_is_truncated_toward_zero() {
    assert_eq!(
        run(b"BT /F1 12 Tf 1.9 Tr (A) Tj ET").objects[0]
            .state
            .render_mode,
        1
    );
    assert_eq!(
        run(b"BT /F1 12 Tf 3 Tr (A) Tj ET").objects[0]
            .state
            .render_mode,
        3
    );
}

// ------------------------------------------------------------------ xobjects and images

#[test]
fn an_xobject_takes_its_kind_from_the_resources() {
    let page = run(b"/Im0 Do /Fx Do /Missing Do");
    assert_eq!(
        page.objects.iter().map(|o| o.kind()).collect::<Vec<_>>(),
        [Kind::Image, Kind::Form, Kind::Form]
    );
    let ObjectData::XObject(first) = &page.objects[0].data else {
        panic!("expected an xobject")
    };
    assert_eq!(first.name, "Im0");
}

#[test]
fn an_inline_image_carries_its_own_bytes() {
    let page = run(b"BI /W 2 /H 2 /IM true ID abcdEI");
    assert_eq!(page.objects[0].kind(), Kind::Image);
    let ObjectData::InlineImage(image) = &page.objects[0].data else {
        panic!("expected an inline image")
    };
    assert_eq!(image.data, b"abcd");
    assert_eq!(image.params.get("W").and_then(|w| w.as_i64()), Some(2));
}

#[test]
fn a_shading_is_one_object() {
    let page = run(b"/Sh0 sh");
    assert_eq!(page.objects[0].kind(), Kind::Shading);
    assert_eq!(page.objects[0].data, ObjectData::Shading);
}

// ------------------------------------------------------------------ end state

#[test]
fn the_end_state_is_what_appended_content_would_inherit() {
    let page = run(b"q 2 0 0 2 0 0 cm /GS1 gs 0.5 g 0 0 1 1 re f");
    assert_eq!(page.end_state.ctm, Matrix::scale(2.0, 2.0));
    assert!(page.end_state.has_ext_gstate());
    assert_eq!(page.end_state.fill_color, b"0.5 g");
}

#[test]
fn an_empty_stream_has_no_objects_and_a_default_state() {
    let page = run(b"");
    assert!(page.objects.is_empty());
    assert_eq!(page.end_state.ctm, IDENTITY);
    assert_eq!(page.end_state.hscale, 100.0);
    assert_eq!(page.end_state.line_width, 1.0);
}

// ------------------------------------------------------------------ operators

#[test]
fn every_operator_round_trips_through_its_text() {
    for op in [
        "q", "Q", "cm", "gs", "w", "d", "J", "j", "M", "ri", "i", "cs", "CS", "g", "rg", "k", "sc",
        "scn", "G", "RG", "K", "SC", "SCN", "BT", "Tf", "Tc", "Tw", "Tz", "TL", "Ts", "Tr", "Td",
        "TD", "Tm", "T*", "Tj", "TJ", "'", "\"", "m", "l", "c", "v", "y", "h", "re", "W", "W*",
        "S", "s", "f", "F", "f*", "B", "B*", "b", "b*", "n", "Do", "BI", "sh",
    ] {
        let parsed = Operator::parse(op).unwrap_or_else(|| panic!("{op} must be known"));
        assert_eq!(parsed.as_str(), op);
    }
    assert_eq!(Operator::parse("ET"), None); // known but not acted on
    assert_eq!(Operator::parse("Tx"), None);
    assert_eq!(Operator::parse(""), None);
}

#[test]
fn state_operators_are_the_ones_a_copy_must_replay() {
    for op in ["gs", "w", "d", "J", "j", "M", "ri", "i"] {
        assert!(Operator::parse(op).unwrap().is_state_op(), "{op}");
    }
    for op in ["q", "cm", "rg", "Tf", "re", "S"] {
        assert!(!Operator::parse(op).unwrap().is_state_op(), "{op}");
    }
}
