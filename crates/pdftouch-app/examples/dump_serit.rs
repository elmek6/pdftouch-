//! Dump continuous scrolling's arithmetic (`strip.rs`) and the thumbnail fit (`thumbs::fit`)
//! for `tools/karsilastir_serit.py`.
//!
//! Usage: `cargo run --release -p pdftouch-app --example dump_serit < cases.txt`
//!
//! Floats go in and out as raw `f64` bits in hex. A strip is `<gap> <h1,h2,...>` (or `-` for
//! no pages). Input lines and their output:
//!
//! - `VIS <strip> <scroll> <view>` -> `VIS <page:height,...>` (`visible`)
//! - `MOST <strip> <scroll> <view>` -> `MOST <page>|NONE` (`most_visible`)
//! - `KEEP <strip> <scroll> <view>` -> `KEEP <pages>` (`keep`)
//! - `PLACE <strip> <scroll>` -> `PLACE <page> <fraction>|NONE` (`place`)
//! - `SCROLL <strip> <page> <fraction> <view>` -> `SCROLL <offset>` (`scroll_for`)
//! - `FIT <width> <height>` -> `FIT <width px> <height px> <scale>` (`thumbs::fit`)

#![allow(clippy::print_stdout)]

use std::io::{self, BufRead};

use pdftouch_app::strip::{Place, Strip};
use pdftouch_app::thumbs::fit;

fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn float(text: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(text, 16).expect("float bits are hex"))
}

fn strip(gap: &str, heights: &str) -> Strip {
    let heights: Vec<f64> = match heights {
        "-" => Vec::new(),
        list => list.split(',').map(float).collect(),
    };
    Strip::new(&heights, float(gap))
}

fn joined(parts: Vec<String>) -> String {
    if parts.is_empty() {
        "-".to_owned()
    } else {
        parts.join(",")
    }
}

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.expect("stdin is readable");
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first().copied() {
            Some("VIS") => {
                let seen = strip(w[1], w[2]).visible(float(w[3]), float(w[4]));
                let parts = seen
                    .iter()
                    .map(|v| format!("{}:{}", v.page, f(v.height)))
                    .collect();
                println!("VIS {}", joined(parts));
            }
            Some("MOST") => match strip(w[1], w[2]).most_visible(float(w[3]), float(w[4])) {
                Some(page) => println!("MOST {page}"),
                None => println!("MOST NONE"),
            },
            Some("KEEP") => {
                let kept = strip(w[1], w[2]).keep(float(w[3]), float(w[4]));
                println!("KEEP {}", joined(kept.map(|p| p.to_string()).collect()));
            }
            Some("PLACE") => match strip(w[1], w[2]).place(float(w[3])) {
                Some(place) => println!("PLACE {} {}", place.page, f(place.fraction)),
                None => println!("PLACE NONE"),
            },
            Some("SCROLL") => {
                let place = Place {
                    page: w[3].parse().expect("page index"),
                    fraction: float(w[4]),
                };
                println!(
                    "SCROLL {}",
                    f(strip(w[1], w[2]).scroll_for(place, float(w[5])))
                );
            }
            Some("FIT") => {
                let thumb = fit(float(w[1]), float(w[2]));
                println!("FIT {} {} {}", thumb.width, thumb.height, f(thumb.scale));
            }
            _ => {}
        }
    }
}
