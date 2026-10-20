//! A JPEG header, and how an image stored turned is drawn upright.
//!
//! The JPEG files here are made in the test: only their headers matter, nothing decodes
//! the pixels.

use pdftouch_core::imagefile::{ImageError, MAX_SIDE, Orientation, oriented, parse_jpeg};
use pdftouch_core::insert::{Placement, Point};

// ------------------------------------------------------------------------ making files

fn segment(code: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, code];
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
    out
}

/// A frame header: 8 bits, `height`, `width`, `components`.
fn frame(code: u8, width: u16, height: u16, components: u8) -> Vec<u8> {
    let mut body = vec![8];
    body.extend_from_slice(&height.to_be_bytes());
    body.extend_from_slice(&width.to_be_bytes());
    body.push(components);
    for id in 0..components {
        body.extend_from_slice(&[id + 1, 0x11, 0]);
    }
    segment(code, &body)
}

fn jfif(units: u8, x: u16, y: u16) -> Vec<u8> {
    let mut body = b"JFIF\0\x01\x01".to_vec();
    body.push(units);
    body.extend_from_slice(&x.to_be_bytes());
    body.extend_from_slice(&y.to_be_bytes());
    body.extend_from_slice(&[0, 0]);
    segment(0xE0, &body)
}

/// An EXIF block with an orientation, and a resolution when given (x, y dots per unit, unit).
fn exif(little: bool, orientation: Option<u16>, resolution: Option<(u32, u32, u16)>) -> Vec<u8> {
    let u16b = |v: u16| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let u32b = |v: u32| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| {
        let mut out = [0u8; 12];
        out[0..2].copy_from_slice(&u16b(tag));
        out[2..4].copy_from_slice(&u16b(kind));
        out[4..8].copy_from_slice(&u32b(count));
        out[8..12].copy_from_slice(&value);
        out
    };
    let short = |v: u16| {
        let mut out = [0u8; 4];
        out[0..2].copy_from_slice(&u16b(v));
        out
    };
    let mut entries: Vec<[u8; 12]> = Vec::new();
    if let Some(value) = orientation {
        entries.push(entry(0x0112, 3, 1, short(value)));
    }
    let directory_size = 2 + 12 * 4 + 4; // room for four entries and the end marker
    let mut rationals = Vec::new();
    if let Some((x, y, unit)) = resolution {
        let base = 8 + directory_size;
        entries.push(entry(0x011A, 5, 1, u32b(base as u32)));
        entries.push(entry(0x011B, 5, 1, u32b(base as u32 + 8)));
        entries.push(entry(0x0128, 3, 1, short(unit)));
        for value in [x, 1, y, 1] {
            rationals.extend_from_slice(&u32b(value));
        }
    }
    let mut tiff = if little {
        b"II".to_vec()
    } else {
        b"MM".to_vec()
    };
    tiff.extend_from_slice(&u16b(42));
    tiff.extend_from_slice(&u32b(8));
    tiff.extend_from_slice(&u16b(entries.len() as u16));
    for entry in &entries {
        tiff.extend_from_slice(entry);
    }
    tiff.resize(8 + directory_size, 0);
    tiff.extend_from_slice(&rationals);
    let mut body = b"Exif\0\0".to_vec();
    body.extend_from_slice(&tiff);
    segment(0xE1, &body)
}

fn jpeg(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    for part in parts {
        out.extend_from_slice(part);
    }
    out.extend_from_slice(&segment(0xDA, &[1, 1, 0, 0, 63, 0]));
    out.extend_from_slice(&[0x12, 0x34, 0xFF, 0xD9]);
    out
}

// ---------------------------------------------------------------------------- the header

#[test]
fn the_size_and_the_colour_components_are_read() {
    let info = parse_jpeg(&jpeg(&[frame(0xC0, 640, 480, 3)])).expect("a JPEG");
    assert_eq!((info.width, info.height), (640, 480));
    assert_eq!((info.components, info.precision), (3, 8));
    assert!(!info.progressive);
    assert_eq!(info.dpi, None);
    assert_eq!(info.orientation, Orientation::Normal);

    let grey = parse_jpeg(&jpeg(&[frame(0xC2, 10, 20, 1)])).expect("a JPEG");
    assert_eq!(grey.components, 1);
    assert!(grey.progressive);
    let cmyk = parse_jpeg(&jpeg(&[frame(0xC0, 10, 20, 4)])).expect("a JPEG");
    assert_eq!(
        cmyk.components, 4,
        "the caller decides what to do with CMYK"
    );
}

#[test]
fn the_resolution_comes_from_jfif_in_inches_or_centimetres() {
    let inches = parse_jpeg(&jpeg(&[jfif(1, 300, 150), frame(0xC0, 1, 1, 3)])).expect("a JPEG");
    assert_eq!(inches.dpi, Some((300.0, 150.0)));
    let metric = parse_jpeg(&jpeg(&[jfif(2, 100, 100), frame(0xC0, 1, 1, 3)])).expect("a JPEG");
    let (x, y) = metric.dpi.expect("a resolution");
    assert!((x - 254.0).abs() < 1e-9 && (y - 254.0).abs() < 1e-9);
    let shape = parse_jpeg(&jpeg(&[jfif(0, 1, 1), frame(0xC0, 1, 1, 3)])).expect("a JPEG");
    assert_eq!(shape.dpi, None, "units 0 only give the shape of a pixel");
}

#[test]
fn exif_gives_the_orientation_and_a_resolution_in_either_byte_order() {
    for little in [true, false] {
        let info = parse_jpeg(&jpeg(&[
            exif(little, Some(6), Some((72, 96, 2))),
            frame(0xC0, 4, 3, 3),
        ]))
        .expect("a JPEG");
        assert_eq!(
            info.orientation,
            Orientation::Rotate90Cw,
            "little: {little}"
        );
        assert_eq!(info.dpi, Some((72.0, 96.0)), "little: {little}");
    }
    let metric = parse_jpeg(&jpeg(&[
        exif(true, None, Some((100, 100, 3))),
        frame(0xC0, 4, 3, 3),
    ]))
    .expect("a JPEG");
    let (x, _) = metric.dpi.expect("a resolution");
    assert!((x - 254.0).abs() < 1e-9);
    let jfif_wins = parse_jpeg(&jpeg(&[
        jfif(1, 200, 200),
        exif(true, Some(3), Some((72, 72, 2))),
        frame(0xC0, 4, 3, 3),
    ]))
    .expect("a JPEG");
    assert_eq!(jfif_wins.dpi, Some((200.0, 200.0)));
    assert_eq!(jfif_wins.orientation, Orientation::Rotate180);
}

#[test]
fn an_orientation_out_of_range_is_taken_as_stored() {
    for value in [0, 9, 99, 65535] {
        let info = parse_jpeg(&jpeg(&[
            exif(true, Some(value), None),
            frame(0xC0, 4, 3, 3),
        ]))
        .expect("a JPEG");
        assert_eq!(info.orientation, Orientation::Normal, "{value}");
    }
}

#[test]
fn things_that_are_not_usable_are_refused_with_a_reason() {
    assert_eq!(
        parse_jpeg(b"\x89PNG\r\n"),
        Err(ImageError::NotThisFormat("a JPEG file"))
    );
    assert!(matches!(parse_jpeg(b""), Err(ImageError::NotThisFormat(_))));
    assert!(matches!(
        parse_jpeg(&jpeg(&[frame(0xC3, 4, 3, 3)])),
        Err(ImageError::Unsupported(_))
    ));
    assert!(
        matches!(parse_jpeg(&jpeg(&[])), Err(ImageError::Damaged(_))),
        "no frame"
    );
    assert!(matches!(
        parse_jpeg(&jpeg(&[frame(0xC0, 0, 5, 3)])),
        Err(ImageError::Damaged(_))
    ));
    assert_eq!(
        parse_jpeg(&jpeg(&[frame(0xC0, (MAX_SIDE + 1) as u16, 5, 3)])),
        Err(ImageError::TooLarge)
    );
}

#[test]
fn every_cut_and_every_flipped_byte_is_an_error_or_a_jpeg_never_a_panic() {
    let whole = jpeg(&[
        jfif(1, 72, 72),
        exif(true, Some(6), Some((72, 72, 2))),
        frame(0xC0, 9, 7, 3),
    ]);
    for cut in 0..whole.len() {
        let _ = parse_jpeg(&whole[..cut]);
    }
    for at in 0..whole.len() {
        for flip in [0x00, 0xFF, 0x80] {
            let mut damaged = whole.clone();
            damaged[at] ^= flip;
            let _ = parse_jpeg(&damaged);
        }
    }
}

// ------------------------------------------------------------------------- orientation

/// Where a pixel of the stored picture lands when the picture is turned upright, in
/// continuous coordinates with the origin at the top left and y down (the EXIF table).
fn upright(orientation: Orientation, w: f64, h: f64, x: f64, y: f64) -> (f64, f64) {
    match orientation {
        Orientation::Normal => (x, y),
        Orientation::MirrorH => (w - x, y),
        Orientation::Rotate180 => (w - x, h - y),
        Orientation::MirrorV => (x, h - y),
        Orientation::Transpose => (y, x),
        Orientation::Rotate90Cw => (h - y, x),
        Orientation::Transverse => (h - y, w - x),
        Orientation::Rotate90Ccw => (y, w - x),
    }
}

#[test]
fn the_placement_draws_every_corner_where_the_exif_table_puts_it() {
    let all = [
        Orientation::Normal,
        Orientation::MirrorH,
        Orientation::Rotate180,
        Orientation::MirrorV,
        Orientation::Transpose,
        Orientation::Rotate90Cw,
        Orientation::Transverse,
        Orientation::Rotate90Ccw,
    ];
    // the picture is seen 100 wide and 50 high, its bottom-left corner at (10, 20)
    let (seen_w, seen_h) = (100.0, 50.0);
    let seen = Placement::at(Point::new(10.0, 20.0));
    for orientation in all {
        let (placement, stored_w, stored_h) = oriented(&seen, orientation, seen_w, seen_h);
        let swapped = orientation.swaps_sides();
        assert_eq!(
            (stored_w, stored_h),
            if swapped {
                (seen_h, seen_w)
            } else {
                (seen_w, seen_h)
            },
            "{orientation:?}"
        );
        for (u, v_up) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.25)] {
            // a point of the stored picture, from its top left corner
            let (sx, sy) = (u * stored_w, (1.0 - v_up) * stored_h);
            // where the placement draws it, in page space
            let along_x = stored_w * u;
            let along_y = stored_h * v_up;
            let page = Point::new(
                placement.origin.x + placement.right.x * along_x + placement.up.x * along_y,
                placement.origin.y + placement.right.y * along_x + placement.up.y * along_y,
            );
            let seen_x = page.x - 10.0;
            let seen_y_down = seen_h - (page.y - 20.0);
            let (want_x, want_y) = upright(orientation, stored_w, stored_h, sx, sy);
            assert!(
                (seen_x - want_x).abs() < 1e-9 && (seen_y_down - want_y).abs() < 1e-9,
                "{orientation:?} at ({u}, {v_up}): drawn ({seen_x}, {seen_y_down}), wanted ({want_x}, {want_y})"
            );
        }
    }
}

#[test]
fn a_rotated_page_turns_the_placement_with_it() {
    // on a page shown turned a quarter, "right" and "up" are other page directions
    let seen = Placement {
        origin: Point::new(0.0, 0.0),
        right: Point::new(0.0, 1.0),
        up: Point::new(-1.0, 0.0),
    };
    let (placement, w, h) = oriented(&seen, Orientation::Normal, 30.0, 20.0);
    assert_eq!((w, h), (30.0, 20.0));
    assert_eq!(placement, seen);
    let (placement, _, _) = oriented(&seen, Orientation::MirrorH, 30.0, 20.0);
    assert_eq!(placement.right, Point::new(0.0, -1.0));
    assert_eq!(placement.origin, Point::new(0.0, 30.0));
}
