//! Dump PDFium's pixels for every page of every case file, for `tools/karsilastir_bitmap.py`.
//!
//! Usage: `cargo run -p pdftouch-pdfium --example dump_bitmap -- <directory>`
//!
//! The directory is built by the Python script: every `case-*.pdf` is a file built in code.
//! For each page, scale (0.5, 1, 2) and annotation choice one line is printed:
//! `<label> <page> <scale bits> <annotations> <width> <height> <stride> <hash>`, where the
//! hash is a hand-written FNV-1a over the `width * 3` bytes of every row (the row padding is
//! the buffer's business, not the picture's), taken in blue-green-red order as Python's
//! buffer holds them (`Bitmap` is red-green-blue). Then page 0 gets the same edit as in
//! `dump_render` and is dumped again as `AFTER`: the overlay path.
//!
//! With `PDFTOUCH_RAW` set to a folder, every bitmap's rows (`width * 3` bytes each, RGB) are also
//! written there as `<case>-<label>-<page>-<scale>-<annotations>.bgr`, to look at a difference.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::Path, path::PathBuf};

use pdftouch_doc::Document;
use pdftouch_pdfium::{Bitmap, PdfiumViewer, load_library};

/// The line width the edit sets, as in `dump_render`.
const EDIT_WIDTH: f64 = 4.0;

const SCALES: [f64; 3] = [0.5, 1.0, 2.0];

fn fnv1a(bitmap: &Bitmap) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let row = bitmap.width * 3;
    for line in 0..bitmap.height {
        let start = line * bitmap.stride;
        for [red, green, blue] in bitmap.data[start..start + row].as_chunks::<3>().0 {
            for byte in [*blue, *green, *red] {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    hash
}

fn rows(bitmap: &Bitmap) -> Vec<u8> {
    (0..bitmap.height)
        .flat_map(|line| {
            let start = line * bitmap.stride;
            bitmap.data[start..start + bitmap.width * 3].iter().copied()
        })
        .collect()
}

fn dump_page(document: &mut Document<PdfiumViewer<'_>>, case: &str, page: usize, label: &str) {
    for scale in SCALES {
        for annotations in [true, false] {
            let (viewer, file) = document.viewer_and_file();
            let bitmap = viewer.render(page, scale, annotations, file);
            println!(
                "{label} {page} {:016x} {} {} {} {} {:016x}",
                scale.to_bits(),
                u8::from(annotations),
                bitmap.width,
                bitmap.height,
                bitmap.stride,
                fnv1a(&bitmap)
            );
            if let Some(folder) = env::var_os("PDFTOUCH_RAW") {
                let name = format!(
                    "{case}-{label}-{page}-{scale}-{}.bgr",
                    u8::from(annotations)
                );
                fs::write(Path::new(&folder).join(name), rows(&bitmap)).expect("raw is writable");
            }
        }
    }
}

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_bitmap <directory>");
        std::process::exit(2);
    };
    let pdfium = match load_library() {
        Ok(pdfium) => pdfium,
        Err(error) => {
            eprintln!("pdfium could not be loaded: {error}");
            std::process::exit(3);
        }
    };
    for case in files(&folder) {
        let name = case
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        println!("CASE {name}");
        let Ok(data) = fs::read(&case) else {
            println!("OPEN ERR");
            continue;
        };
        let workspace = pdftouch_pdf::PdfWorkspace::new();
        let viewer = PdfiumViewer::open(&pdfium, &data, "");
        let Ok(mut document) = Document::open_with(&workspace, &data, "", viewer) else {
            println!("OPEN ERR");
            continue;
        };
        for page in 0..document.page_count() {
            dump_page(&mut document, &name, page, "PAGE");
        }
        let edited = document
            .edit(0, |editor| {
                editor.set_path_style(
                    0,
                    &pdftouch_core::editor::PathStyle {
                        line_width: Some(EDIT_WIDTH),
                        ..pdftouch_core::editor::PathStyle::default()
                    },
                )
            })
            .is_ok();
        println!("EDIT {}", u8::from(edited));
        if edited {
            dump_page(&mut document, &name, 0, "AFTER");
        }
    }
}

/// The case files in the directory, in name order.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("case-"))
                && path.extension().and_then(|e| e.to_str()) == Some("pdf")
        })
        .collect();
    found.sort();
    found
}
