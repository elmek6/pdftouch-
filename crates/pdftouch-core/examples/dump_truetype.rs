//! Dump everything this program reads out of every font file in a directory, for
//! comparison against the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_truetype -- <directory>`
//!
//! Each case file is a font (`.ttf` or `.ttc`) the Python side builds in code with
//! `tests/ttf_util.py`; no font is ever read from the system. Floats are printed as
//! their raw bits and text as the hex of its UTF-8, so the comparison is exact and no
//! document content is ever readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::{env, fs, path::PathBuf};

use pdftouch_core::truetype::{TrueTypeFont, embedding, scan_file, scan_folder};

/// Face indices every case file is asked for, so a collection is read face by face.
const INDICES: [usize; 4] = [0, 1, 2, 3];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn text(value: &str) -> String {
    hex(value.as_bytes())
}

/// A float as its raw bits, so the two languages compare exactly.
fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn numbers<T: ToString>(values: impl IntoIterator<Item = T>) -> String {
    values
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// The lines one face produces.
fn dump_face(font: &TrueTypeFont) -> Vec<String> {
    let mut out = vec![
        format!(
            "LOAD {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            font.units_per_em,
            numbers(font.bbox),
            font.mac_style,
            font.ascent,
            font.descent,
            font.num_glyphs,
            text(&font.family),
            text(&font.full_name),
            text(&font.ps_name),
            font.fs_type,
            font.cap_height,
            font.weight,
            f(font.italic_angle),
            u8::from(font.fixed_pitch),
            u8::from(font.is_collection()),
        ),
        format!("ADV {}", numbers(&font.advances)),
        format!(
            "CMAP {}",
            font.cmap
                .iter()
                .map(|(code, glyph)| format!("{code}:{glyph}"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        format!("PROG {}", hex(&font.program())),
    ];
    match embedding(font) {
        Err(_) => out.push("EMBED ERR".to_owned()),
        Ok(embed) => {
            out.push(format!(
                "EMBED {} {} {} {} {} {} {} {} {} {}",
                text(&embed.ps_name),
                embed.flags,
                numbers(embed.font_bbox),
                f(embed.italic_angle),
                embed.ascent,
                embed.descent,
                embed.cap_height,
                embed.stem_v,
                embed.default_width,
                embed.program.len(),
            ));
            out.push(format!("W {}", numbers(&embed.widths)));
            out.push(format!("TOUNI {}", hex(&embed.to_unicode)));
        }
    }
    out
}

fn main() {
    let dir = env::args()
        .nth(1)
        .expect("usage: dump_truetype <directory>");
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
        match scan_file(&path) {
            Err(_) => println!("SCAN ERR"),
            Ok(faces) => {
                for face in &faces {
                    println!(
                        "SCAN {} {} {} {} {} {} {}",
                        face.index,
                        text(&face.family),
                        text(&face.style),
                        text(&face.full_name),
                        u8::from(face.embeddable),
                        u8::from(face.truetype),
                        text(&face.label()),
                    );
                }
                println!("SCAN END {}", faces.len());
            }
        }
        for index in INDICES {
            match TrueTypeFont::from_file(&path, index) {
                // the two sides name their reasons differently, so only the failure compares
                Err(_) => println!("FACE {index} ERR"),
                Ok(font) => {
                    println!("FACE {index}");
                    for line in dump_face(&font) {
                        println!("{line}");
                    }
                }
            }
        }
    }

    // the folder scan: which faces it keeps, and in which order
    println!("# @folder");
    for face in scan_folder(std::path::Path::new(&dir)) {
        println!(
            "FOLDER {} {} {}",
            text(&face.path.file_name().unwrap_or_default().to_string_lossy()),
            face.index,
            text(&face.label()),
        );
    }
}
