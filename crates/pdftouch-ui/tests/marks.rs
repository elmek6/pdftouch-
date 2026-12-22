//! The marks over the page, made from an overlay with no window and no renderer.

use pdftouch_ui::gesture::{Overlay, SelectionBox, Shown};
use pdftouch_ui::marks::{MarkKind, marks};
use pdftouch_ui::shell::Tool;
use pdftouch_ui::view::{Point, Rect};

const PAGE: (f64, f64) = (600.0, 800.0);

fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

fn kinds(overlay: &Overlay) -> Vec<MarkKind> {
    marks(overlay, PAGE).iter().map(|mark| mark.kind).collect()
}

#[test]
fn nothing_over_the_page_makes_no_marks() {
    assert!(marks(&Overlay::default(), PAGE).is_empty());
}

#[test]
fn search_hits_come_first_and_the_current_one_is_told_apart() {
    let overlay = Overlay {
        finds: vec![
            (false, rect(1.0, 1.0, 5.0, 5.0)),
            (true, rect(9.0, 9.0, 20.0, 20.0)),
        ],
        hover: Some(rect(0.0, 0.0, 3.0, 3.0)),
        ..Overlay::default()
    };
    assert_eq!(
        kinds(&overlay),
        [MarkKind::Find, MarkKind::FindCurrent, MarkKind::Hover]
    );
}

#[test]
fn one_selected_object_gets_its_box_then_its_handles() {
    let overlay = Overlay {
        single: Some(SelectionBox {
            rect: rect(10.0, 10.0, 50.0, 40.0),
            ghost: None,
            handles: vec![Point::new(10.0, 10.0), Point::new(50.0, 40.0)],
        }),
        ..Overlay::default()
    };
    let made = marks(&overlay, PAGE);
    assert_eq!(
        made.iter().map(|mark| mark.kind).collect::<Vec<_>>(),
        [MarkKind::Single, MarkKind::Handle, MarkKind::Handle]
    );
    // a handle is a square round its place
    assert_eq!(made[1].rect.center(), Point::new(10.0, 10.0));
    assert_eq!(made[1].rect.width(), made[1].rect.height());
}

#[test]
fn a_dragged_object_leaves_a_ghost_under_its_box() {
    let from = rect(10.0, 10.0, 50.0, 40.0);
    let overlay = Overlay {
        many: vec![Shown {
            rect: from.moved(Point::new(100.0, 20.0)),
            ghost_from: Some(from),
        }],
        ..Overlay::default()
    };
    let made = marks(&overlay, PAGE);
    assert_eq!(
        made.iter().map(|mark| mark.kind).collect::<Vec<_>>(),
        [MarkKind::Ghost, MarkKind::Many]
    );
    assert_eq!(made[0].source, Some(from));
    assert_eq!(made[0].rect, from.moved(Point::new(100.0, 20.0)));
}

#[test]
fn several_dragged_objects_share_one_ghost_under_all_their_boxes() {
    let by = Point::new(100.0, 20.0);
    // the two overlap: drawn once each, the overlap would be painted twice
    let froms = [rect(10.0, 10.0, 50.0, 40.0), rect(30.0, 20.0, 90.0, 80.0)];
    let overlay = Overlay {
        many: froms
            .iter()
            .map(|from| Shown {
                rect: from.moved(by),
                ghost_from: Some(*from),
            })
            .collect(),
        ..Overlay::default()
    };
    let made = marks(&overlay, PAGE);
    assert_eq!(
        made.iter().map(|mark| mark.kind).collect::<Vec<_>>(),
        [MarkKind::Ghost, MarkKind::Many, MarkKind::Many]
    );
    let all = rect(10.0, 10.0, 90.0, 80.0);
    assert_eq!((made[0].source, made[0].rect), (Some(all), all.moved(by)));
}

#[test]
fn a_ghost_is_cut_to_the_page_and_its_target_with_it() {
    // the object hangs over the page's left edge by 10 of its 40 pixels
    let from = rect(-10.0, 100.0, 30.0, 140.0);
    let to = from.moved(Point::new(200.0, 0.0));
    let overlay = Overlay {
        dragged: Some((from, to)),
        ..Overlay::default()
    };
    let made = marks(&overlay, PAGE);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].source, Some(rect(0.0, 100.0, 30.0, 140.0)));
    assert_eq!(made[0].rect, rect(200.0, 100.0, 230.0, 140.0));
}

#[test]
fn a_ghost_wholly_off_the_page_is_dropped() {
    let from = rect(-50.0, -50.0, -10.0, -10.0);
    let overlay = Overlay {
        dragged: Some((from, from.moved(Point::new(80.0, 80.0)))),
        ..Overlay::default()
    };
    assert!(marks(&overlay, PAGE).is_empty());
}

#[test]
fn a_line_being_drawn_keeps_its_ends_and_a_rectangle_its_corners() {
    let a = Point::new(5.0, 40.0);
    let b = Point::new(25.0, 10.0);
    let line = Overlay {
        drawing: Some((a, b, Tool::Line)),
        ..Overlay::default()
    };
    let made = marks(&line, PAGE);
    assert_eq!(made[0].kind, MarkKind::DrawLine);
    assert_eq!(made[0].line, Some((a, b)));

    let square = Overlay {
        drawing: Some((a, b, Tool::Rectangle)),
        band: Some(rect(0.0, 0.0, 9.0, 9.0)),
        ..Overlay::default()
    };
    let made = marks(&square, PAGE);
    assert_eq!(
        made.iter().map(|mark| mark.kind).collect::<Vec<_>>(),
        [MarkKind::DrawRect, MarkKind::Band]
    );
    assert_eq!(made[0].rect, rect(5.0, 10.0, 25.0, 40.0));
}
