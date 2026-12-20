//! The strip of open documents and the two modes of the window, without a window.

use pdftouch_pdfium::FindOptions;
use pdftouch_ui::shell::{Mode, Shell};
use pdftouch_ui::tabs::{TAB_MAX, TAB_MIN, TabsLayout, tab_width};

const REGEX: FindOptions = FindOptions {
    regex: true,
    match_case: false,
    whole_word: false,
};

#[test]
fn a_layout_is_read_back_from_its_label_and_a_stranger_is_the_default() {
    for layout in TabsLayout::ALL {
        assert_eq!(TabsLayout::from_label(Some(layout.label())), layout);
    }
    assert_eq!(
        TabsLayout::from_label(Some("diagonal")),
        TabsLayout::Horizontal
    );
    assert_eq!(TabsLayout::from_label(None), TabsLayout::Horizontal);
}

#[test]
fn tabs_share_the_room_within_limits() {
    assert_eq!(tab_width(1000.0, 2), TAB_MAX);
    assert_eq!(tab_width(400.0, 4), 100.0);
    // too many for the room: they stop shrinking and the row scrolls
    assert_eq!(tab_width(400.0, 40), TAB_MIN);
    assert_eq!(tab_width(f32::NAN, 3), TAB_MAX);
    assert_eq!(tab_width(400.0, 0), TAB_MAX);
}

#[test]
fn a_bare_shell_edits_and_view_mode_blocks_selection() {
    let mut shell = Shell::new();
    assert_eq!(shell.mode(), Mode::Edit);
    shell.set_mode(Mode::View);
    assert_eq!(shell.mode(), Mode::View);
    // nothing open: nothing to find, and asking is harmless
    shell.find("anything", FindOptions::default());
    assert_eq!(shell.find_progress(), None);
    shell.find_step(1);
    shell.set_mode(Mode::Edit);
    assert_eq!(shell.mode(), Mode::Edit);
}

#[test]
fn view_mode_selects_nothing_and_a_search_without_text_finds_nothing() {
    use pdftouch_core::pagerange::PageSize;
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| editor.append(b"0 0 1 rg 100 100 50 50 re f"))
        .expect("a rectangle is drawn");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    }
    shell.select(&[0]);
    assert_eq!(shell.selection(), [0]);

    shell.set_mode(Mode::View);
    assert!(
        shell.selection().is_empty(),
        "going back to View drops the selection"
    );
    assert!(!shell.editable());
    shell.select(&[0]);
    assert!(
        shell.selection().is_empty(),
        "nothing is selectable while reading"
    );

    shell.find("hello", FindOptions::default());
    assert_eq!(shell.find_progress(), Some((0, 0)));
    shell.find_step(1);
    assert_eq!(shell.find_progress(), Some((0, 0)));
    shell.set_mode(Mode::Edit);
    assert_eq!(shell.find_progress(), None, "editing drops the search");
    shell.select(&[0]);
    assert_eq!(shell.selection(), [0]);
}

#[test]
fn a_bad_regular_expression_is_said_and_finds_nothing() {
    let mut shell = Shell::new();
    shell.find("(unclosed", REGEX);
    assert_eq!(shell.find_progress(), None);
    assert!(shell.status().contains("not a valid regular expression"));
    shell.find("h.llo", REGEX);
    assert_eq!(shell.find_progress(), None, "no document, no search");
}

#[test]
fn every_document_keeps_its_own_mode() {
    use pdftouch_core::pagerange::PageSize;
    let mut shell = Shell::new();
    shell.set_mode(Mode::View);
    shell.new_document(PageSize::A4).expect("first");
    shell.new_document(PageSize::A4).expect("second");
    assert_eq!(
        shell.mode(),
        Mode::View,
        "new documents open in the window's mode"
    );
    shell.set_mode(Mode::Edit);
    assert_eq!(shell.mode(), Mode::Edit);
    shell.switch_to(0);
    assert_eq!(
        shell.mode(),
        Mode::View,
        "the other document is still only read"
    );
    shell.switch_to(1);
    assert_eq!(shell.mode(), Mode::Edit);
}
