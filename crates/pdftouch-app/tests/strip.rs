//! Continuous scrolling's arithmetic without a window: what is in view, which pages keep
//! their bitmap, and how a place is kept across a zoom.

use pdftouch_app::strip::{KEEP, Place, Strip, Visible};

/// Four pages of 100 pixels with 10 between them: tops 0, 110, 220, 330; ends at 430.
fn four() -> Strip {
    Strip::new(&[100.0; 4], 10.0)
}

#[test]
fn pages_follow_each_other_with_the_gap() {
    let strip = four();
    assert_eq!(strip.len(), 4);
    assert_eq!(strip.top(2), Some(220.0));
    assert_eq!(strip.total(), 430.0);
    assert_eq!(strip.top(4), None);
}

#[test]
fn nothing_is_a_strip_of_nothing() {
    let strip = Strip::new(&[], 10.0);
    assert!(strip.is_empty());
    assert_eq!(strip.total(), 0.0);
    assert!(strip.visible(0.0, 100.0).is_empty());
    assert_eq!(strip.most_visible(0.0, 100.0), None);
    assert_eq!(strip.place(0.0), None);
    assert_eq!(strip.keep(0.0, 100.0), 0..0);
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 0,
                fraction: 0.5
            },
            100.0
        ),
        0.0
    );
}

#[test]
fn bad_heights_count_as_nothing() {
    let strip = Strip::new(&[f64::NAN, -5.0, f64::INFINITY, 50.0], f64::NAN);
    assert_eq!(strip.len(), 4);
    assert_eq!(strip.total(), 50.0);
    assert_eq!(strip.most_visible(0.0, 100.0), Some(3));
}

#[test]
fn the_view_sees_parts_of_pages() {
    let strip = four();
    let seen = strip.visible(80.0, 100.0);
    assert_eq!(
        seen,
        vec![
            Visible {
                page: 0,
                height: 20.0
            },
            Visible {
                page: 1,
                height: 70.0
            }
        ]
    );
    // the gap between two pages shows no page
    assert!(strip.visible(101.0, 5.0).is_empty());
}

#[test]
fn the_page_with_most_in_view_wins_and_a_tie_goes_to_the_lower() {
    let strip = four();
    assert_eq!(strip.most_visible(80.0, 100.0), Some(1));
    // view 50..150 shows 50 of page 0 and 40 of page 1
    assert_eq!(strip.most_visible(50.0, 100.0), Some(0));
    assert_eq!(strip.most_visible(60.0, 100.0), Some(1));
    // exactly equal parts: view 60..140 shows 40 of page 0 and 40 of page 1
    let tie = Strip::new(&[100.0, 100.0], 0.0);
    assert_eq!(tie.most_visible(60.0, 80.0), Some(0));
    assert_eq!(tie.most_visible(60.0, 100.0), Some(1));
}

#[test]
fn bitmaps_are_kept_near_the_view_and_dropped_far_from_it() {
    let heights = vec![100.0; 40];
    let strip = Strip::new(&heights, 0.0);
    // view 200 tall at 2000: keeps 1700 .. 2500; a page that only touches the edge stays
    let kept = strip.keep(2000.0, 200.0);
    assert_eq!(kept, 16..26);
    assert!((KEEP - 1.5).abs() < f64::EPSILON);
    // at the top nothing before the first page
    assert_eq!(strip.keep(0.0, 200.0).start, 0);
    // far past the end keeps nothing
    assert!(strip.keep(1.0e9, 200.0).is_empty());
}

#[test]
fn a_place_survives_a_zoom() {
    let before = four();
    let place = before.place(160.0).expect("a place");
    assert_eq!(place.page, 1);
    assert!((place.fraction - 0.5).abs() < 1e-9);
    // twice the zoom: pages 200 tall, gap the same
    let after = Strip::new(&[200.0; 4], 10.0);
    let scroll = after.scroll_for(place, 100.0);
    assert_eq!(scroll, 210.0 + 100.0);
    assert_eq!(after.place(scroll), Some(place));
}

#[test]
fn scrolling_to_a_place_stays_inside_the_strip() {
    let strip = four();
    // the last page's bottom cannot go above the view's bottom
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 3,
                fraction: 1.0
            },
            100.0
        ),
        330.0
    );
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 0,
                fraction: 0.0
            },
            100.0
        ),
        0.0
    );
    // a page that is not there, a fraction that is not a number
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 9,
                fraction: 0.5
            },
            100.0
        ),
        0.0
    );
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 1,
                fraction: f64::NAN
            },
            100.0
        ),
        110.0
    );
    // a view taller than the strip
    assert_eq!(
        strip.scroll_for(
            Place {
                page: 2,
                fraction: 0.0
            },
            10_000.0
        ),
        0.0
    );
}

#[test]
fn past_the_end_the_place_is_the_last_page() {
    let strip = four();
    let place = strip.place(10_000.0).expect("a place");
    assert_eq!(place.page, 3);
    assert_eq!(place.fraction, 1.0);
    // above the top
    assert_eq!(
        strip.place(-50.0),
        Some(Place {
            page: 0,
            fraction: 0.0
        })
    );
}
