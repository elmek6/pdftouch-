//! The window's commands without the window: what a command does to the documents, which
//! window it opens and what it leaves to the interface.

use pdftouch_app::action::Action;
use pdftouch_app::controller::{Answer, CloseTarget, Controller, Dialog, Effect};
use pdftouch_app::store::{Store, WindowState};
use pdftouch_app::theme::ThemeKind;
use pdftouch_app::view::Fit;

/// A controller that remembers nothing between runs.
fn controller() -> Controller {
    Controller::new(Store::in_memory())
}

#[test]
fn with_nothing_open_only_the_opening_commands_are_ready() {
    let mut ctl = controller();
    assert!(ctl.enabled(Action::New));
    assert!(ctl.enabled(Action::Open));
    assert!(ctl.enabled(Action::About));
    assert!(!ctl.enabled(Action::Save));
    assert!(!ctl.enabled(Action::Undo));
    assert!(!ctl.enabled(Action::CloseAll));
}

#[test]
fn a_new_document_opens_and_editing_waits_for_the_edit_mode() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert_eq!(ctl.shell.docs().len(), 1);
    assert!(ctl.enabled(Action::Save));
    // the window opens for reading, so editing commands are greyed out
    assert!(!ctl.enabled(Action::AddText));
    ctl.perform(Action::EditMode);
    assert_eq!(ctl.take_effects(), [Effect::CancelPointer]);
    assert!(ctl.enabled(Action::AddText));
}

#[test]
fn commands_the_window_must_carry_out_come_out_as_effects_once() {
    let mut ctl = controller();
    ctl.perform(Action::FitWidth);
    ctl.perform(Action::FitPage);
    ctl.perform(Action::FullScreen);
    ctl.perform(Action::Exit);
    assert_eq!(
        ctl.take_effects(),
        [
            Effect::Fit(Fit::Width),
            Effect::Fit(Fit::Page),
            Effect::ToggleFullScreen,
            Effect::CloseWindow,
        ]
    );
    assert!(ctl.take_effects().is_empty());
}

#[test]
fn the_look_changes_once_and_says_so() {
    let mut ctl = controller();
    let other = ThemeKind::ALL
        .into_iter()
        .find(|kind| *kind != ctl.theme.kind)
        .expect("there is more than one look");
    ctl.perform(Action::Theme(other));
    assert_eq!(ctl.theme.kind, other);
    assert_eq!(ctl.take_effects(), [Effect::ThemeChanged]);
    ctl.perform(Action::Theme(other));
    assert!(ctl.take_effects().is_empty(), "the same look is no change");
}

#[test]
fn closing_a_changed_document_asks_and_discarding_closes_it() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    ctl.perform(Action::Close);
    assert!(matches!(
        ctl.dialog,
        Some(Dialog::Unsaved(CloseTarget::Document(0)))
    ));
    assert_eq!(ctl.unsaved_names(CloseTarget::Document(0)).len(), 1);
    ctl.answer_unsaved(CloseTarget::Document(0), Answer::Cancel);
    assert!(ctl.dialog.is_none());
    assert_eq!(ctl.shell.docs().len(), 1, "cancel closes nothing");
    ctl.answer_unsaved(CloseTarget::Document(0), Answer::Discard);
    assert!(ctl.shell.docs().is_empty());
}

#[test]
fn the_window_closes_at_once_when_nothing_is_unsaved() {
    let mut ctl = controller();
    assert!(!ctl.close_requested());
    assert!(ctl.allow_close);
}

#[test]
fn the_window_asks_before_it_closes_over_unsaved_changes() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert!(ctl.close_requested(), "the close is held back");
    assert!(!ctl.allow_close);
    assert!(matches!(
        ctl.dialog,
        Some(Dialog::Unsaved(CloseTarget::Quit))
    ));
    ctl.answer_unsaved(CloseTarget::Quit, Answer::Discard);
    assert!(ctl.allow_close);
    assert_eq!(ctl.take_effects(), [Effect::CloseWindow]);
    assert!(!ctl.close_requested(), "now it may go");
}

#[test]
fn a_command_whose_stage_is_to_come_says_so_instead_of_failing() {
    let mut ctl = controller();
    let waiting = Action::all().into_iter().find(|action| !action.ready());
    if let Some(action) = waiting {
        assert!(!ctl.enabled(action));
        ctl.perform(action);
        assert!(ctl.shell.status().contains("comes with stage"));
    }
}

#[test]
fn a_stored_window_is_cut_to_the_screen_it_opens_on() {
    let stored = WindowState {
        width: 1920.0,
        height: 996.0,
        maximized: true,
    };
    let fitted = stored.fit_into((1280.0, 680.0));
    assert_eq!(
        (fitted.width, fitted.height, fitted.maximized),
        (1280.0, 680.0, true)
    );
    // never below the window's minimum, and an unknown or broken room changes nothing
    let tiny = stored.fit_into((300.0, 200.0));
    assert_eq!((tiny.width, tiny.height), WindowState::MIN);
    assert_eq!(stored.fit_into((f32::NAN, 0.0)), stored);
    // a window that fits stays as it is
    let small = WindowState {
        width: 900.0,
        height: 600.0,
        maximized: false,
    };
    assert_eq!(small.fit_into((1920.0, 1040.0)), small);
    // the first window (nothing stored) is Python's size and is cut the same way: on a 1920 x
    // 1027 work area at 150 % it is 1280 x 685 points, not 1280 x 860 hanging off the screen
    let first = WindowState::FIRST.fit_into((1280.0, 684.67));
    assert_eq!((first.width, first.height), (1280.0, 684.67));
    assert!(!first.maximized);
}

#[test]
fn the_window_size_is_kept_and_a_maximized_window_keeps_the_old_size() {
    let mut ctl = controller();
    ctl.keep_window((900.0, 600.0), false);
    let window = ctl.shell.store().window().expect("it was written");
    assert_eq!(
        (window.width, window.height, window.maximized),
        (900.0, 600.0, false)
    );
    ctl.keep_window((1920.0, 1080.0), true);
    let window = ctl.shell.store().window().expect("it was written");
    assert_eq!(
        (window.width, window.height, window.maximized),
        (900.0, 600.0, true)
    );
}

#[test]
fn the_title_is_given_again_only_when_it_changes() {
    let mut ctl = controller();
    assert_eq!(ctl.new_title(), None);
    ctl.perform(Action::New);
    let title = ctl.new_title().expect("a document is shown now");
    assert!(title.contains("Untitled"));
    assert_eq!(ctl.new_title(), None);
}

#[test]
fn the_page_box_goes_to_the_page_typed_or_says_what_is_allowed() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    ctl.page_box = "7".to_owned();
    ctl.submit_page_box();
    assert!(
        ctl.shell.status().contains("between 1 and 1"),
        "{}",
        ctl.shell.status()
    );
    ctl.page_box = " 1 ".to_owned();
    ctl.submit_page_box();
    assert_eq!(ctl.shell.current().map(|open| open.page), Some(0));
    ctl.page_box = "x".to_owned();
    ctl.sync_page_box();
    assert_eq!(ctl.page_box, "1");
}

#[test]
fn the_zoom_list_sets_the_zoom_and_names_it() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    ctl.zoom_percent(200);
    assert_eq!(ctl.zoom_label(), "200%");
}

#[test]
fn the_zoom_box_takes_a_percentage_or_a_fit_and_ignores_the_rest() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert_eq!(ctl.submit_zoom_box(" 150% "), None);
    assert_eq!(ctl.zoom_label(), "150%");
    assert_eq!(ctl.submit_zoom_box("62,5"), None);
    assert_eq!(ctl.zoom_label(), "62%");
    ctl.submit_zoom_box("lots");
    ctl.submit_zoom_box("NaN");
    ctl.submit_zoom_box("inf");
    assert_eq!(ctl.zoom_label(), "62%");
    ctl.submit_zoom_box("100000");
    assert_eq!(ctl.zoom_label(), "400%");
    assert_eq!(ctl.submit_zoom_box("fit page"), Some(Fit::Page));
    assert_eq!(ctl.submit_zoom_box("Fit width"), Some(Fit::Width));
}

#[test]
fn a_held_paste_chord_pastes_once_and_a_text_box_keeps_the_keys() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    ctl.perform(Action::EditMode);
    let _ = ctl.take_effects();
    // nothing on the clipboard to paste is the controller's own business: only what is asked
    // for and ready comes back
    let first = ctl.clipboard_actions(false, false, true, false);
    let held = ctl.clipboard_actions(false, false, true, false);
    assert!(!held.contains(&Action::Paste), "a held key pastes once");
    assert_eq!(first.contains(&Action::Paste), ctl.enabled(Action::Paste));
    ctl.clipboard_actions(false, false, false, false);
    assert!(
        ctl.clipboard_actions(true, true, true, true).is_empty(),
        "a text box has the keyboard"
    );
}

#[test]
fn selection_keys_stay_out_of_a_text_box_and_every_key_waits_for_a_window() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert!(ctl.shortcut_wanted(Action::Save, true));
    assert!(!ctl.shortcut_wanted(Action::SelectAll, true) || !ctl.enabled(Action::SelectAll));
    ctl.perform(Action::About);
    assert!(
        !ctl.shortcut_wanted(Action::Save, false),
        "a window is open"
    );
}

#[test]
fn a_tab_switched_to_is_noticed_once_and_closing_an_unsaved_one_asks() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert!(ctl.tab_changed());
    assert!(!ctl.tab_changed());
    ctl.close_tab(5); // no such tab: nothing happens
    assert_eq!(ctl.shell.docs().len(), 1);
    ctl.close_tab(0);
    assert!(
        matches!(ctl.dialog, Some(Dialog::Unsaved(CloseTarget::Document(0)))),
        "a new document is not saved yet"
    );
    assert_eq!(ctl.shell.docs().len(), 1);
}

#[test]
fn the_search_box_searches_and_then_steps() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    ctl.find_text = "nothing here".to_owned();
    ctl.submit_find(false);
    assert_eq!(ctl.shell.find_query(), "nothing here");
    ctl.submit_find(true); // the same text again steps instead of searching anew
    assert_eq!(ctl.shell.find_query(), "nothing here");
}

#[test]
fn continuous_scrolling_is_on_at_first_and_a_switch_that_is_remembered() {
    let mut ctl = controller();
    assert_eq!(ctl.checked(Action::ContinuousScrolling), Some(true));
    assert!(ctl.enabled(Action::ContinuousScrolling));
    ctl.perform(Action::ContinuousScrolling);
    assert!(!ctl.continuous);
    assert_eq!(ctl.checked(Action::ContinuousScrolling), Some(false));
}

#[test]
fn ctrl_tab_goes_round_the_open_documents() {
    let mut ctl = controller();
    ctl.perform(Action::New);
    assert!(!ctl.enabled(Action::NextDocument));
    ctl.perform(Action::New);
    ctl.perform(Action::New);
    assert!(ctl.enabled(Action::NextDocument));
    assert_eq!(ctl.shell.current_index(), Some(2));
    ctl.perform(Action::NextDocument);
    assert_eq!(ctl.shell.current_index(), Some(0));
    ctl.perform(Action::PreviousDocument);
    assert_eq!(ctl.shell.current_index(), Some(2));
    ctl.perform(Action::PreviousDocument);
    assert_eq!(ctl.shell.current_index(), Some(1));
}
