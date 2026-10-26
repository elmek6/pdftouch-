//! The question windows as forms, without a window: what each one shows and what an event in it
//! does to the state the commands left.

use pdftouch_app::action::Action;
use pdftouch_app::controller::{CloseTarget, Controller, Dialog};
use pdftouch_app::dialogform::{
    Event, Id, Kind, Previews, color_of_hex, form_of, handle, hex_of, number_of, wrap_text,
};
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
    ctl.perform(Action::New);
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
    ctl.perform(Action::New);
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
    ctl.perform(Action::New);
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
    ctl.perform(Action::New);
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
fn shortcuts_lists_every_key_of_the_menus_from_the_action_list() {
    let mut ctl = controller();
    ctl.perform(Action::Shortcuts);
    let form = form_of(&mut ctl, &mut Previews::new()).expect("Shortcuts is a form");
    assert!(form.close);
    let text: String = form.fields.iter().map(|field| field.text.clone()).collect();
    for action in Action::all() {
        for chord in action.shortcuts() {
            assert!(
                text.contains(&chord.label()),
                "{action:?}: {}",
                chord.label()
            );
        }
    }
    assert!(
        form.fields
            .iter()
            .any(|field| field.kind == Kind::Group && field.label == "File")
    );
    handle(&mut ctl, Event::Select(Id::Text, 0));
    assert!(matches!(ctl.dialog, Some(Dialog::Shortcuts)));
    handle(&mut ctl, Event::Cancel);
    assert!(ctl.dialog.is_none());
}
