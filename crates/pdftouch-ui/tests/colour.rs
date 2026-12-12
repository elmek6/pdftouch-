//! Reading plain device colours from PDF instructions.

use pdftouch_core::editor::Rgb;
use pdftouch_ui::colour::{describe, parse_color};

#[test]
fn a_colour_instruction_is_read_the_way_the_python_original_reads_it() {
    let rgb = |text: &str| parse_color(text.as_bytes());
    assert_eq!(rgb("1 0 0 rg"), Some(Rgb::new(1.0, 0.0, 0.0)));
    assert_eq!(rgb("0.5 g"), Some(Rgb::new(0.5, 0.5, 0.5)));
    assert_eq!(rgb("0 1 0 RG"), Some(Rgb::new(0.0, 1.0, 0.0)));
    assert_eq!(rgb("0 0 0 1 k"), Some(Rgb::new(0.0, 0.0, 0.0)));
    assert_eq!(rgb("0 0 0 0 k"), Some(Rgb::new(1.0, 1.0, 1.0)));
    assert_eq!(rgb("0.2 sc"), Some(Rgb::new(0.2, 0.2, 0.2)));
    assert_eq!(rgb("1 0 0.5 scn"), Some(Rgb::new(1.0, 0.0, 0.5)));
    assert_eq!(rgb("/CS0 cs 1 0 0 sc"), Some(Rgb::new(1.0, 0.0, 0.0)));
    assert_eq!(rgb("/P1 scn"), None, "a pattern has no RGB");
    assert_eq!(rgb("1 2 scn"), None);
    assert_eq!(rgb(""), None);
    assert_eq!(parse_color(&[0xff, 0xfe]), None, "not even text");
    assert_eq!(describe(Rgb::new(1.0, 0.5, 2.0)), "R:255  G:128  B:255");
}
