//! The side panels' bookkeeping without a window: the thumbnail strip and the property list.

use pdftouch_core::pagerange::PageSize;
use pdftouch_ui::panelstate::{
    LineKind, PER_FRAME, PropertyState, StripState, choices, parse_number, row_at,
};
use pdftouch_ui::shell::{Edit, Group, GroupId, Position, Prop, Row, Shell, Value};

fn row(edit: Edit, value: Value, shown: &str) -> Row {
    Row {
        prop: Some(Prop::PageRotation),
        label: "x".to_owned(),
        shown: shown.to_owned(),
        value: Some(value),
        edit: Some(edit),
        swatch: None,
        tip: String::new(),
    }
}

#[test]
fn a_strip_with_no_document_has_nothing_to_draw() {
    let shell = Shell::new();
    let mut strip = StripState::<u8>::new();
    assert!(strip.begin(&shell).is_none());
}

#[test]
fn the_strip_draws_a_few_thumbnails_a_frame_and_keeps_them() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    let mut strip = StripState::<(usize, usize)>::new();
    assert_eq!(strip.begin(&shell), Some((1, 0)));
    assert_eq!(
        strip.size_of(0),
        (68, 96),
        "a blank sheet until it is drawn"
    );

    assert!(!strip.is_fresh(&shell, 0), "owed until drawn");
    assert!(strip.is_fresh(&shell, 5), "no such page, nothing owed");
    let mut budget = PER_FRAME;
    strip.refresh(&mut shell, 0, &mut budget, |raster| {
        (raster.width, raster.height)
    });
    if shell.editable() {
        // with a renderer the page is drawn once, and not again while it is unchanged
        assert_eq!(budget, PER_FRAME - 1);
        let drawn = strip.get(0).expect("the page is drawn");
        assert_eq!(drawn.size, drawn.image);
        assert!(strip.is_fresh(&shell, 0));
        strip.refresh(&mut shell, 0, &mut budget, |_| panic!("drawn twice"));
        assert_eq!(budget, PER_FRAME - 1);
    }
    if shell.editable() {
        // on a 150% screen the picture holds more pixels, the cell keeps its size
        let shown = strip.get(0).expect("drawn").size;
        strip.set_density(1.5);
        assert!(!strip.is_fresh(&shell, 0), "a new scale draws again");
        let mut budget = PER_FRAME;
        strip.refresh(&mut shell, 0, &mut budget, |raster| {
            (raster.width, raster.height)
        });
        let sharp = strip.get(0).expect("drawn again");
        assert_eq!(sharp.size, shown);
        assert!(sharp.image.0 > shown.0 && sharp.image.1 > shown.1);
        strip.set_density(f64::NAN);
        assert!(
            strip.is_fresh(&shell, 0),
            "a senseless scale changes nothing"
        );
    }
    // no budget, no drawing
    let mut none = 0;
    let mut other = StripState::<u8>::new();
    other.begin(&shell);
    other.refresh(&mut shell, 0, &mut none, |_| panic!("over budget"));
}

#[test]
fn the_strip_scrolls_once_to_a_page_that_is_out_of_sight() {
    let mut strip = StripState::<u8>::new();
    // page 10 of a strip of 100-high rows, seen through a 300-high window at the top
    assert!(strip.arrived(10, 100.0, 0.0, 300.0));
    assert_eq!(strip.take_scroll(), Some(800.0));
    assert_eq!(strip.take_scroll(), None, "only once");
    assert!(!strip.arrived(10, 100.0, 0.0, 300.0), "the same page again");
    assert!(!strip.arrived(1, 100.0, 0.0, 300.0), "already in sight");
    assert_eq!(strip.take_scroll(), None);
}

#[test]
fn a_drop_down_marks_the_entry_that_is_on() {
    let rotation = choices(
        &row(Edit::Rotation, Value::Number(90.0), "90°"),
        &Edit::Rotation,
    );
    let on: Vec<_> = rotation.iter().filter(|choice| choice.on).collect();
    assert_eq!(rotation.len(), 4);
    assert_eq!(on.len(), 1);
    assert_eq!(on[0].value, Value::Number(90.0));

    let pairs = Edit::Choice(vec![
        ("a".to_owned(), "Alpha".to_owned()),
        ("b".to_owned(), "Beta".to_owned()),
    ]);
    let named = choices(
        &row(pairs.clone(), Value::Text("b".to_owned()), "Beta"),
        &pairs,
    );
    assert_eq!(named[1].label, "Beta");
    assert!(named[1].on && !named[0].on);
    assert_eq!(named[0].value, Value::Text("a".to_owned()));

    let modes = choices(&row(Edit::Mode, Value::Number(2.0), "2"), &Edit::Mode);
    assert!(modes[2].on);
    assert!(
        choices(
            &row(Edit::Text, Value::Text(String::new()), ""),
            &Edit::Text
        )
        .is_empty(),
        "a text row has no list"
    );
}

#[test]
fn a_typed_number_may_use_a_comma_and_a_bad_one_becomes_not_a_number() {
    assert_eq!(parse_number(" 12,5 "), 12.5);
    assert_eq!(parse_number("3"), 3.0);
    assert!(parse_number("abc").is_nan());
    assert!(parse_number("").is_nan());
}

#[test]
fn an_edit_ends_with_enter_or_escape_and_is_dropped_when_the_selection_changes() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    let mut state = PropertyState::new();
    state.begin(&shell);
    let text_row = row(Edit::Number, Value::Number(5.0), "5 mm");

    state.begin_edit(Prop::PageRotation, &text_row);
    assert!(state.is_editing(Prop::PageRotation));
    assert_eq!(
        state.editing.as_ref().map(|e| e.text.as_str()),
        Some("5 mm")
    );
    assert_eq!(state.settle(false, false, true), None, "still typing");
    state.editing.as_mut().expect("editing").text = "7,5".to_owned();
    assert_eq!(
        state.settle(false, true, true),
        Some((Prop::PageRotation, Value::Number(7.5)))
    );
    assert!(state.editing.is_none());

    state.begin_edit(Prop::PageRotation, &text_row);
    assert_eq!(state.settle(true, true, true), None, "Escape drops it");
    assert!(state.editing.is_none());

    state.begin_edit(Prop::PageRotation, &text_row);
    shell.go_page(0);
    state.begin(&shell);
    assert!(state.is_editing(Prop::PageRotation), "nothing changed");
    shell
        .insert_blank_page(Position::After, [0.0, 0.0, 595.28, 841.89], None)
        .expect("a page");
    shell.go_page(1);
    state.begin(&shell);
    assert!(state.editing.is_none(), "another page ends the edit");
}

#[test]
fn the_groups_become_a_flat_list_with_the_row_being_typed_in_marked() {
    let typed = row(Edit::Number, Value::Number(5.0), "5 mm");
    let mut picked = row(Edit::Rotation, Value::Number(90.0), "90°");
    picked.prop = Some(Prop::PageWidth);
    let mut colour = row(Edit::Color, Value::Number(0.0), "");
    colour.prop = Some(Prop::Fill);
    let mut info = typed.clone();
    info.prop = None;
    info.edit = None;
    let groups = vec![
        Group {
            id: GroupId::Page,
            title: "Page",
            rows: vec![typed.clone(), picked],
        },
        Group {
            id: GroupId::Appearance,
            title: "Look",
            rows: vec![colour, info],
        },
    ];
    assert!(row_at(&groups, 0).is_none(), "a heading is no row");
    assert_eq!(row_at(&groups, 1), groups[0].rows.first());
    assert_eq!(row_at(&groups, 2), groups[0].rows.get(1));
    assert!(row_at(&groups, 3).is_none());
    assert_eq!(row_at(&groups, 5), groups[1].rows.get(1));
    assert!(row_at(&groups, 6).is_none());
    let mut state = PropertyState::new();
    let kinds = |state: &PropertyState| -> Vec<LineKind> {
        state.lines(&groups).iter().map(|line| line.kind).collect()
    };
    assert_eq!(
        kinds(&state),
        [
            LineKind::Header,
            LineKind::Typed,
            LineKind::Choice,
            LineKind::Header,
            LineKind::Color,
            LineKind::Info
        ]
    );
    assert!(state.lines(&groups).iter().all(|line| !line.editing));
    assert!(state.lines(&groups).get(1).is_some_and(|line| line.numeric));
    state.begin_edit(Prop::PageRotation, &typed);
    let lines = state.lines(&groups);
    assert_eq!(
        lines.iter().map(|line| line.editing).collect::<Vec<_>>(),
        [false, true, false, false, false, false]
    );
}

#[test]
fn a_heading_folds_its_group_and_the_lines_below_move_up() {
    let typed = row(Edit::Number, Value::Number(5.0), "5 mm");
    let mut info = typed.clone();
    info.prop = None;
    info.edit = None;
    let groups = vec![
        Group {
            id: GroupId::Page,
            title: "Page",
            rows: vec![typed.clone(), typed.clone()],
        },
        Group {
            id: GroupId::Appearance,
            title: "Look",
            rows: vec![info],
        },
    ];
    let mut state = PropertyState::new();
    assert!(!state.toggle(&groups, 1), "a row is no heading");
    assert!(state.toggle(&groups, 0));
    let lines = state.lines(&groups);
    assert_eq!(lines.len(), 3, "two headings and the unfolded row");
    assert!(lines.first().is_some_and(|line| line.folded));
    assert!(
        state.row_at(&groups, 1).is_none(),
        "line 1 is now the second heading"
    );
    assert_eq!(state.row_at(&groups, 2), groups[1].rows.first());
    assert!(state.toggle(&groups, 1), "the second heading moved up");
    assert_eq!(state.lines(&groups).len(), 2);
    assert!(state.toggle(&groups, 0));
    assert_eq!(state.lines(&groups).len(), 4, "unfolded again");
}

#[test]
fn closing_a_tab_drops_the_edit_although_the_next_document_takes_its_place() {
    let mut shell = Shell::new();
    shell
        .new_document(PageSize::A4)
        .expect("the first document");
    shell
        .new_document(PageSize::A4)
        .expect("the second document");
    shell.switch_to(0);
    let mut state = PropertyState::new();
    state.begin(&shell);
    state.begin_edit(
        Prop::PageRotation,
        &row(Edit::Number, Value::Number(5.0), "5"),
    );
    // same tab index, page and selection, another document
    shell.close(0);
    assert_eq!(shell.current_index(), Some(0));
    assert!(state.begin(&shell), "the list is about something else");
    assert!(state.editing.is_none(), "typed for the closed document");
    assert!(!state.begin(&shell), "nothing changed since");
}

#[test]
fn the_strip_starts_again_for_the_document_that_takes_a_closed_tab_s_place() {
    let mut shell = Shell::new();
    shell
        .new_document(PageSize::A4)
        .expect("the first document");
    shell
        .new_document(PageSize::A4)
        .expect("the second document");
    shell.switch_to(0);
    let mut strip = StripState::<u8>::new();
    strip.begin(&shell);
    assert!(strip.arrived(0, 100.0, 500.0, 200.0), "scrolls to the page");
    assert!(!strip.arrived(0, 100.0, 500.0, 200.0), "once");
    shell.close(0);
    strip.begin(&shell);
    assert!(
        strip.arrived(0, 100.0, 500.0, 200.0),
        "another document's strip has not been there yet"
    );
}
