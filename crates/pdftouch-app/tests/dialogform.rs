//! The question windows as forms, without a window: what each one shows and what an event in it
//! does to the state the commands left.

use pdftouch_app::action::Action;
use pdftouch_app::controller::{CloseTarget, Controller, Dialog};
use pdftouch_app::dialogform::{
    Event, Id, Kind, Previews, color_of_hex, form_of, handle, hex_of, number_of, wrap_text,
};
use pdftouch_app::newdialog::NewDocument;
use pdftouch_app::pagedialog::{Choice, PageKind};
use pdftouch_app::store::Store;
use pdftouch_app::tabs::TabsLayout;
use pdftouch_app::theme::ThemeKind;

fn controller() -> Controller {
    Controller::new(Store::in_memory())
}

#[test]
fn hex_numbers_and_typed_numbers_are_read_the_way_people_write_them() {
    assert_eq!(color_of_hex("#ff8000"), Some([255, 128, 0]));
    assert_eq!(color_of_hex("00A0dc"), Some([0, 160, 220]));
    assert_eq!(color_of_hex("#ff80"), None);
    assert_eq!(color_of_hex("#gg0000"), None);
    assert_eq!(hex_of([255, 128, 0]), "#ff8000");
    assert_eq!(number_of(" 7,5 "), Some(7.5));
    assert_eq!(number_of("12"), Some(12.0));
    assert_eq!(number_of("abc"), None);
    assert_eq!(number_of("NaN"), None);
    assert_eq!(number_of("inf"), None);
}

#[test]
fn a_long_note_is_broken_into_lines_that_fit() {
    let text = "Windows lets only you choose the default program. After OK, pick PDF Touch+";
    let wrapped = wrap_text(text, 30);
    assert!(wrapped.lines().all(|line| line.chars().count() <= 30));
    assert_eq!(
        wrapped.split_whitespace().collect::<Vec<_>>().join(" "),
        text
    );
    assert_eq!(wrap_text("short", 30), "short");
    assert_eq!(wrap_text("a\nb", 30), "a\nb", "a line break stays");
}

#[test]
fn no_window_waiting_is_no_form_and_a_notice_is_not_one() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    assert!(form_of(&mut ctl, &mut previews).is_none());
    ctl.dialog = Some(Dialog::Unsaved(CloseTarget::Quit));
    assert!(form_of(&mut ctl, &mut previews).is_none());
    assert!(
        matches!(ctl.dialog, Some(Dialog::Unsaved(CloseTarget::Quit))),
        "the window waits on"
    );
}

#[test]
fn settings_show_their_boxes_and_a_tick_changes_only_the_state() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.perform(Action::Settings);
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert_eq!(form.title, "Settings");
    let ids: Vec<Id> = form.fields.iter().map(|field| field.id).collect();
    assert!(ids.contains(&Id::Explorer) && ids.contains(&Id::Viewer) && ids.contains(&Id::Tabs));
    assert!(!Event::Select(Id::Tabs, 1).remakes());
    assert!(Event::Press(Id::DefaultApps).remakes());

    handle(&mut ctl, Event::Select(Id::Tabs, 1));
    let again = form_of(&mut ctl, &mut previews).expect("still open");
    let tabs = again
        .fields
        .iter()
        .find(|field| field.id == Id::Tabs)
        .expect("the tabs field");
    assert_eq!(tabs.selected, 1);

    handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
    assert_eq!(ctl.tabs_layout, TabsLayout::Vertical);
}

#[test]
fn the_theme_is_chosen_in_settings_too() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.perform(Action::Settings);
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    let theme = form
        .fields
        .iter()
        .find(|field| field.id == Id::Theme)
        .expect("the theme field");
    assert_eq!(theme.selected, 0, "light to start with");
    handle(&mut ctl, Event::Select(Id::Theme, 1));
    handle(&mut ctl, Event::Cancel);
    assert_eq!(ctl.theme.kind, ThemeKind::Light, "Cancel changes nothing");

    ctl.perform(Action::Settings);
    handle(&mut ctl, Event::Select(Id::Theme, 1));
    handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
    assert_eq!(ctl.theme.kind, ThemeKind::Dark);
}

#[test]
fn cancelling_settings_changes_nothing() {
    let mut ctl = controller();
    ctl.perform(Action::Settings);
    handle(&mut ctl, Event::Select(Id::Tabs, 1));
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
    assert_eq!(ctl.tabs_layout, TabsLayout::Horizontal);
}

#[test]
fn the_colour_window_takes_a_hex_number_or_a_preset() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.dialog = Some(Dialog::Color(pdftouch_app::controller::ColorState {
        fill: true,
        color: [0, 0, 0],
    }));
    handle(&mut ctl, Event::Text(Id::Color, "#102030".to_owned()));
    handle(&mut ctl, Event::Text(Id::Color, "nonsense".to_owned()));
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    let field = form.fields.first().expect("a colour field");
    assert_eq!(field.kind, Kind::Color);
    assert_eq!(field.color, [0x10, 0x20, 0x30], "a bad number is ignored");
    handle(&mut ctl, Event::Color(Id::Color, [255, 0, 0]));
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert_eq!(
        form.fields.first().map(|field| field.color),
        Some([255, 0, 0])
    );
}

#[test]
fn add_text_asks_for_text_before_it_can_insert() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.new_blank();
    ctl.open_add_text(pdftouch_core::insert::Point::new(100.0, 700.0));
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert_eq!(form.title, "Add Text");
    assert!(!form.ok_enabled, "no text yet");
    assert!(form.fields.iter().any(|field| field.focus));
    handle(&mut ctl, Event::Text(Id::Text, "Hello".to_owned()));
    handle(&mut ctl, Event::Text(Id::Size, "400".to_owned()));
    match &ctl.dialog {
        Some(Dialog::AddText(state)) => {
            assert_eq!(state.text, "Hello");
            assert!(
                state.size <= pdftouch_app::shell::TEXT_SIZES.1,
                "the size is kept in range"
            );
        }
        _ => panic!("the window is still open"),
    }
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
}

#[test]
fn a_page_window_keeps_what_is_typed_and_refuses_inside_the_window() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.new_blank();
    ctl.open_page_dialog(PageKind::Delete);
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert_eq!(form.title, "Delete Pages");
    // typing a range makes the range the choice
    handle(&mut ctl, Event::Text(Id::Range, "9".to_owned()));
    match &ctl.dialog {
        Some(Dialog::Page(dialog)) => {
            assert_eq!(dialog.choice, Choice::Range);
            assert_eq!(dialog.range, "9");
        }
        _ => panic!("the window is open"),
    }
    // page 9 is not there: the window stays and says why
    handle(&mut ctl, Event::Ok);
    let form = form_of(&mut ctl, &mut previews).expect("still open");
    assert!(form.fields.iter().any(|field| field.kind == Kind::Error));
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
}

#[test]
fn a_move_window_keeps_the_number_within_the_document() {
    let mut ctl = controller();
    ctl.new_blank();
    ctl.open_page_dialog(PageKind::Move);
    handle(&mut ctl, Event::Text(Id::Target, "99".to_owned()));
    match &ctl.dialog {
        Some(Dialog::Page(dialog)) => assert_eq!(dialog.target, 1, "one page only"),
        _ => panic!("the window is open"),
    }
}

#[test]
fn box_numbers_stay_in_their_range_and_a_bad_number_is_ignored() {
    let mut ctl = controller();
    ctl.new_blank();
    ctl.open_page_dialog(PageKind::Layout);
    handle(&mut ctl, Event::Text(Id::MediaBox(2), "0".to_owned()));
    handle(&mut ctl, Event::Text(Id::MediaBox(0), "oops".to_owned()));
    match &ctl.dialog {
        Some(Dialog::Page(dialog)) => {
            assert!(dialog.media.0[2] >= 1.0, "a width is at least a point");
            assert!(dialog.media.0[0].is_finite());
        }
        _ => panic!("the window is open"),
    }
}

#[test]
fn about_is_a_form_that_carries_the_icon_attribution_and_only_closes() {
    let mut ctl = controller();
    ctl.perform(Action::About);
    let form = form_of(&mut ctl, &mut Previews::new()).expect("About is a form");
    assert!(form.close);
    assert!(form.ok.is_empty());
    assert!(
        form.fields
            .iter()
            .any(|field| field.text.contains("FatCow"))
    );
    assert!(
        form.fields
            .iter()
            .any(|field| field.text.contains(env!("CARGO_PKG_VERSION")))
    );
    handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
}

#[test]
fn shortcuts_is_pythons_table_with_the_information_sign() {
    let mut ctl = controller();
    ctl.perform(Action::Shortcuts);
    let form = form_of(&mut ctl, &mut Previews::new()).expect("Shortcuts is a form");
    assert!(form.close);
    assert_eq!(form.fields.len(), 17);
    assert!(form.fields.iter().all(|field| field.kind == Kind::Pair));
    assert_eq!(form.fields.iter().filter(|field| field.info).count(), 1);
    assert!(form.fields[0].info);
    assert_eq!(form.fields[0].label, "F2");
    assert_eq!(form.fields[16].label, "Properties panel");
    // long texts break into lines, as Python's do
    assert!(form.fields[0].text.contains('\n'));
    handle(&mut ctl, Event::Select(Id::Text, 0));
    assert!(matches!(ctl.dialog, Some(Dialog::Shortcuts)));
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
}

#[test]
fn new_asks_before_it_makes_a_document_and_lists_pdf_and_image() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.perform(Action::New);
    assert!(matches!(ctl.dialog, Some(Dialog::New(_))));
    assert!(ctl.shell.docs().is_empty(), "nothing is made before Create");
    // no clipboard picture is known here: start from the window as it opens without one
    ctl.dialog = Some(Dialog::New(Box::new(NewDocument::new(None))));
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert_eq!(form.title, "New");
    assert_eq!(form.ok, "Create");
    let width = form
        .fields
        .iter()
        .find(|field| field.id == Id::PaperWidth)
        .expect("a width");
    assert_eq!(width.text, "210");
    assert!(!width.enabled, "A4 is a standard size");
    // Landscape swaps the sides, Custom frees them
    handle(&mut ctl, Event::Select(Id::Orientation, 1));
    handle(&mut ctl, Event::Select(Id::Paper, 6));
    handle(&mut ctl, Event::Text(Id::PaperWidth, "100".to_owned()));
    handle(&mut ctl, Event::Text(Id::PaperHeight, "0".to_owned()));
    match &ctl.dialog {
        Some(Dialog::New(window)) => {
            assert!(window.custom());
            assert_eq!(window.width_mm, 100.0);
            assert_eq!(window.height_mm, 1.0, "a side is at least 1 mm");
        }
        _ => panic!("the window is open"),
    }
    handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
    let open = ctl.shell.current().expect("a document");
    assert!(open.document.dirty());
    assert!(open.image.is_none());
}

#[test]
fn new_image_makes_an_empty_picture_document_of_the_size_asked() {
    let mut ctl = controller();
    let mut previews = Previews::new();
    ctl.dialog = Some(Dialog::New(Box::new(NewDocument::new(None))));
    handle(&mut ctl, Event::Select(Id::NewImage, 0));
    handle(&mut ctl, Event::Text(Id::PixelsWide, "600".to_owned()));
    handle(&mut ctl, Event::Text(Id::PixelsHigh, "300".to_owned()));
    handle(&mut ctl, Event::Text(Id::Resolution, "150".to_owned()));
    let form = form_of(&mut ctl, &mut previews).expect("a form");
    assert!(
        form.fields
            .iter()
            .any(|field| field.text == "= 101.6 × 50.8 mm")
    );
    assert!(
        form.fields
            .iter()
            .find(|field| field.id == Id::PaperWidth)
            .is_some_and(|field| !field.enabled)
    );
    handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
    let open = ctl.shell.current().expect("a document");
    let image = open.image.as_ref().expect("a picture document");
    assert_eq!((image.width, image.height), (600, 300));
    assert_eq!(image.dpi.0, 150.0);
    assert!(open.document.dirty(), "a new picture is unsaved work");
}

#[test]
fn new_image_refuses_a_picture_that_is_too_large_inside_the_window() {
    let mut ctl = controller();
    ctl.dialog = Some(Dialog::New(Box::new(NewDocument::new(None))));
    handle(&mut ctl, Event::Select(Id::NewImage, 0));
    handle(&mut ctl, Event::Text(Id::PixelsWide, "30000".to_owned()));
    handle(&mut ctl, Event::Text(Id::PixelsHigh, "30000".to_owned()));
    handle(&mut ctl, Event::Ok);
    assert!(
        matches!(ctl.dialog, Some(Dialog::New(_))),
        "the window stays"
    );
    assert!(ctl.shell.docs().is_empty());
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
}
