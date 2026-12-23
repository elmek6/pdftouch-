//! The Print window as a form, without a window: what it shows and what an event in it does to
//! the choices. A printer need not be installed; pages are drawn only when `pdfium.dll` is there.

use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{Controller, Dialog};
use pdftouch_ui::dialogform::{
    Event, Field, Form, Frame, Id, Kind, Previews, form_of, frame_groups, handle,
};
use pdftouch_ui::printform::progress;
use pdftouch_ui::store::Store;

fn print_window() -> (Controller, Previews) {
    let mut ctl = Controller::new(Store::in_memory());
    ctl.new_blank();
    ctl.perform(Action::Print);
    (ctl, Previews::new())
}

fn field(form: &Form, id: Id) -> &pdftouch_ui::dialogform::Field {
    form.fields
        .iter()
        .chain(&form.side)
        .find(|field| field.id == id)
        .unwrap_or_else(|| panic!("no field {id:?}"))
}

#[test]
fn the_print_window_has_its_choices_on_one_side_and_the_sheet_on_the_other() {
    let (mut ctl, mut previews) = print_window();
    let Some(form) = form_of(&mut ctl, &mut previews) else {
        // a machine without a print source cannot open it; nothing to check
        return;
    };
    assert_eq!(form.title, "Print Preview");
    for id in [
        Id::Printer,
        Id::RangeMode,
        Id::Copies,
        Id::Scaling,
        Id::Arrange,
    ] {
        field(&form, id);
    }
    assert!(form.side.iter().any(|field| field.kind == Kind::Picture));
    assert!(form.side.iter().any(|field| field.kind == Kind::Steps));
    // a field of the second column is found by its place after the first column's
    let first_side = form.fields.len();
    assert_eq!(
        form.field_at(first_side).map(|f| f.id),
        form.side.first().map(|f| f.id)
    );
    assert!(form.field_at(first_side + form.side.len()).is_none());
}

#[test]
fn the_fields_under_a_group_title_are_boxed_and_the_preview_shows_the_paper_size() {
    let (mut ctl, mut previews) = print_window();
    let Some(form) = form_of(&mut ctl, &mut previews) else {
        return;
    };
    for column in [&form.fields, &form.side] {
        for pair in column.windows(2) {
            if pair[0].kind == Kind::Group {
                assert!(matches!(pair[1].frame, Frame::Top | Frame::Whole));
            }
        }
    }
    let picture = form
        .side
        .iter()
        .find(|field| field.kind == Kind::Picture)
        .expect("a picture");
    assert_eq!(picture.marks.len(), 2, "the width and the height");
    assert!(
        form.side
            .iter()
            .any(|f| f.kind == Kind::Steps && f.text.contains(" of "))
    );
}

#[test]
fn a_group_box_runs_from_its_title_to_the_next_title() {
    let mut fields = vec![
        Field::group("A"),
        Field::note("one"),
        Field::note("two"),
        Field::note("three"),
        Field::group("B"),
        Field::note("alone"),
        Field::group("C"),
    ];
    frame_groups(&mut fields);
    let frames: Vec<Frame> = fields.iter().map(|field| field.frame).collect();
    assert_eq!(
        frames,
        [
            Frame::None,
            Frame::Top,
            Frame::Middle,
            Frame::Bottom,
            Frame::None,
            Frame::Whole,
            Frame::None,
        ]
    );
}

#[test]
fn the_number_boxes_of_print_have_arrows_that_stay_in_range() {
    let (mut ctl, mut previews) = print_window();
    let Some(form) = form_of(&mut ctl, &mut previews) else {
        return;
    };
    let copies = field(&form, Id::Copies).spin.expect("copies has arrows");
    assert_eq!(copies.stepped("1", 1), "2");
    assert_eq!(copies.stepped("1", -1), "1", "not below 1");
    assert_eq!(copies.stepped("999", 1), "999", "not above 999");
    assert_eq!(
        copies.stepped("", 1),
        "2",
        "an empty box counts as the lowest"
    );
    assert_eq!(copies.stepped("many", -1), "1");
    let first = field(&form, Id::First).spin.expect("page range has arrows");
    assert_eq!(first.max, 1.0, "a one page document");
    assert!(field(&form, Id::Last).spin.is_some());
    assert!(field(&form, Id::Subset).spin.is_none());
}

#[test]
fn what_is_chosen_is_kept_and_a_bad_number_is_ignored() {
    let (mut ctl, mut previews) = print_window();
    if form_of(&mut ctl, &mut previews).is_none() {
        return;
    }
    handle(&mut ctl, Event::Text(Id::Copies, "3".to_owned()));
    handle(&mut ctl, Event::Text(Id::Copies, "many".to_owned()));
    handle(&mut ctl, Event::Select(Id::Scaling, 0));
    handle(&mut ctl, Event::Check(Id::Reverse, true));
    let form = form_of(&mut ctl, &mut previews).expect("still open");
    assert_eq!(field(&form, Id::Copies).text, "3");
    assert_eq!(field(&form, Id::Scaling).selected, 0, "Fit to Paper");
    assert!(field(&form, Id::Reverse).checked);
    assert!(field(&form, Id::Collate).enabled, "more than one copy");

    // a custom percentage brings its own box, within 1 and 1000
    let custom = field(&form, Id::Scaling).options.len() - 1;
    handle(&mut ctl, Event::Select(Id::Scaling, custom));
    handle(&mut ctl, Event::Text(Id::Percent, "5000".to_owned()));
    let form = form_of(&mut ctl, &mut previews).expect("still open");
    assert_eq!(field(&form, Id::Percent).text, "100", "5000 % is refused");
    handle(&mut ctl, Event::Text(Id::Percent, "150".to_owned()));
    let form = form_of(&mut ctl, &mut previews).expect("still open");
    assert_eq!(field(&form, Id::Percent).text, "150");
}

#[test]
fn the_pages_of_the_range_stay_in_order_and_inside_the_document() {
    let (mut ctl, mut previews) = print_window();
    if form_of(&mut ctl, &mut previews).is_none() {
        return;
    }
    handle(&mut ctl, Event::Text(Id::First, "5".to_owned()));
    let form = form_of(&mut ctl, &mut previews).expect("still open");
    // a one-page document: both ends stay on page 1, and typing a page makes the range the choice
    assert_eq!(field(&form, Id::First).text, "1");
    assert_eq!(field(&form, Id::Last).text, "1");
    assert_eq!(field(&form, Id::First).pick, Some(true));
    assert_eq!(
        field(&form, Id::RangeMode).selected,
        usize::MAX,
        "neither of the first two"
    );
}

#[test]
fn setup_saves_and_cancel_leaves_nothing_open() {
    let (mut ctl, mut previews) = print_window();
    if form_of(&mut ctl, &mut previews).is_none() {
        return;
    }
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
    ctl.perform(Action::PrintSetup);
    let Some(form) = form_of(&mut ctl, &mut previews) else {
        return;
    };
    assert_eq!(form.ok, "Save");
    assert!(form.ok_enabled, "Setup needs no printer");
    handle(&mut ctl, Event::Ok);
    assert!(!matches!(ctl.dialog, Some(Dialog::Print(_))));
}

#[test]
fn the_progress_window_shows_how_far_the_job_is() {
    let form = progress(2, 8);
    assert_eq!(form.title, "Print");
    assert!(form.ok.is_empty(), "only Cancel");
    let bar = form.fields.first().expect("a bar");
    assert_eq!(bar.kind, Kind::Progress);
    assert_eq!(bar.text, "Printing\u{2026}");
    assert_eq!(bar.hint, "25%");
    assert!((bar.fraction - 0.25).abs() < 1e-6);
    assert_eq!(progress(8, 8).fields[0].hint, "100%", "never past the last");
    assert!(
        progress(0, 0).fields[0].fraction.abs() < 1e-6,
        "no sheets is no progress"
    );
}

#[test]
fn a_click_magnifies_the_preview_and_a_second_one_shows_the_sheet_again() {
    let (mut ctl, mut previews) = print_window();
    let Some(form) = form_of(&mut ctl, &mut previews) else {
        return;
    };
    assert_eq!(form.title, "Print Preview");
    let zoom = |ctl: &Controller| match &ctl.dialog {
        Some(Dialog::Print(dialog)) => dialog.zoom(),
        _ => 0.0,
    };
    handle(&mut ctl, Event::Click(Id::Sheet, 100.0, 100.0));
    assert_eq!(zoom(&ctl), 5.0);
    handle(&mut ctl, Event::Click(Id::Sheet, 100.0, 100.0));
    assert_eq!(zoom(&ctl), 1.0);
}
