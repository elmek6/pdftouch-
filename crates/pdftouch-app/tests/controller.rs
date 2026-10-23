//! The window's commands without the window: what a command does to the documents, which
//! window it opens and what it leaves to the interface.

use pdftouch_app::action::Action;
use pdftouch_app::controller::{Answer, CloseTarget, Controller, Dialog, Effect};
use pdftouch_app::store::Store;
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
