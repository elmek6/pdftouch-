//! Dump the out-of-stream facts of every page object a case file draws, for comparison
//! against the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_objinfo -- <directory>`
//!
//! A case file is lines of hex: `XOBJ <name> <dict>` and `EGS <name> <dict>` build the
//! page's `/XObject` and `/ExtGState` resources, `BODY <content>` is the content stream.
//! The Python side builds the same resources out of the same hex. Floats are printed as
//! their raw bits and text as hex, so the comparison is exact and no document content is
//! ever readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::{env, fs, path::PathBuf};

use pdftouch_core::interpreter::Interpreter;
use pdftouch_core::lexer::{Dict, Lexer, Object, Token, tokenize};
use pdftouch_core::objinfo::{DictResources, base_size, image_info, opacity};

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

/// The resources and the content stream one case file describes.
fn read_case(text: &str) -> (DictResources, Vec<u8>) {
    let mut resources = DictResources::default();
    let mut body = Vec::new();
    for line in text.lines() {
        let mut parts = line.split(' ');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("XOBJ"), Some(name), Some(dict)) => resources
                .xobjects
                .push((name.to_owned(), parse_dict(&unhex(dict)))),
            (Some("EGS"), Some(name), Some(dict)) => resources
                .ext_gstates
                .push((name.to_owned(), parse_dict(&unhex(dict)))),
            (Some("BODY"), Some(content), None) => body = unhex(content),
            _ => panic!("unknown case line {line:?}"),
        }
    }
    (resources, body)
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_objinfo <directory>");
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
        let (resources, body) =
            read_case(&fs::read_to_string(&path).expect("file must be readable"));
        let Ok(instructions) = tokenize(&body) else {
            println!("ERROR");
            continue;
        };
        let page = Interpreter::new(&body, &instructions, &resources).run();
        for object in &page.objects {
            let image = match image_info(&resources, object) {
                Some(info) => format!(
                    "{} {} {} {} {} {}",
                    info.width,
                    info.height,
                    hex(info.colorspace.as_bytes()),
                    info.bpc,
                    hex(info.filter.as_bytes()),
                    u8::from(info.mask),
                ),
                None => "-".to_owned(),
            };
            let base = match base_size(&resources, object) {
                Some((width, height)) => format!("{} {}", f(width), f(height)),
                None => "-".to_owned(),
            };
            let (fill, stroke) = opacity(&resources, object);
            println!(
                "OBJ {} {} | IMG {image} | BASE {base} | OPAC {} {}",
                object.index,
                object.kind().name(),
                f(fill),
                f(stroke),
            );
        }
    }
}
