//! Text recognition: the checks that need no engine, and one real read of a picture drawn
//! here from a 5 x 7 dot-matrix alphabet. The real read is skipped (and says so) where the
//! machine has no OCR language, like the PDFium tests do without the DLL.

use pdftouch_ocr::plan::place;
use pdftouch_ocr::{MAX_DIMENSION, OcrError, OcrLine, OcrWord, PixelFormat, Rect, recognize};

const GLYPHS: &[(char, [&str; 7])] = &[
    (
        'H',
        [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'L',
        [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
    ),
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'W',
        [
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'D',
        [
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
        ],
    ),
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
];

/// Black letters on white, each dot `scale` pixels square, with a margin. RGB.
fn draw(text: &str, scale: usize) -> (Vec<u8>, usize, usize) {
    let margin = 3 * scale;
    let width = margin * 2 + text.chars().count() * 6 * scale;
    let height = margin * 2 + 7 * scale;
    let mut rgb = vec![255u8; width * height * 3];
    for (at, letter) in text.chars().enumerate() {
        let Some((_, rows)) = GLYPHS.iter().find(|(c, _)| *c == letter) else {
            continue;
        };
        for (row, line) in rows.iter().enumerate() {
            for (col, dot) in line.chars().enumerate() {
                if dot != '#' {
                    continue;
                }
                for y in 0..scale {
                    for x in 0..scale {
                        let px = margin + (at * 6 + col) * scale + x;
                        let py = margin + row * scale + y;
                        let i = (py * width + px) * 3;
                        rgb[i..i + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
        }
    }
    (rgb, width, height)
}

#[test]
fn a_picture_with_no_pixels_or_the_wrong_byte_count_is_an_error() {
    assert!(matches!(
        recognize(&[], 0, 0, PixelFormat::Rgb),
        Err(OcrError::BadPicture(_))
    ));
    assert!(matches!(
        recognize(&[0; 10], 4, 4, PixelFormat::Rgba),
        Err(OcrError::BadPicture(_))
    ));
    assert!(matches!(
        recognize(&[], usize::MAX, usize::MAX, PixelFormat::Rgb),
        Err(OcrError::TooLarge { .. })
    ));
}

#[test]
fn a_picture_over_the_limit_is_refused_before_the_engine() {
    let side = MAX_DIMENSION + 1;
    assert!(matches!(
        recognize(&[], side, 1, PixelFormat::Rgb),
        Err(OcrError::TooLarge {
            limit: MAX_DIMENSION,
            ..
        })
    ));
}

#[test]
fn a_blank_picture_reads_no_text_or_says_why_not() {
    let rgb = vec![255u8; 64 * 64 * 3];
    match recognize(&rgb, 64, 64, PixelFormat::Rgb) {
        Ok(lines) => assert!(lines.is_empty(), "{lines:?}"),
        Err(OcrError::NoLanguage | OcrError::Unsupported | OcrError::Engine(_)) => {}
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn drawn_capitals_are_read() {
    let (rgb, width, height) = draw("HELLO HERO", 8);
    match recognize(&rgb, width, height, PixelFormat::Rgb) {
        Ok(lines) => {
            let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
            eprintln!("OCR read: {text:?}");
            let all = text.join(" ").to_uppercase();
            assert!(all.contains("HELLO"), "read {all:?}");
            assert!(all.contains("HERO"), "read {all:?}");
            let line = &lines[0];
            assert!(line.rect.width > 0.0 && line.rect.height > 0.0);
            assert!(!line.words.is_empty());
        }
        Err(error @ (OcrError::NoLanguage | OcrError::Unsupported | OcrError::Engine(_))) => {
            eprintln!("skipped: {error}");
        }
        Err(other) => panic!("{other}"),
    }
}

fn line(text: &str, rect: Rect) -> OcrLine {
    OcrLine {
        text: text.to_owned(),
        words: vec![OcrWord {
            text: text.to_owned(),
            rect,
        }],
        rect,
    }
}

#[test]
fn a_line_goes_where_its_pixels_are() {
    // a 100 x 50 pixel picture, 200 x 100 pt at (10, 20), unrotated
    let matrix = [200.0, 0.0, 0.0, 100.0, 10.0, 20.0];
    let rect = Rect {
        x: 10.0,
        y: 5.0,
        width: 50.0,
        height: 10.0,
    };
    let placed = place(&[line("Hi", rect)], 100, 50, matrix);
    assert_eq!(placed.len(), 1);
    let one = &placed[0];
    // box 10 px tall = 20 pt, size 0.8 of it
    assert!((one.size - 16.0).abs() < 1e-9);
    // left edge: 10 px of 100 = 30 pt; bottom edge 15 px of 50 from the top = 90 pt, up by the descender
    assert!((one.origin.0 - 30.0).abs() < 1e-9);
    assert!((one.origin.1 - 93.2).abs() < 1e-9);
    assert_eq!(one.right, (1.0, 0.0));
    assert_eq!(one.up, (0.0, 1.0));
}

#[test]
fn a_broken_matrix_places_nothing() {
    let rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 5.0,
        height: 5.0,
    };
    let lines = [line("x", rect)];
    assert!(place(&lines, 10, 10, [f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]).is_empty());
    assert!(place(&lines, 10, 10, [0.0; 6]).is_empty());
    assert!(place(&lines, 0, 10, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]).is_empty());
}
