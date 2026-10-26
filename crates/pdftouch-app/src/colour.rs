//! Reading the colour an object is painted in, from the instruction that set it.
//!
//! Nothing here knows the window library. The instruction is what the interpreter kept: `1 0 0 rg`,
//! `0.5 g`, `0 0 0 1 k`, or a `sc`/`scn` with one, three or four numbers. Anything else —
//! a pattern, a separation colour — has no RGB value this program can show, so it is `None`.

use pdftouch_core::editor::Rgb;

/// The RGB (0..1) of a colour instruction, or `None` when it is not a plain device colour.
pub fn parse_color(raw: &[u8]) -> Option<Rgb> {
    let text = std::str::from_utf8(raw).ok()?;
    let parts: Vec<&str> = text.split_ascii_whitespace().collect();
    let (op, rest) = parts.split_last()?;
    let mut numbers: Vec<f64> = Vec::new();
    for part in rest.iter().rev() {
        match part.parse::<f64>() {
            Ok(value) if value.is_finite() => numbers.push(value),
            _ => break,
        }
    }
    numbers.reverse();
    let generic = matches!(*op, "sc" | "scn" | "SC" | "SCN");
    match (*op, numbers.as_slice()) {
        ("g" | "G", [gray, ..]) => Some(Rgb::new(*gray, *gray, *gray)),
        ("sc" | "scn" | "SC" | "SCN", [gray]) if generic => Some(Rgb::new(*gray, *gray, *gray)),
        ("rg" | "RG", [r, g, b, ..]) => Some(Rgb::new(*r, *g, *b)),
        ("sc" | "scn" | "SC" | "SCN", [r, g, b]) if generic => Some(Rgb::new(*r, *g, *b)),
        ("k" | "K", [c, m, y, k, ..]) => Some(from_cmyk(*c, *m, *y, *k)),
        ("sc" | "scn" | "SC" | "SCN", [c, m, y, k]) if generic => Some(from_cmyk(*c, *m, *y, *k)),
        _ => None,
    }
}

/// The plain conversion the Python original uses, with no colour profile.
fn from_cmyk(c: f64, m: f64, y: f64, k: f64) -> Rgb {
    Rgb::new(
        (1.0 - c) * (1.0 - k),
        (1.0 - m) * (1.0 - k),
        (1.0 - y) * (1.0 - k),
    )
}

/// A colour as the 8-bit numbers a person reads: `R:255  G:0  B:0`.
pub fn describe(color: Rgb) -> String {
    let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "R:{}  G:{}  B:{}",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    )
}
