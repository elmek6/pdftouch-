//! Write the one-page copies `PdfFile::single_page` makes, for `tools/karsilastir_tek_sayfa.py`.
//!
//! Usage: `cargo run -p pdftouch-pdf --example dump_tek_sayfa -- <directory>`
//!
//! Every `case-*.pdf` in the directory (built in code by the Python script; a `case-*.pw`
//! next to it holds the password) is opened, and for each of its pages the copy is written
//! to `rust-<case>-<page>.pdf`. One line per page goes to stdout:
//! `PAGE <case> <page> OK|NONE|ERR`. The Python side reads both sides' copies with pikepdf
//! and compares their structure, so nothing about the copy is printed here.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::PathBuf};

use pdftouch_pdf::{PdfFile, PdfWorkspace};

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_tek_sayfa <directory>");
        std::process::exit(2);
    };
    let mut cases: Vec<PathBuf> = fs::read_dir(&folder)
        .expect("directory is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with("case-") && name.ends_with(".pdf")
        })
        .collect();
    cases.sort();
    let workspace = PdfWorkspace::new();
    for path in cases {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("case name is UTF-8")
            .trim_start_matches("case-")
            .to_owned();
        let password = fs::read_to_string(path.with_extension("pw")).unwrap_or_default();
        let data = fs::read(&path).expect("case is readable");
        let file = match PdfFile::open_with_password(&workspace, &data, password.trim()) {
            Ok(file) => file,
            Err(_) => {
                println!("OPEN {stem} ERR");
                continue;
            }
        };
        for page in 0..file.page_count() {
            let status = match file.single_page(page) {
                Ok(Some(bytes)) => {
                    let out = folder.join(format!("rust-{stem}-{page}.pdf"));
                    fs::write(out, bytes).expect("copy is writable");
                    "OK"
                }
                Ok(None) => "NONE",
                Err(_) => "ERR",
            };
            println!("PAGE {stem} {page} {status}");
        }
    }
}
