//! The decisions of the page, password and print windows, without a window.

use pdftouch_app::pagedialog::{BoxFields, Choice, PageDialog, PageKind};
use pdftouch_app::password::{PasswordDialog, Purpose, Step};
use pdftouch_app::printdialog::{PREVIEW, PreviewFit, PrintDialog, SheetStep};
use pdftouch_app::shell::{Position, Scope, Shell};
use pdftouch_core::pagerange::PageSize;

fn shell_with(pages: usize) -> Shell {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    for _ in 1..pages {
        shell
            .insert_blank_page(Position::After, [0.0, 0.0, 595.28, 841.89], None)
            .expect("a page");
    }
    shell.go_page(0);
    shell
}

#[test]
fn box_fields_round_trip_through_corners() {
    let corners = [10.0, 20.0, 110.0, 320.0];
    let fields = BoxFields::of(corners);
    assert_eq!(fields.0, [10.0, 20.0, 100.0, 300.0]);
    assert_eq!(fields.corners(), corners);
    assert!(BoxFields::range(0).contains(&-5.0));
    assert!(
        !BoxFields::range(2).contains(&0.0),
        "a size is at least one point"
    );
}

#[test]
fn a_page_window_starts_on_the_current_page_and_follows_the_range_field() {
    let mut shell = shell_with(3);
    shell.go_page(1);
    let mut dialog = PageDialog::new(PageKind::Delete, &mut shell).expect("a document is open");
    assert_eq!(dialog.scope(), Scope::Current);
    dialog.range = "1-2".to_owned();
    dialog.range_typed();
    assert_eq!(dialog.scope(), Scope::Range("1-2".to_owned()));
    assert_eq!(dialog.choice, Choice::Range);
    assert_eq!(dialog.ok_text(), "Delete");
}

#[test]
fn a_refusal_keeps_the_page_window_open_and_an_answer_closes_it() {
    let mut shell = shell_with(3);
    let mut dialog = PageDialog::new(PageKind::Delete, &mut shell).expect("a document is open");
    dialog.range = "9".to_owned();
    dialog.range_typed();
    assert!(!dialog.apply(&mut shell), "page 9 does not exist");
    assert!(dialog.error.is_some());
    dialog.choice = Choice::Current;
    assert!(dialog.apply(&mut shell));
    assert_eq!(shell.page_count(), 2);
}

#[test]
fn the_content_box_is_only_written_when_it_differs_from_the_page_box() {
    let mut shell = shell_with(1);
    let mut dialog = PageDialog::new(PageKind::Layout, &mut shell).expect("a document is open");
    assert_eq!(dialog.crop(), None);
    dialog.content.0[0] += 10.0;
    assert!(dialog.crop().is_some());
    dialog.content_is_page();
    assert_eq!(dialog.crop(), None);
}

#[test]
fn the_preview_page_stays_inside_the_file() {
    let mut shell = shell_with(1);
    let mut dialog = PageDialog::new(PageKind::Delete, &mut shell).expect("a document is open");
    dialog.preview_page = 99;
    assert_eq!(dialog.clamp_preview(4), 4);
    assert_eq!(dialog.preview_page, 4);
    dialog.preview_page = 0;
    dialog.clamp_preview(0);
    assert_eq!(dialog.preview_page, 1);
}

#[test]
fn the_password_field_takes_the_keyboard_once_per_ask() {
    let mut dialog = PasswordDialog::new("C:/x/locked.pdf".into(), Purpose::Open);
    assert_eq!(dialog.file_name(), "locked.pdf");
    assert!(dialog.take_focus());
    assert!(!dialog.take_focus());
    let mut shell = Shell::new();
    // the file is not there: that is not "wrong password", the window is done with
    assert_eq!(dialog.try_password(&mut shell), Step::Done);
}

#[test]
fn the_preview_fits_the_sheet_inside_its_frame() {
    let fit = PreviewFit::of((595.0, 842.0));
    assert!(fit.size.0 <= PREVIEW.0 && fit.size.1 <= PREVIEW.1);
    assert!(fit.offset.0 >= 0.0 && fit.offset.1 >= 0.0);
    assert!((fit.size.0 / fit.size.1 - 595.0 / 842.0).abs() < 1e-3);
    // a paper of no size cannot divide by zero
    let none = PreviewFit::of((0.0, 0.0));
    assert!(none.scale > 0.0 && none.size == (0.0, 0.0));
}

#[test]
fn the_print_window_steps_through_sheets_and_keeps_the_range_ordered() {
    let mut shell = shell_with(3);
    let Some(mut dialog) = PrintDialog::new(&mut shell, true) else {
        return;
    };
    dialog.step(SheetStep::Last, 3);
    assert_eq!(dialog.sheet, 2);
    dialog.step(SheetStep::Next, 3);
    assert_eq!(dialog.sheet, 2, "there is no sheet after the last");
    dialog.step(SheetStep::Previous, 3);
    dialog.step(SheetStep::First, 3);
    dialog.step(SheetStep::Previous, 3);
    assert_eq!(dialog.sheet, 0);

    dialog.form.first = 3;
    dialog.form.last = 1;
    dialog.range_edited(true);
    assert_eq!((dialog.form.first, dialog.form.last), (3, 3));
    dialog.form.first = 1;
    dialog.form.last = 2;
    dialog.form.first = 5;
    dialog.range_edited(false);
    assert_eq!((dialog.form.first, dialog.form.last), (2, 2));
}
