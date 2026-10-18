//! Ported tests for the Qt-free calculations in Python `src/tests/test_printing.py`.

use pdftouch_print::{
    ARRANGE, LayoutError, PrintOptions, RangeMode, Scale, Sheet, Subset, fmt_mm, grid, layout,
    place, render_scale, select_pages, with_copies,
};

const A4: (f64, f64) = (595.0, 842.0);

fn close(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-9, "{left} != {right}");
}

#[test]
fn exposes_arrangements_and_orients_the_grid_to_paper() {
    assert_eq!(ARRANGE, [1, 2, 4, 6, 9]);
    assert_eq!(grid(2, 595.0, 842.0), Ok((1, 2)));
    assert_eq!(grid(2, 842.0, 595.0), Ok((2, 1)));
    assert_eq!(grid(6, 842.0, 595.0), Ok((3, 2)));
    assert_eq!(
        grid(3, 595.0, 842.0),
        Err(LayoutError::UnsupportedArrange(3))
    );
}

#[test]
fn selects_ranges_subsets_and_reverse_order() {
    assert_eq!(select_pages(5, 2, PrintOptions::default()), [0, 1, 2, 3, 4]);
    assert_eq!(
        select_pages(
            5,
            2,
            PrintOptions {
                range_mode: RangeMode::Current,
                ..PrintOptions::default()
            }
        ),
        [2]
    );
    assert_eq!(
        select_pages(
            5,
            2,
            PrintOptions {
                range_mode: RangeMode::Range,
                first: 2,
                last: 4,
                ..PrintOptions::default()
            }
        ),
        [1, 2, 3]
    );
    assert_eq!(
        select_pages(
            5,
            2,
            PrintOptions {
                subset: Subset::Odd,
                ..PrintOptions::default()
            }
        ),
        [0, 2, 4]
    );
    assert_eq!(
        select_pages(
            5,
            2,
            PrintOptions {
                subset: Subset::Even,
                reverse: true,
                ..PrintOptions::default()
            }
        ),
        [3, 1]
    );
    assert_eq!(
        select_pages(
            5,
            0,
            PrintOptions {
                range_mode: RangeMode::Range,
                first: 9,
                last: 12,
                ..PrintOptions::default()
            }
        ),
        [4]
    );
}

#[test]
fn fits_shrinks_and_keeps_actual_size_pages() {
    let cell = (0.0, 0.0, A4.0, A4.1);
    let fit = place(
        (200.0, 530.0),
        cell,
        PrintOptions {
            scaling: Scale::Fit,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(fit.rotation, 0);
    close(fit.rect.3, 842.0);
    close(fit.rect.0, (595.0 - fit.rect.2) / 2.0);
    close(fit.rect.1, 0.0);

    let shrink = place(
        (200.0, 530.0),
        cell,
        PrintOptions {
            scaling: Scale::Shrink,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(shrink.scale, 1.0);
    assert_eq!(shrink.rect, (197.5, 156.0, 200.0, 530.0));

    let actual = place(
        (200.0, 530.0),
        cell,
        PrintOptions {
            scaling: Scale::None,
            auto_center: false,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(actual.rect, (0.0, 0.0, 200.0, 530.0));
}

#[test]
fn rotates_pages_automatically_and_respects_manual_rotation() {
    let cell = (0.0, 0.0, A4.0, A4.1);
    let automatic = place((842.0, 595.0), cell, PrintOptions::default()).unwrap();
    assert_eq!(automatic.rotation, 90);
    let fixed = place(
        (842.0, 595.0),
        cell,
        PrintOptions {
            auto_rotate: false,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(fixed.rotation, 0);

    let manual = place(
        (200.0, 530.0),
        cell,
        PrintOptions {
            rotate: 90,
            scaling: Scale::None,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(manual.rotation, 90);
    assert_eq!((manual.rect.2, manual.rect.3), (530.0, 200.0));
    let negative = place(
        (200.0, 530.0),
        cell,
        PrintOptions {
            rotate: -90,
            scaling: Scale::None,
            auto_rotate: false,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(negative.rotation, 270);
}

#[test]
fn lays_out_n_up_pages_and_fits_each_page_to_its_cell() {
    let pages = [0, 1, 2, 3, 4, 5];
    let options = PrintOptions {
        per_sheet: 4,
        ..PrintOptions::default()
    };
    let sheets = layout(&[A4; 6], &pages, (0.0, 0.0, A4.0, A4.1), options).unwrap();
    assert_eq!(
        sheets
            .iter()
            .map(|sheet| sheet.placements.len())
            .collect::<Vec<_>>(),
        [4, 2]
    );
    assert_eq!(sheets[0].placements[0].rect.0, 0.0);
    assert!(sheets[0].placements[1].rect.0 > 290.0);
    assert!(sheets[0].placements[2].rect.1 > 400.0);
    assert!(
        sheets[0]
            .placements
            .iter()
            .all(|placement| placement.rect.2 <= 297.6)
    );

    let no_upscale = layout(
        &[(600.0, 900.0)],
        &[0],
        (0.0, 0.0, A4.0, A4.1),
        PrintOptions {
            per_sheet: 4,
            scaling: Scale::None,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert!(no_upscale[0].placements[0].rect.3 <= 421.0 + 1e-6);
}

#[test]
fn positions_pages_within_printable_area_and_centres_when_requested() {
    let cell = (10.0, 20.0, 500.0, 800.0);
    let options = PrintOptions {
        scaling: Scale::None,
        auto_center: false,
        auto_rotate: false,
        position: Some((100.0, 200.0)),
        ..PrintOptions::default()
    };
    assert_eq!(
        place((200.0, 300.0), cell, options).unwrap().rect,
        (100.0, 200.0, 200.0, 300.0)
    );
    let clamped = place(
        (200.0, 300.0),
        cell,
        PrintOptions {
            position: Some((450.0, -50.0)),
            ..options
        },
    )
    .unwrap();
    assert_eq!((clamped.rect.0, clamped.rect.1), (310.0, 20.0));
    let centered = place(
        (200.0, 300.0),
        cell,
        PrintOptions {
            auto_center: true,
            position: Some((450.0, -50.0)),
            ..options
        },
    )
    .unwrap();
    assert_eq!((centered.rect.0, centered.rect.1), (160.0, 270.0));
}

#[test]
fn n_up_overrides_scaling_and_zoom_uses_the_requested_fraction() {
    let n_up = place(
        (600.0, 900.0),
        (0.0, 0.0, A4.0, A4.1),
        PrintOptions {
            per_sheet: 4,
            scaling: Scale::None,
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert!(n_up.scale < 1.0);
    let zoom = place(
        (200.0, 400.0),
        (0.0, 0.0, A4.0, A4.1),
        PrintOptions {
            scaling: Scale::Zoom(0.5),
            ..PrintOptions::default()
        },
    )
    .unwrap();
    assert_eq!(zoom.scale, 0.5);
    assert_eq!(zoom.rect.2, 100.0);
}

#[test]
fn applies_collated_and_uncollated_copies() {
    let sheets = vec![Sheet { placements: vec![] }, Sheet { placements: vec![] }];
    let collated = with_copies(
        &sheets,
        PrintOptions {
            copies: 2,
            collate: true,
            ..PrintOptions::default()
        },
    );
    assert_eq!(collated.len(), 4);
    assert_eq!(
        collated
            .iter()
            .map(|sheet| sheet.placements.len())
            .collect::<Vec<_>>(),
        [0, 0, 0, 0]
    );
    let uncollated = with_copies(
        &sheets,
        PrintOptions {
            copies: 2,
            collate: false,
            ..PrintOptions::default()
        },
    );
    assert_eq!(uncollated.len(), 4);
    assert_eq!(
        with_copies(
            &sheets,
            PrintOptions {
                copies: 0,
                ..PrintOptions::default()
            }
        )
        .len(),
        2
    );
}

#[test]
fn calculates_render_scale_from_dpi() {
    let placement = pdftouch_print::Placement {
        page: 0,
        rect: (0.0, 0.0, 100.0, 200.0),
        rotation: 0,
        scale: 0.5,
    };
    close(render_scale(placement, 600.0, 0), 0.5 * 300.0 / 72.0);
    close(render_scale(placement, 600.0, 150), 0.5 * 150.0 / 72.0);
    close(render_scale(placement, 600.0, 1200), 0.5 * 1200.0 / 72.0);
    close(
        render_scale(
            pdftouch_print::Placement {
                scale: 0.0,
                ..placement
            },
            72.0,
            0,
        ),
        1e-3,
    );
}

#[test]
fn rejects_invalid_page_layout_inputs_without_panicking() {
    assert_eq!(
        layout(&[A4], &[1], (0.0, 0.0, A4.0, A4.1), PrintOptions::default()),
        Err(LayoutError::PageOutOfBounds {
            page: 1,
            page_count: 1
        })
    );
    assert_eq!(
        place(
            (0.0, 200.0),
            (0.0, 0.0, A4.0, A4.1),
            PrintOptions::default()
        ),
        Err(LayoutError::ZeroPageDimension)
    );
}

#[test]
fn prints_millimetres_with_the_python_precision() {
    assert_eq!(fmt_mm(0.0), "0.0");
    assert_eq!(fmt_mm(72.0), "25.4");
    assert_eq!(fmt_mm(595.28), "210");
    assert_eq!(fmt_mm(841.89), "297");
    // just under 100 mm: the one-decimal form still rounds up to 100.0
    assert_eq!(fmt_mm(283.46), "100.0");
    assert_eq!(fmt_mm(282.0), "99.5");
}
