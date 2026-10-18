//! Dump what PDFium shows for every page of every case file, for comparison against the
//! Python implementation during the migration.
//!
//! Usage: `cargo run -p pdftouch-pdfium --example dump_render -- <directory>`
//!
//! The directory is built by `tools/karsilastir_render.py`: every `case-*.pdf` is a file
//! built in code on the Python side. No PDF is ever read from anywhere else.
//!
//! Printed per page: the displayed size, the device matrix, the kinds of the visible
//! objects and their bounding boxes, and whether the page may be edited (the first
//! invariant: the interpreter's kinds are PDFium's kinds, in order). Then page 0 is
//! edited and its layout printed again, which is the overlay path — the page is shown
//! from a one-page document of its own.
//!
//! Every real is printed as its raw bits, so the comparison is exact.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::Path, path::PathBuf};

use pdftouch_core::kinds::Kind;
use pdftouch_doc::Document;
use pdftouch_pdfium::{PdfiumViewer, load_library};

/// The line width an edit sets, so both sides make the same change.
const EDIT_WIDTH: f64 = 4.0;

fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn kind_name(kind: Kind) -> &'static str {
    kind.name()
}

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_render <directory>");
        std::process::exit(2);
    };
    let pdfium = match load_library() {
        Ok(pdfium) => pdfium,
        Err(error) => {
            eprintln!("pdfium could not be loaded: {error}");
            std::process::exit(3);
        }
    };
    for case in files(&folder, "case-", "pdf") {
        println!("CASE {}", name_of(&case));
        let data = match fs::read(&case) {
            Ok(data) => data,
            Err(_) => {
                println!("OPEN ERR");
                continue;
            }
        };
        let workspace = pdftouch_pdf::PdfWorkspace::new();
        let viewer = PdfiumViewer::open(&pdfium, &data, "");
        let mut document = match Document::open_with(&workspace, &data, "", viewer) {
            Ok(document) => document,
            Err(_) => {
                println!("OPEN ERR");
                continue;
            }
        };
        let pages = document.page_count();
        println!("PAGES {pages}");
        for page in 0..pages {
            dump_page(&mut document, page, "PAGE");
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
            dump_page(&mut document, 0, "AFTER");
        }
    }
}

/// Print one page's layout: size, device matrix, kinds, bounds, and whether it is editable.
fn dump_page(document: &mut Document<PdfiumViewer<'_>>, page: usize, label: &str) {
    let kinds: Vec<Kind> = match document.editor(page) {
        Ok(editor) => editor
            .objects()
            .iter()
            .map(|object| object.kind())
            .collect(),
        Err(_) => Vec::new(),
    };
    let (viewer, file) = document.viewer_and_file();
    let editable = viewer.editable(page, &kinds, file);
    let layout = viewer.layout(page, file).clone();
    println!(
        "{label} {page} SIZE {} {} ERR {}",
        bits(layout.size.0),
        bits(layout.size.1),
        u8::from(layout.error.is_some())
    );
    let matrix = layout.to_device;
    println!(
        "{label} {page} MATRIX {} {} {} {} {} {}",
        bits(matrix.a),
        bits(matrix.b),
        bits(matrix.c),
        bits(matrix.d),
        bits(matrix.e),
        bits(matrix.f)
    );
    println!(
        "{label} {page} KINDS {}",
        layout
            .kinds
            .iter()
            .map(|kind| kind_name(*kind))
            .collect::<Vec<_>>()
            .join(",")
    );
    for (index, box_of) in layout.bounds.iter().enumerate() {
        println!(
            "{label} {page} BOUNDS {index} {} {} {} {}",
            bits(box_of[0]),
            bits(box_of[1]),
            bits(box_of[2]),
            bits(box_of[3])
        );
    }
    println!("{label} {page} EDITABLE {}", u8::from(editable));
}

/// The case files in the directory, in name order.
fn files(folder: &Path, prefix: &str, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(prefix))
                && path.extension().and_then(|e| e.to_str()) == Some(extension)
        })
        .collect();
    found.sort();
    found
}

/// A case file's name without its extension.
fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}
