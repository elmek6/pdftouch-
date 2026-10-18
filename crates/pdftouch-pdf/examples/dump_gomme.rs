//! Dump the font embedding this program writes, and what it finds in a file that already
//! has one, for comparison against the Python implementation during the migration.
//!
//! Usage: `cargo run -p pdftouch-pdf --example dump_gomme -- <directory>`
//!
//! The directory is built by `tools/karsilastir_gomme.py`: `blank.pdf` is the file an
//! embedding is written into, every `font-*.ttf` is a font built in code on the Python
//! side, and every `case-*.pdf` is a file an earlier embedding is looked for in. No font
//! and no PDF is ever read from anywhere else.
//!
//! Streams are printed decompressed, and `/Length`, `/Filter` and `/DecodeParms` are left
//! out: this side compresses the font program while pikepdf leaves that to its save, so
//! the bytes are what has to match, not the way they are stored. Reals are printed as
//! their raw bits and text as the hex of its bytes, so the comparison is exact.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::Path, path::PathBuf};

use pdftouch_core::truetype::{TrueTypeFont, embedding};
use pdftouch_pdf::{PdfFile, PdfWorkspace, find_embedded};

/// How deep a dumped tree is followed, which is also the resolver's limit.
const MAX_DEPTH: usize = 32;

/// Entries a writer decides for itself, so they are not part of what is compared.
const SKIPPED: [&[u8]; 3] = [b"Length", b"Filter", b"DecodeParms"];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() {
    let Some(folder) = env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: dump_gomme <directory>");
        std::process::exit(2);
    };
    let fonts = files(&folder, "font-", "ttf");
    let cases = files(&folder, "case-", "pdf");
    let blank = fs::read(folder.join("blank.pdf")).expect("blank.pdf is in the directory");

    for font in &fonts {
        println!("FONT {}", name_of(font));
        match load(font) {
            None => println!("LOAD ERR"),
            Some(font) => {
                let workspace = PdfWorkspace::new();
                let file = PdfFile::open(&workspace, &blank).expect("blank.pdf opens");
                match file.embed_font(&font) {
                    Err(_) => println!("EMBED ERR"),
                    Ok(handle) => {
                        let document = file.shared();
                        let document = document.borrow();
                        for line in tree(&document, &lopdf::Object::Reference(handle.object)) {
                            println!("{line}");
                        }
                    }
                }
            }
        }
    }

    for case in &cases {
        let data = fs::read(case).expect("a case file reads");
        for font in &fonts {
            print!("FIND {} {} ", name_of(case), name_of(font));
            let Some(truetype) = load(font) else {
                println!("LOAD ERR");
                continue;
            };
            let Ok(numbers) = embedding(&truetype) else {
                println!("EMBED ERR");
                continue;
            };
            let workspace = PdfWorkspace::new();
            let Ok(file) = PdfFile::open(&workspace, &data) else {
                println!("OPEN ERR");
                continue;
            };
            let document = file.shared();
            let document = document.borrow();
            match find_embedded(&document, &numbers) {
                None => println!("no"),
                Some(found) => {
                    let dict = document
                        .get_dictionary(found)
                        .expect("the found font is a dictionary");
                    let base = match dict.get(b"BaseFont") {
                        Ok(lopdf::Object::Name(bytes)) => hex(bytes),
                        _ => String::new(),
                    };
                    println!("yes {base} {}", numbers.program.len());
                }
            }
        }
    }
}

/// The case files of one kind, in name order, so both sides walk them the same way.
fn files(folder: &Path, prefix: &str, extension: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(folder)
        .expect("the directory reads")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .is_some_and(|name| name.starts_with(prefix))
                && path.extension().is_some_and(|value| value == extension)
        })
        .collect();
    out.sort();
    out
}

/// A case file's name without its prefix and extension.
fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
        .split_once('-')
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or_default()
}

fn load(path: &Path) -> Option<TrueTypeFont> {
    TrueTypeFont::from_file(path, 0).ok()
}

/// Every value of an object, one line each, keyed by the path that leads to it.
fn tree(document: &lopdf::Document, object: &lopdf::Object) -> Vec<String> {
    let mut out = Vec::new();
    value(document, object, "", 0, &mut out);
    out
}

fn value(
    document: &lopdf::Document,
    object: &lopdf::Object,
    path: &str,
    depth: usize,
    out: &mut Vec<String>,
) {
    if depth > MAX_DEPTH {
        out.push(format!("DEEP {path}"));
        return;
    }
    match object {
        lopdf::Object::Reference(id) => match document.get_object(*id) {
            Ok(target) => value(document, target, path, depth + 1, out),
            Err(_) => out.push(format!("NULL {path}")),
        },
        lopdf::Object::Dictionary(dict) => entries(document, dict, path, depth, out),
        lopdf::Object::Stream(stream) => {
            let data = stream.decompressed_content().unwrap_or_default();
            out.push(format!("STREAM {path} {}", hex(&data)));
            entries(document, &stream.dict, path, depth, out);
        }
        lopdf::Object::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                value(document, item, &format!("{path}[{index}]"), depth + 1, out);
            }
        }
        lopdf::Object::Name(bytes) => out.push(format!("NAME {path} {}", hex(bytes))),
        lopdf::Object::String(bytes, _) => out.push(format!("STR {path} {}", hex(bytes))),
        lopdf::Object::Integer(number) => out.push(format!("INT {path} {number}")),
        lopdf::Object::Real(number) => {
            out.push(format!("REAL {path} {:016x}", f64::from(*number).to_bits()));
        }
        lopdf::Object::Boolean(flag) => {
            out.push(format!("BOOL {path} {}", i32::from(*flag)));
        }
        lopdf::Object::Null => out.push(format!("NULL {path}")),
    }
}

/// A dictionary's entries in key order, so the two writers' orders never matter.
fn entries(
    document: &lopdf::Document,
    dict: &lopdf::Dictionary,
    path: &str,
    depth: usize,
    out: &mut Vec<String>,
) {
    let mut keys: Vec<&Vec<u8>> = dict
        .iter()
        .map(|(key, _)| key)
        .filter(|key| !SKIPPED.contains(&key.as_slice()))
        .collect();
    keys.sort();
    for key in keys {
        let Ok(entry) = dict.get(key) else { continue };
        let name = String::from_utf8_lossy(key);
        value(document, entry, &format!("{path}/{name}"), depth + 1, out);
    }
}
