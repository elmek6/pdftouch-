//! Dump page-range parsing and metadata enums for comparison with Python.
//!
//! Usage: `cargo run --example dump_sayfa_araligi`
//!
//! Input lines are `CASE <page-count> X<utf8-hex>`. Text and labels are hex encoded,
//! and dimensions are printed as raw float bits for exact comparisons.

#![allow(clippy::print_stdout)]

use std::io::{self, BufRead};

use pdftouch_core::pagerange::{Anchor, InfoField, PageSize, parse_page_range};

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
                .expect("case text must be hex")
        })
        .collect()
}

fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn main() {
    for size in [
        PageSize::A3,
        PageSize::A4,
        PageSize::A5,
        PageSize::B5,
        PageSize::Letter,
        PageSize::Legal,
    ] {
        let (width, height) = size.size();
        let name = match size {
            PageSize::A3 => "A3",
            PageSize::A4 => "A4",
            PageSize::A5 => "A5",
            PageSize::B5 => "B5",
            PageSize::Letter => "LETTER",
            PageSize::Legal => "LEGAL",
        };
        println!(
            "SIZE {name} {} {} {}",
            f(width),
            f(height),
            hex(size.label().as_bytes())
        );
    }

    for anchor in [Anchor::TopLeft, Anchor::Center, Anchor::BottomLeft] {
        let name = match anchor {
            Anchor::TopLeft => "TOP_LEFT",
            Anchor::Center => "CENTER",
            Anchor::BottomLeft => "BOTTOM_LEFT",
        };
        println!("ANCHOR {name}");
    }

    for field in InfoField::ALL {
        println!(
            "INFO {} {} {}",
            field.label().to_uppercase(),
            hex(field.label().as_bytes()),
            hex(field.pdf_key().as_bytes())
        );
    }

    for (index, line) in io::stdin().lock().lines().enumerate() {
        let line = line.expect("case input must be readable");
        let mut fields = line.split_ascii_whitespace();
        assert_eq!(fields.next(), Some("CASE"), "unknown case input");
        let page_count = fields
            .next()
            .expect("case input must include a page count")
            .parse::<usize>()
            .expect("page count must be an integer");
        let encoded = fields
            .next()
            .expect("case input must include text hex")
            .strip_prefix('X')
            .expect("case text must use the hex marker");
        assert!(fields.next().is_none(), "unexpected case input");
        let text = String::from_utf8(unhex(encoded)).expect("case text must be UTF-8");

        match parse_page_range(&text, page_count) {
            Ok(pages) => println!(
                "RANGE {index} OK {}",
                pages
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Err(_) => println!("RANGE {index} ERR"),
        }
    }
}
