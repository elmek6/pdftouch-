//! Dump what a search pattern finds in a text, for comparison against the Python
//! implementation's `core/search.py > compile_pattern` during the migration.
//!
//! Usage: `cargo run -p pdftouch-pdfium --example dump_arama -- <directory>`
//!
//! The directory is built by `tools/karsilastir_arama.py`: `cases.txt` holds one case per
//! line, `<regex><match case><whole words>\t<query hex>\t<text hex>` (each flag `0`/`1`,
//! the strings UTF-8). Printed per case: `ERROR` when the pattern does not parse, else the
//! non-empty matches as char ranges (`start-end`), the way Python's `finditer` counts.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::PathBuf};

use pdftouch_pdfium::{FindOptions, FindPattern};

/// More than any case has, so the limit never cuts a list short.
const LIMIT: usize = 100_000;

fn unhex(text: &str) -> Option<String> {
    let bytes = (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_arama <directory>");
        std::process::exit(2);
    };
    let Ok(cases) = fs::read_to_string(folder.join("cases.txt")) else {
        eprintln!("no cases.txt in {}", folder.display());
        std::process::exit(2);
    };
    for (number, line) in cases.lines().enumerate() {
        let mut parts = line.split('\t');
        let (Some(flags), Some(query), Some(text)) = (
            parts.next(),
            parts.next().and_then(unhex),
            parts.next().and_then(unhex),
        ) else {
            println!("{number}: BAD CASE");
            continue;
        };
        let flag = |at: usize| flags.get(at..=at) == Some("1");
        let options = FindOptions {
            regex: flag(0),
            match_case: flag(1),
            whole_word: flag(2),
        };
        let Ok(pattern) = FindPattern::new(&query, options) else {
            println!("{number}: ERROR");
            continue;
        };
        // byte offsets -> char offsets, as Python counts
        let chars = |byte: usize| text.get(..byte).map_or(0, |head| head.chars().count());
        let found: Vec<String> = pattern
            .matches(&text, LIMIT)
            .into_iter()
            .map(|hit| format!("{}-{}", chars(hit.start), chars(hit.end)))
            .collect();
        println!("{number}: {}", found.join(" "));
    }
}
