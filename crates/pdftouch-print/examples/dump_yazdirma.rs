//! Dump print-layout arithmetic for `tools/karsilastir_yazdirma.py`.
//!
//! Usage: `cargo run -p pdftouch-print --example dump_yazdirma < cases.txt`
//!
//! Input lines (numbers that are floats are raw `f64` bits in hex):
//! - `MM <bits>` -> `MM <fmt_mm result>`
//! - `CASE <count> <current> <ALL|CURRENT|RANGE> <first> <last> <ALL|ODD|EVEN> <reverse>
//!   <copies> <collate> <FIT|NONE|SHRINK|Z:bits> <per_sheet> <rotate> <auto_rotate>
//!   <auto_center> <-|xbits,ybits> <dpi> <device dpi bits> <x,y,w,h bits> <w:h bits;...>`
//!   (one line; flags are 0/1) -> `SEL <pages>`, then `ERR` or one `SHEET <n>` line per sheet
//!   after copies, each followed by `PL <page> <x> <y> <w> <h> <rotation> <scale> <render>`.

#![allow(clippy::print_stdout)]

use std::io::{self, BufRead};

use pdftouch_print::{
    PrintOptions, RangeMode, Scale, Subset, fmt_mm, layout, render_scale, select_pages, with_copies,
};

fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn float(text: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(text, 16).expect("float bits are hex"))
}

fn floats(text: &str, separator: char) -> Vec<f64> {
    text.split(separator).map(float).collect()
}

fn flag(text: &str) -> bool {
    text == "1"
}

fn case(fields: &[&str]) {
    let number = |index: usize| fields[index].parse::<i64>().expect("integer field");
    let count = number(0) as usize;
    let current = number(1) as usize;
    let options = PrintOptions {
        range_mode: match fields[2] {
            "CURRENT" => RangeMode::Current,
            "RANGE" => RangeMode::Range,
            _ => RangeMode::All,
        },
        first: number(3) as usize,
        last: number(4) as usize,
        subset: match fields[5] {
            "ODD" => Subset::Odd,
            "EVEN" => Subset::Even,
            _ => Subset::All,
        },
        reverse: flag(fields[6]),
        copies: number(7) as i32,
        collate: flag(fields[8]),
        scaling: match fields[9] {
            "NONE" => Scale::None,
            "SHRINK" => Scale::Shrink,
            "FIT" => Scale::Fit,
            zoom => Scale::Zoom(float(zoom.trim_start_matches("Z:"))),
        },
        per_sheet: number(10) as usize,
        rotate: number(11) as i32,
        auto_rotate: flag(fields[12]),
        auto_center: flag(fields[13]),
        position: match fields[14] {
            "-" => None,
            pair => {
                let xy = floats(pair, ',');
                Some((xy[0], xy[1]))
            }
        },
        annotations: true,
        dpi: number(15) as i32,
    };
    let device_dpi = float(fields[16]);
    let area = floats(fields[17], ',');
    let sizes: Vec<(f64, f64)> = fields[18]
        .split(';')
        .map(|pair| {
            let wh = floats(pair, ':');
            (wh[0], wh[1])
        })
        .collect();

    let pages = select_pages(count, current, options);
    let list: Vec<String> = pages.iter().map(usize::to_string).collect();
    println!("SEL {}", list.join(","));
    match layout(
        &sizes,
        &pages,
        (area[0], area[1], area[2], area[3]),
        options,
    ) {
        Err(_) => println!("ERR"),
        Ok(sheets) => {
            for (index, sheet) in with_copies(&sheets, options).iter().enumerate() {
                println!("SHEET {index}");
                for placement in &sheet.placements {
                    let (x, y, w, h) = placement.rect;
                    println!(
                        "PL {} {} {} {} {} {} {} {}",
                        placement.page,
                        f(x),
                        f(y),
                        f(w),
                        f(h),
                        placement.rotation,
                        f(placement.scale),
                        f(render_scale(*placement, device_dpi, options.dpi)),
                    );
                }
            }
        }
    }
}

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.expect("stdin is readable");
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.first() {
            Some(&"MM") => println!("MM {}", fmt_mm(float(fields[1]))),
            Some(&"CASE") => case(&fields[1..]),
            _ => {}
        }
    }
}
