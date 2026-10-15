//! Dump the tokenization of every file in a directory, for comparison against the Python
//! implementation during the migration.
//!
//! Usage: `cargo run --example dump_tokens -- <directory>`
//!
//! Every byte string is hex encoded, so no document content is ever printed (Invariant 7).
//! The Python side prints the same format; the two outputs must be identical.

#![allow(clippy::print_stdout)]

use std::{env, fs, path::PathBuf};

use pdftouch_core::lexer::{Object, serialize, tokenize};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_tokens <directory>");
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
        let data = fs::read(&path).expect("file must be readable");
        let instructions = match tokenize(&data) {
            Ok(instructions) => instructions,
            Err(_) => {
                // the Python original raises several exception types here, so only the
                // fact that tokenization failed is comparable
                println!("ERROR");
                continue;
            }
        };
        for instruction in instructions {
            let operands: Vec<Vec<u8>> = instruction.operands.iter().map(serialize).collect();
            let inline = match &instruction.inline {
                None => "-".to_owned(),
                Some(image) => format!(
                    "{}:{}",
                    hex(&serialize(&Object::Dict(image.params.clone()))),
                    hex(&image.data)
                ),
            };
            println!(
                "{} {} {} {} {}",
                instruction.start,
                instruction.end,
                instruction.op,
                inline,
                hex(&operands.join(&b' '))
            );
        }
    }
}
