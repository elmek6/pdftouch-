//! Dump the font that every case file in a directory describes, for comparison against
//! the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_fonts -- <directory>`
//!
//! A case file is three lines of hex, `FONT`, `DESC` and `CMAP`: the font dictionary in
//! PDF syntax, the descendant dictionary of a Type0 font, and the bytes of the
//! `/ToUnicode` stream. The Python side builds the same three out of the same hex, so
//! both loaders see the same font. Floats are printed as their raw bits and text as the
//! hex of its UTF-8, so the comparison is exact and no document content is ever readable
//! (Invariant 7).

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

use pdftouch_core::fonts::{FontDict, FontInfo};
use pdftouch_core::lexer::{Dict, Lexer, Object, Token};

/// The byte strings every font is asked to decode.
const DECODE: [&str; 9] = [
    "",
    "41",
    "414220",
    "0041",
    "80819fa0ff",
    "00030004",
    "000300",
    "fffe",
    "202122",
];

/// The texts every font is asked to encode.
const ENCODE: [&str; 10] = ["", "A", "AB", "Ş", "ABÇ", "€", "fi", "😀", "ÿ", " "];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex is ASCII"), 16)
                .expect("the case file must be hex")
        })
        .collect()
}

/// A float as its raw bits, so the two languages compare exactly.
fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

/// A dictionary written as PDF syntax.
fn parse_dict(data: &[u8]) -> Dict {
    match Lexer::new(data).read_object() {
        Ok(Token::Object(Object::Dict(dict))) => dict,
        other => panic!("the case file must hold a dictionary, not {other:?}"),
    }
}

/// `code:value` pairs of a map, in code order.
fn map<T>(entries: &BTreeMap<u32, T>, value: impl Fn(&T) -> String) -> String {
    entries
        .iter()
        .map(|(code, item)| format!("{code}:{}", value(item)))
        .collect::<Vec<_>>()
        .join(",")
}

/// The lines one case produces.
fn dump(info: &FontInfo) -> Vec<String> {
    let mut out = vec![
        format!(
            "LOAD {} {} {} {} {} {} {} {} {}",
            hex(info.base_font.as_bytes()),
            u8::from(info.is_type0),
            u8::from(info.vertical),
            u8::from(info.embedded),
            u8::from(info.subset),
            u8::from(info.cmap_supported),
            u8::from(info.has_widths),
            info.code_bytes.bytes(),
            f(info.default_width),
        ),
        format!("WIDTHS {}", map(&info.widths, |width| f(*width))),
        format!(
            "TOUNI {}",
            map(&info.to_unicode, |text| hex(text.as_bytes()))
        ),
        format!(
            "SIMPLE {}",
            map(&info.simple_map, |text| hex(text.as_bytes()))
        ),
        format!("AVAIL {}", hex(info.available_chars().as_bytes())),
        format!("LABEL {}", hex(info.label().as_bytes())),
    ];
    for case in DECODE {
        let text = info.decode(&unhex(case));
        out.push(format!("DEC {case} {}", hex(text.as_bytes())));
    }
    for case in ENCODE {
        let line = match info.encode(case) {
            Ok(bytes) => format!("OK {}", hex(&bytes)),
            Err(missing) => format!("ERR {}", hex(missing.chars.as_bytes())),
        };
        out.push(format!("ENC {} {line}", hex(case.as_bytes())));
    }
    out
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_fonts <directory>");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("directory must be readable")
        .map(|entry| entry.expect("entry must be readable").path())
        .collect();
    paths.sort();

    for path in paths {
        println!(
            "# {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let case = fs::read_to_string(&path).expect("file must be readable");
        let mut font = FontDict::default();
        for line in case.lines() {
            match line.split_once(' ') {
                Some(("FONT", hex)) => font.entries = parse_dict(&unhex(hex)),
                Some(("DESC", hex)) => font.descendant = Some(parse_dict(&unhex(hex))),
                Some(("CMAP", hex)) => font.to_unicode = Some(unhex(hex)),
                _ => panic!("unknown case line {line:?}"),
            }
        }
        match FontInfo::load("F1", &font) {
            // the two sides name their reasons differently, so only the failure compares
            Err(_) => println!("LOAD ERR"),
            Ok(info) => {
                for line in dump(&info) {
                    println!("{line}");
                }
            }
        }
    }
}
