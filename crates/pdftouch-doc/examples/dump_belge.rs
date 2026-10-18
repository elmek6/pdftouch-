//! Run a list of document operations on a file and dump the document's state after each
//! one, for comparison against the Python implementation during the migration.
//!
//! Usage: `cargo run -p pdftouch-doc --example dump_belge -- <directory>`
//!
//! The directory is built by `tools/karsilastir_belge.py`: every `NNNNN.pdf` is a file
//! built in code there, and the `NNNNN.txt` beside it is the list of operations, one per
//! line. Both sides read the same two files and print the same lines.
//!
//! Content streams are printed as hex and page boxes to four decimals, so the comparison
//! is exact and no document content is ever readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::{env, fs, path::Path, path::PathBuf};

use pdftouch_core::editor::PathStyle;
use pdftouch_core::pagerange::{Anchor, InfoField};
use pdftouch_doc::Document;
use pdftouch_pdf::PdfWorkspace;
use pdftouch_pdf::pages::{BlankPage, PageSetup};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_belge <directory>");
        std::process::exit(2);
    };
    let mut cases: Vec<PathBuf> = fs::read_dir(&folder)
        .expect("the directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|value| value == "txt"))
        .collect();
    cases.sort();
    for case in &cases {
        let name = case
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        println!("# {name}");
        for line in run(case) {
            println!("{line}");
        }
    }
}

/// Every line one case produces: the state at the start, then after every operation.
fn run(case: &Path) -> Vec<String> {
    let script = fs::read_to_string(case).expect("the script reads");
    let data = fs::read(case.with_extension("pdf")).expect("the case file reads");
    let workspace = PdfWorkspace::new();
    let Ok(mut document) = Document::open(&workspace, &data) else {
        return vec![String::from("OPEN ERR")];
    };
    let mut out = state(&mut document);
    for line in script.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        out.push(format!("> {line}"));
        match step(&mut document, line) {
            Ok(()) => out.extend(state(&mut document)),
            // the two sides name a failure differently, so only the failure is compared
            Err(()) => out.push(String::from("ERR")),
        }
    }
    out
}

/// One operation of a script.
fn step(document: &mut Document, line: &str) -> Result<(), ()> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let result = match words.as_slice() {
        ["EDIT", page, width] => document
            .edit(number(page), |editor| {
                editor.set_path_style(
                    0,
                    &PathStyle {
                        line_width: Some(real(width)),
                        ..PathStyle::default()
                    },
                )
            })
            .map(|_| ()),
        ["UNDO"] => document.undo().map(|_| ()),
        ["REDO"] => document.redo().map(|_| ()),
        ["BLANK", at, width, height, count] => document
            .insert_blank(
                number(at),
                BlankPage::of_size(real(width), real(height)),
                number(count),
            )
            .map(|_| ()),
        ["DELETE", pages] => document.delete_pages(&numbers(pages)).map(|_| ()),
        ["DUP", page] => document.duplicate_page(number(page)).map(|_| ()),
        ["MOVE", from, to] => document.move_page(number(from), number(to)).map(|_| ()),
        ["ROTATE", pages, delta] => document
            .rotate_pages(&numbers(pages), real(delta) as i64)
            .map(|_| ()),
        ["SETUP", pages, width, height, anchor, fit] => document
            .set_page_setup(
                &numbers(pages),
                PageSetup {
                    size: Some((real(width), real(height))),
                    rotation: None,
                    anchor: match *anchor {
                        "center" => Anchor::Center,
                        "bottomleft" => Anchor::BottomLeft,
                        _ => Anchor::TopLeft,
                    },
                    fit: *fit == "fit",
                },
            )
            .map(|_| ()),
        ["SETUPROT", pages, degrees] => document
            .set_page_setup(
                &numbers(pages),
                PageSetup {
                    rotation: Some(real(degrees) as i64),
                    ..PageSetup::default()
                },
            )
            .map(|_| ()),
        ["LAYOUT", pages, media, crop, rotation] => document
            .set_layout(
                &numbers(pages),
                four(media),
                (*crop != "-").then(|| four(crop)),
                real(rotation) as i64,
            )
            .map(|_| ()),
        ["INFO", fields] => document.set_info(&info_fields(fields)).map(|_| ()),
        _ => panic!("unknown operation: {line}"),
    };
    result.map_err(|_| ())
}

/// The document's whole state, as the lines both sides compare.
fn state(document: &mut Document) -> Vec<String> {
    let count = document.page_count();
    let mut out = vec![format!("COUNT {count}")];
    for page in 0..count {
        // the boxes in effect, so a page that still inherits them compares the same as
        // pikepdf's, which writes them into the page when the file is opened
        let boxes = document
            .file()
            .page_boxes_effective(page)
            .unwrap_or_default();
        let rotation = rotation(document, page);
        let content = match document.editor(page) {
            Ok(editor) => hex(editor.data()),
            Err(_) => String::from("err"),
        };
        let version = document.page_version(page);
        out.push(format!(
            "PAGE {page} {} {} {rotation} {} {content}",
            page_box(boxes.media),
            page_box(boxes.crop),
            version.page,
        ));
    }
    let fields: Vec<String> = {
        let info = document.info();
        InfoField::ALL
            .into_iter()
            .map(|field| {
                let value = info.get(&field).cloned().unwrap_or_default();
                format!("{}={}", field.label(), hex(value.as_bytes()))
            })
            .collect()
    };
    out.push(format!("INFO {}", fields.join(" ")));
    out.push(format!(
        "DOC {} {} {} {}{}",
        i32::from(document.dirty()),
        document.version(),
        document.epoch(),
        i32::from(document.can_undo()),
        i32::from(document.can_redo()),
    ));
    out
}

/// A page's `/Rotate` as the page itself holds it, or `0`.
fn rotation(document: &Document, page: usize) -> i64 {
    let Ok(id) = document.file().page_id(page) else {
        return 0;
    };
    let file = document.file().shared();
    let file = file.borrow();
    file.get_dictionary(id)
        .and_then(|dict| dict.get(b"Rotate"))
        .and_then(lopdf::Object::as_i64)
        .unwrap_or(0)
}

fn page_box(values: Option<[f64; 4]>) -> String {
    match values {
        None => String::from("-"),
        Some(values) => values
            .iter()
            .map(|value| format!("{value:.4}"))
            .collect::<Vec<_>>()
            .join(","),
    }
}

fn number(text: &str) -> usize {
    text.parse().expect("a whole number")
}

fn real(text: &str) -> f64 {
    text.parse().expect("a number")
}

fn numbers(text: &str) -> Vec<usize> {
    text.split(',').map(number).collect()
}

fn four(text: &str) -> [f64; 4] {
    let values: Vec<f64> = text.split(',').map(real).collect();
    [values[0], values[1], values[2], values[3]]
}

/// `Title=Kutu;Author=` — an empty value removes the field.
fn info_fields(text: &str) -> Vec<(InfoField, String)> {
    text.split(';')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').expect("field=value");
            let field = InfoField::ALL
                .into_iter()
                .find(|field| field.label() == name)
                .expect("a known field");
            (field, value.replace('_', " "))
        })
        .collect()
}
