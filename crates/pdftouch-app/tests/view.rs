//! The page view's arithmetic: what a click hits, where the handles are, what a drag does.
//!
//! The rules are those of the Python original's `PageView`; the numbers below are worked
//! out by hand from them.

use std::collections::BTreeSet;

use pdftouch_app::view::{
    self, Handle, Modifiers, Objects, Point, Rect, ResizeCursor, Scale, view_matrix,
};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;

/// A page of this height at zoom 1, y flipped the way PDFium draws.
fn flipped(height: f64) -> Matrix {
    Matrix::new(1.0, 0.0, 0.0, -1.0, 0.0, height)
}

fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

#[test]
fn an_objects_box_follows_the_device_matrix_and_the_zoom() {
    let view = view_matrix(flipped(100.0), 2.0);
    // page space [left, bottom, right, top]: 10..30 wide, 20..60 tall
    let got = view::object_rect(view, [10.0, 20.0, 30.0, 60.0]);
    assert_eq!(got, rect(20.0, 80.0, 60.0, 160.0));
}

#[test]
fn a_rotated_page_still_gives_an_upright_box() {
    // a quarter turn swaps the axes
    let turned = Matrix::new(0.0, 1.0, 1.0, 0.0, 0.0, 0.0);
    let got = view::object_rect(view_matrix(turned, 1.0), [10.0, 20.0, 30.0, 25.0]);
    assert_eq!(got, rect(20.0, 10.0, 25.0, 30.0));
}

#[test]
fn the_smallest_object_under_the_pointer_comes_first() {
    let kinds = [Kind::Path, Kind::Text, Kind::Image];
    let bounds = [
        [0.0, 0.0, 100.0, 100.0], // a background
        [10.0, 10.0, 30.0, 20.0], // text on it
        [200.0, 200.0, 210.0, 210.0],
    ];
    let hidden = BTreeSet::new();
    let objects = Objects {
        kinds: &kinds,
        bounds: &bounds,
        hidden: &hidden,
    };
    let view = view_matrix(Matrix::default(), 1.0);
    assert_eq!(
        view::hits(view, 1.0, Point::new(15.0, 15.0), objects),
        vec![1, 0]
    );
    assert_eq!(
        view::hits(view, 1.0, Point::new(50.0, 50.0), objects),
        vec![0]
    );
    assert!(view::hits(view, 1.0, Point::new(150.0, 150.0), objects).is_empty());
}

#[test]
fn of_two_equal_boxes_the_later_one_is_on_top() {
    let kinds = [Kind::Path, Kind::Path, Kind::Path];
    let bounds = [[0.0, 0.0, 10.0, 10.0]; 3];
    let hidden = BTreeSet::new();
    let objects = Objects {
        kinds: &kinds,
        bounds: &bounds,
        hidden: &hidden,
    };
    let view = view_matrix(Matrix::default(), 1.0);
    assert_eq!(
        view::hits(view, 1.0, Point::new(5.0, 5.0), objects),
        vec![2, 1, 0]
    );
}

#[test]
fn a_click_may_miss_by_two_pixels_whatever_the_zoom() {
    let kinds = [Kind::Path];
    let bounds = [[10.0, 10.0, 20.0, 20.0]];
    let hidden = BTreeSet::new();
    let objects = Objects {
        kinds: &kinds,
        bounds: &bounds,
        hidden: &hidden,
    };
    // at zoom 2 two pixels are one point: the box ends at x = 40, a hit reaches x = 42
    let view = view_matrix(Matrix::default(), 2.0);
    assert_eq!(
        view::hits(view, 2.0, Point::new(41.5, 30.0), objects),
        vec![0]
    );
    assert!(view::hits(view, 2.0, Point::new(43.0, 30.0), objects).is_empty());
}

#[test]
fn a_switched_off_kind_cannot_be_hit_or_banded() {
    let kinds = [Kind::Text, Kind::Image];
    let bounds = [[0.0, 0.0, 10.0, 10.0], [0.0, 0.0, 10.0, 10.0]];
    let hidden = BTreeSet::from([Kind::Image]);
    let objects = Objects {
        kinds: &kinds,
        bounds: &bounds,
        hidden: &hidden,
    };
    let view = view_matrix(Matrix::default(), 1.0);
    assert_eq!(
        view::hits(view, 1.0, Point::new(5.0, 5.0), objects),
        vec![0]
    );
    assert_eq!(
        view::band_hits(view, rect(-5.0, -5.0, 50.0, 50.0), objects),
        vec![0]
    );
}

#[test]
fn a_band_takes_only_what_lies_wholly_inside_it() {
    let kinds = [Kind::Path, Kind::Path];
    let bounds = [[10.0, 10.0, 20.0, 20.0], [10.0, 10.0, 60.0, 20.0]];
    let hidden = BTreeSet::new();
    let objects = Objects {
        kinds: &kinds,
        bounds: &bounds,
        hidden: &hidden,
    };
    let view = view_matrix(Matrix::default(), 1.0);
    assert_eq!(
        view::band_hits(view, rect(0.0, 0.0, 30.0, 30.0), objects),
        vec![0]
    );
    assert_eq!(
        view::band_hits(view, rect(0.0, 0.0, 100.0, 100.0), objects),
        vec![0, 1]
    );
}

#[test]
fn the_handles_sit_on_the_box_and_a_flat_box_has_only_corners() {
    let big = rect(100.0, 100.0, 200.0, 180.0);
    assert_eq!(Handle::NorthWest.position(&big), Point::new(100.0, 100.0));
    assert_eq!(Handle::South.position(&big), Point::new(150.0, 180.0));
    assert_eq!(Handle::East.position(&big), Point::new(200.0, 140.0));
    assert_eq!(
        view::handle_at(&big, Point::new(152.0, 98.0)),
        Some(Handle::North)
    );
    assert_eq!(view::handle_at(&big, Point::new(150.0, 140.0)), None);

    // 10 wide: the middle of the top edge would sit on the corners
    let narrow = rect(100.0, 100.0, 110.0, 200.0);
    assert_eq!(
        view::handle_at(&narrow, Point::new(105.0, 100.0)),
        Some(Handle::NorthWest),
        "the corner is found, not the edge handle between the corners"
    );
    assert_eq!(
        view::handle_at(&narrow, Point::new(100.0, 150.0)),
        Some(Handle::West)
    );
}

#[test]
fn each_handle_has_the_cursor_of_its_direction() {
    assert_eq!(Handle::North.cursor(), ResizeCursor::Vertical);
    assert_eq!(Handle::West.cursor(), ResizeCursor::Horizontal);
    assert_eq!(Handle::NorthWest.cursor(), ResizeCursor::DiagonalDown);
    assert_eq!(Handle::SouthEast.cursor(), ResizeCursor::DiagonalDown);
    assert_eq!(Handle::NorthEast.cursor(), ResizeCursor::DiagonalUp);
    assert_eq!(Handle::SouthWest.cursor(), ResizeCursor::DiagonalUp);
}

#[test]
fn shift_locks_a_drag_to_one_axis() {
    let drag = Point::new(10.0, -30.0);
    assert_eq!(view::drag_offset(drag, Modifiers::default()), drag);
    assert_eq!(view::drag_offset(drag, shift()), Point::new(0.0, -30.0));
    assert_eq!(
        view::drag_offset(Point::new(30.0, 30.0), shift()),
        Point::new(30.0, 0.0),
        "a tie goes to the horizontal"
    );
}

#[test]
fn a_corner_resize_scales_about_the_opposite_corner() {
    let object = rect(100.0, 100.0, 200.0, 150.0);
    let scale = view::resize_scale(
        Handle::SouthEast,
        &object,
        Point::new(100.0, 25.0),
        Modifiers::default(),
    );
    assert_eq!(scale.anchor, Point::new(100.0, 100.0));
    assert_eq!((scale.sx, scale.sy), (2.0, 1.5));
    assert_eq!(
        view::resized_rect(&object, scale),
        rect(100.0, 100.0, 300.0, 175.0)
    );
    // the north-west handle pulls the other way and anchors at the south-east corner
    let scale = view::resize_scale(
        Handle::NorthWest,
        &object,
        Point::new(-50.0, 0.0),
        Modifiers::default(),
    );
    assert_eq!(scale.anchor, Point::new(200.0, 150.0));
    assert_eq!((scale.sx, scale.sy), (1.5, 1.0));
}

#[test]
fn an_edge_handle_changes_one_direction_only() {
    let object = rect(100.0, 100.0, 200.0, 150.0);
    let scale = view::resize_scale(
        Handle::East,
        &object,
        Point::new(50.0, 999.0),
        Modifiers::default(),
    );
    assert_eq!((scale.sx, scale.sy), (1.5, 1.0));
    assert_eq!(scale.anchor, Point::new(100.0, 125.0));
}

#[test]
fn a_resize_never_goes_below_two_pixels_and_shift_keeps_the_ratio() {
    let object = rect(0.0, 0.0, 100.0, 50.0);
    let squashed = view::resize_scale(
        Handle::East,
        &object,
        Point::new(-500.0, 0.0),
        Modifiers::default(),
    );
    assert_eq!(squashed.sx, 2.0 / 100.0);

    let kept = view::resize_scale(Handle::SouthEast, &object, Point::new(100.0, 5.0), shift());
    assert_eq!((kept.sx, kept.sy), (2.0, 2.0), "the larger change wins");
    // an edge handle ignores Shift
    let edge = view::resize_scale(Handle::South, &object, Point::new(0.0, 50.0), shift());
    assert_eq!((edge.sx, edge.sy), (1.0, 2.0));
}

#[test]
fn a_scaled_box_stays_ordered_whichever_way_the_factor_points() {
    let object = rect(10.0, 10.0, 20.0, 20.0);
    let scale = Scale {
        sx: -1.0,
        sy: 1.0,
        anchor: Point::new(10.0, 10.0),
    };
    assert_eq!(
        view::resized_rect(&object, scale),
        rect(0.0, 10.0, 10.0, 20.0)
    );
}

#[test]
fn the_page_space_matrix_of_a_resize_scales_the_object_in_place() {
    // y flipped, zoom 2: pull the south-east corner of a 20 x 10 point box to double width
    let view_matrix = view_matrix(flipped(100.0), 2.0);
    let bounds = [10.0, 70.0, 30.0, 80.0]; // left, bottom, right, top in page points
    let before = view::object_rect(view_matrix, bounds);
    let scale = view::resize_scale(
        Handle::SouthEast,
        &before,
        Point::new(before.width(), 0.0),
        Modifiers::default(),
    );
    let matrix = view::resize_matrix(view_matrix, scale).expect("the view matrix inverts");
    let (left, bottom) = matrix.apply(bounds[0], bounds[1]);
    let (right, top) = matrix.apply(bounds[2], bounds[3]);
    let after = view::object_rect(view_matrix, [left, bottom, right, top]);
    let expected = view::resized_rect(&before, scale);
    for (got, want) in [
        (after.left, expected.left),
        (after.top, expected.top),
        (after.right, expected.right),
        (after.bottom, expected.bottom),
    ] {
        assert!((got - want).abs() < 1e-9, "{after:?} vs {expected:?}");
    }
    // the anchored north-west corner has not moved
    assert!((after.left - before.left).abs() < 1e-9);
    assert!((after.top - before.top).abs() < 1e-9);
    assert!((after.width() - 2.0 * before.width()).abs() < 1e-9);
}

#[test]
fn a_drag_in_pixels_is_a_move_in_page_points() {
    let view = view_matrix(flipped(100.0), 2.0);
    let (dx, dy) =
        view::page_delta(view, Point::new(10.0, 10.0), Point::new(30.0, 50.0)).expect("inverts");
    assert_eq!((dx, dy), (10.0, -20.0), "y points up on the page");
    let singular = Matrix::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(view::page_delta(singular, Point::new(0.0, 0.0), Point::new(1.0, 1.0)).is_none());
}

#[test]
fn zoom_stays_in_range_and_fit_picks_the_smaller_ratio() {
    assert_eq!(view::clamp_zoom(100.0), view::ZOOM_MAX);
    assert_eq!(view::clamp_zoom(0.0), view::ZOOM_MIN);
    assert_eq!(view::zoom_stepped(1.0, 2), 1.5625);
    assert_eq!(view::zoom_stepped(view::ZOOM_MAX, 1), view::ZOOM_MAX);

    // a 600 x 800 page into a 1200 x 800 window
    let room = (1200.0, 800.0);
    assert_eq!(view::zoom_fitting((600.0, 800.0), room, true), Some(2.0));
    assert_eq!(view::zoom_fitting((600.0, 800.0), room, false), Some(1.0));
    assert_eq!(view::zoom_fitting((0.0, 800.0), room, true), None);
}

#[test]
fn a_document_first_shown_fits_the_whole_page_as_in_python() {
    assert_eq!(
        pdftouch_app::view::Fit::OPENING,
        pdftouch_app::view::Fit::Page
    );
    assert_eq!(pdftouch_app::view::Fit::OPENING.label(), "Fit Page");
}
