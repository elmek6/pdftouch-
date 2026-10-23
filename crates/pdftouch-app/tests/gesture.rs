//! The pointer's state machine without any window library: view-pixel positions go in, the
//! shell is asked what happened and the overlay says what would be drawn.
//!
//! These need `pdfium.dll` (the page has to be laid out to be selected); without it they say so
//! and pass.

use pdftouch_app::gesture::{Cursor, Gesture, PageFrame, Pointer};
use pdftouch_app::shell::{Shell, Tool};
use pdftouch_app::view::{Modifiers, Point, ResizeCursor};
use pdftouch_core::pagerange::PageSize;

/// A new A4 document with two rectangles: blue 100,100 50x50 and red 300,300 80x40,
/// in page points from the lower left. `None` without the renderer.
fn shell() -> Option<Shell> {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| {
            editor.append(b"0 0 1 rg 100 100 50 50 re f 1 0 0 rg 300 300 80 40 re f")
        })
        .expect("the rectangles are drawn");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return None;
    }
    Some(shell)
}

/// The page's height in points.
const A4_HEIGHT: f64 = 841.89;

/// A point of the page (points from its lower left corner) in view pixels at the shell's zoom.
fn at(shell: &Shell, x: f64, y_up: f64) -> Point {
    let zoom = shell.zoom();
    Point::new(x * zoom, (A4_HEIGHT - y_up) * zoom)
}

fn drag(
    pointer: &mut Pointer,
    shell: &mut Shell,
    from: Point,
    to: Point,
    modifiers: Modifiers,
) -> Option<Cursor> {
    let frame = PageFrame::of(shell).expect("a page");
    pointer.press(shell, &frame, from, modifiers);
    let mut shape = None;
    for step in 1..=4 {
        let t = f64::from(step) / 4.0;
        let here = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        shape = pointer.drag_to(here);
    }
    pointer.release(shell, &frame, modifiers);
    shape
}

#[test]
fn a_click_selects_the_rectangle_under_it_and_an_empty_click_clears_it() {
    let Some(mut shell) = shell() else { return };
    let mut pointer = Pointer::new();
    let blue = at(&shell, 125.0, 125.0);
    let red = at(&shell, 340.0, 320.0);
    let nothing = at(&shell, 500.0, 600.0);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let click = |pointer: &mut Pointer, shell: &mut Shell, at: Point, modifiers| {
        let frame = PageFrame::of(shell).expect("a page");
        pointer.click(shell, &frame, at, modifiers);
    };

    click(&mut pointer, &mut shell, blue, Modifiers::default());
    assert_eq!(shell.selection(), &[0]);
    click(&mut pointer, &mut shell, red, Modifiers::default());
    assert_eq!(shell.selection(), &[1]);
    click(&mut pointer, &mut shell, blue, shift);
    assert_eq!(shell.selection(), &[0, 1], "Shift adds");
    click(&mut pointer, &mut shell, blue, shift);
    assert_eq!(shell.selection(), &[1], "and takes out again");
    click(&mut pointer, &mut shell, nothing, Modifiers::default());
    assert!(shell.selection().is_empty());
    assert_eq!(pointer.gesture, Gesture::Idle);
}

#[test]
fn dragging_an_object_moves_it_and_shows_where_it_goes_meanwhile() {
    let Some(mut shell) = shell() else { return };
    let mut pointer = Pointer::new();
    let before = shell.layout().expect("a page").bounds;
    let from = at(&shell, 125.0, 125.0);
    let to = Point::new(from.x + 40.0, from.y - 30.0);

    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.press(&mut shell, &frame, from, Modifiers::default());
    assert!(matches!(pointer.gesture, Gesture::Move { .. }));
    let frame = PageFrame::of(&mut shell).expect("a page");
    assert_eq!(
        pointer.drag_to(to),
        Some(Cursor::Grabbing),
        "the hand closes while it is dragged"
    );
    let overlay = pointer.overlay(&frame, Modifiers::default());
    let single = overlay.single.expect("one object is selected");
    assert_eq!(single.handles.len(), 8);
    assert!(overlay.dragged.is_some(), "the picture moves along");
    pointer.release(&mut shell, &frame, Modifiers::default());

    let after = shell.layout().expect("a page").bounds;
    assert!((after[0][0] - before[0][0] - 40.0).abs() < 0.5, "{after:?}");
    assert!((after[0][1] - before[0][1] - 30.0).abs() < 0.5, "{after:?}");
    assert_eq!(after[1], before[1]);
    assert_eq!(pointer.gesture, Gesture::Idle);
}

#[test]
fn dragging_a_handle_resizes_and_a_band_selects() {
    let Some(mut shell) = shell() else { return };
    let mut pointer = Pointer::new();
    let blue = at(&shell, 125.0, 125.0);
    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.click(&mut shell, &frame, blue, Modifiers::default());
    let before = shell.layout().expect("a page").bounds[0];

    let handle = at(&shell, before[2] + 2.0, before[1] - 2.0);
    let frame = PageFrame::of(&mut shell).expect("a page");
    assert!(matches!(
        pointer.hover_at(&frame, handle, true),
        Some(Cursor::Resize(ResizeCursor::DiagonalDown))
    ));
    let shape = drag(
        &mut pointer,
        &mut shell,
        handle,
        Point::new(handle.x + 50.0, handle.y),
        Modifiers::default(),
    );
    assert!(matches!(shape, Some(Cursor::Resize(_))));
    let after = shell.layout().expect("a page").bounds[0];
    assert!(after[2] - before[2] > 40.0, "{before:?} {after:?}");

    // a band over both rectangles
    let from = at(&shell, 50.0, 50.0);
    let to = at(&shell, 450.0, 400.0);
    drag(&mut pointer, &mut shell, from, to, Modifiers::default());
    assert_eq!(shell.selection(), &[0, 1]);
}

#[test]
fn escape_gives_up_a_gesture_and_a_view_that_cannot_be_edited_does_nothing() {
    let Some(mut shell) = shell() else { return };
    let mut pointer = Pointer::new();
    let blue = at(&shell, 125.0, 125.0);
    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.press(&mut shell, &frame, blue, Modifiers::default());
    pointer.drag_to(Point::new(blue.x + 20.0, blue.y));
    pointer.cancel();
    assert_eq!(pointer.gesture, Gesture::Idle);
    let at_rest = shell.layout().expect("a page").bounds;
    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.release(&mut shell, &frame, Modifiers::default());
    assert_eq!(shell.layout().expect("a page").bounds, at_rest);
}

#[test]
fn the_line_tool_draws_only_a_drag_that_is_long_enough() {
    let Some(mut shell) = shell() else { return };
    shell.set_tool(Tool::Line);
    let mut pointer = Pointer::new();
    let start = at(&shell, 100.0, 500.0);

    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.draw_start(&frame, start);
    pointer.drag_to(Point::new(start.x + 1.0, start.y));
    pointer.release(&mut shell, &frame, Modifiers::default());
    assert_eq!(shell.layout().expect("a page").bounds.len(), 2, "too short");

    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.draw_start(&frame, start);
    pointer.drag_to(Point::new(start.x + 80.0, start.y + 10.0));
    let overlay = pointer.overlay(&frame, Modifiers::default());
    assert!(overlay.drawing.is_some());
    pointer.release(&mut shell, &frame, Modifiers::default());
    assert_eq!(shell.layout().expect("a page").bounds.len(), 3);
}

#[test]
fn arrow_keys_nudge_the_selection_unless_a_text_box_has_the_keyboard() {
    let Some(mut shell) = shell() else { return };
    let mut pointer = Pointer::new();
    let blue = at(&shell, 125.0, 125.0);
    let frame = PageFrame::of(&mut shell).expect("a page");
    pointer.click(&mut shell, &frame, blue, Modifiers::default());
    let before = shell.layout().expect("a page").bounds[0];

    let frame = PageFrame::of(&mut shell).expect("a page");
    Pointer::nudge(&mut shell, &frame, (1.0, 0.0), false, true);
    assert_eq!(shell.layout().expect("a page").bounds[0], before, "typing");
    Pointer::nudge(&mut shell, &frame, (1.0, 0.0), true, false);
    let after = shell.layout().expect("a page").bounds[0];
    assert!(
        (after[0] - before[0] - 10.0).abs() < 0.01,
        "Shift is ten points"
    );
}
