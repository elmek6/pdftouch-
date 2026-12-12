//! The strip of open documents, without a window.

use pdftouch_ui::tabs::{TAB_MAX, TAB_MIN, TabsLayout, tab_width};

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
