//! Dump the content a new text, image, line or rectangle appends to a page, for
//! comparison against the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_inserts -- <directory>`
//!
//! A case file describes the page (`FONT`, `XOBJ`, `NEWFONT`, `NEWXOBJ`, `BODY`) and one
//! insertion (`ADD`), all as hex. The Python side builds the same page out of the same
//! hex, so both editors see identical resources. The whole resulting content stream is
//! printed as hex: the comparison is byte for byte, and no document content is ever
//! readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

use pdftouch_core::editor::{EditError, PageEditor, PageModel, ResourceCategory, Rgb};
use pdftouch_core::fonts::{FontDict, FontInfo};
use pdftouch_core::insert::{
    Placement, Point, RectStyle, Stroke, add_image, add_line, add_rect, add_text,
};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::lexer::{Dict, Lexer, Name, Object, Token};

/// A page whose `/Font` and `/XObject` buckets the insertions add to.
#[derive(Default)]
struct TestModel {
    /// Fonts the document owns, by the index the case file gives them.
    owned_fonts: Vec<FontDict>,
    /// XObjects the document owns, by index.
    owned_xobjects: Vec<Dict>,
    /// The page's `/Font`: resource name -> index into `owned_fonts`.
    fonts: BTreeMap<String, usize>,
    /// The page's `/XObject`: resource name -> index into `owned_xobjects`.
    xobjects: BTreeMap<String, usize>,
    /// Fonts already loaded, rebuilt whenever one is added.
    loaded: BTreeMap<String, FontInfo>,
    /// `/ExtGState` names this page has.
    gstates: Vec<String>,
}

impl TestModel {
    /// `load_fonts(page.Resources)`: every `/Font` entry read into a [`FontInfo`].
    fn load_fonts(&mut self) {
        self.loaded = self
            .fonts
            .iter()
            .filter_map(|(name, index)| {
                FontInfo::load(name.clone(), &self.owned_fonts[*index])
                    .ok()
                    .map(|info| (name.clone(), info))
            })
            .collect();
    }
}

impl Resources for TestModel {
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        self.xobjects
            .get(name)
            .map(|index| &self.owned_xobjects[*index])
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.loaded.get(name)
    }
}

impl PageModel for TestModel {
    type Resource = usize;

    fn add_resource(&mut self, category: ResourceCategory, resource: usize) -> Name {
        let bucket = match category {
            ResourceCategory::Font => &mut self.fonts,
            // insert only ever adds a font or an XObject
            _ => &mut self.xobjects,
        };
        if let Some((name, _)) = bucket.iter().find(|(_, index)| **index == resource) {
            return Name::new(name.clone());
        }
        let name = (1usize..)
            .map(|n| {
                format!(
                    "{}{n}",
                    category
                        .prefix()
                        .expect("insert adds only fonts and xobjects")
                )
            })
            .find(|name| !bucket.contains_key(name))
            .expect("the numbers run out only after usize does");
        bucket.insert(name.clone(), resource);
        if category == ResourceCategory::Font {
            self.load_fonts();
        }
        Name::new(name)
    }

    fn alpha_state(&mut self, _fill: f64, _stroke: f64) -> Name {
        let name = (1usize..)
            .map(|n| format!("GSa{n}"))
            .find(|name| !self.gstates.contains(name))
            .expect("the numbers run out only after usize does");
        self.gstates.push(name.clone());
        Name::new(name)
    }
}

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

/// A dictionary written as PDF syntax.
fn parse_dict(data: &[u8]) -> Dict {
    match Lexer::new(data).read_object() {
        Ok(Token::Object(Object::Dict(dict))) => dict,
        other => panic!("the case file must hold a dictionary, not {other:?}"),
    }
}

/// The insertion one case asks for; the numbers come in the order the case file lists.
enum Insertion {
    Text {
        size: f64,
        color: Rgb,
        at: Placement,
        text: String,
    },
    Image {
        at: Placement,
        width: f64,
        height: f64,
    },
    Line {
        from: Point,
        to: Point,
        stroke: Stroke,
    },
    Rect {
        from: Point,
        to: Point,
        style: RectStyle,
    },
}

/// `ADD` line: the operation name, then its numbers, then any text as hex.
fn parse_insertion(line: &str) -> Insertion {
    let mut words = line.split(' ');
    let kind = words.next().expect("the ADD line names an operation");
    let mut numbers = Vec::new();
    let mut text = String::new();
    for word in words {
        // the text comes marked, because its hex can look like a number ("AB" is 4142)
        match word.strip_prefix("T:") {
            Some(hex) => text = String::from_utf8(unhex(hex)).expect("the text is UTF-8"),
            None => numbers.push(word.parse().expect("a number or marked text")),
        }
    }
    let n = |i: usize| numbers[i];
    let placement = |first: usize| Placement {
        origin: Point::new(n(first), n(first + 1)),
        right: Point::new(n(first + 2), n(first + 3)),
        up: Point::new(n(first + 4), n(first + 5)),
    };
    match kind {
        "TEXT" => Insertion::Text {
            size: n(0),
            color: Rgb::new(n(1), n(2), n(3)),
            at: placement(4),
            text,
        },
        "IMAGE" => Insertion::Image {
            at: placement(0),
            width: n(6),
            height: n(7),
        },
        "LINE" => Insertion::Line {
            from: Point::new(n(0), n(1)),
            to: Point::new(n(2), n(3)),
            stroke: Stroke {
                color: Rgb::new(n(4), n(5), n(6)),
                width: n(7),
            },
        },
        // the two flags say whether the rectangle has an outline and a fill
        "RECT" => Insertion::Rect {
            from: Point::new(n(0), n(1)),
            to: Point::new(n(2), n(3)),
            style: RectStyle {
                stroke: (n(4) != 0.0).then_some(Stroke {
                    color: Rgb::new(n(5), n(6), n(7)),
                    width: n(12),
                }),
                fill: (n(8) != 0.0).then(|| Rgb::new(n(9), n(10), n(11))),
            },
        },
        other => panic!("unknown operation {other:?}"),
    }
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_inserts <directory>");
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
        let case = fs::read_to_string(&path).expect("file must be readable");
        let mut model = TestModel::default();
        let mut body = Vec::new();
        let mut insertion = None;
        for line in case.lines() {
            let mut words = line.splitn(3, ' ');
            match (words.next(), words.next(), words.next()) {
                (Some("FONT"), Some(name), Some(dict)) => {
                    model.owned_fonts.push(FontDict {
                        entries: parse_dict(&unhex(dict)),
                        ..FontDict::default()
                    });
                    model
                        .fonts
                        .insert(name.to_owned(), model.owned_fonts.len() - 1);
                }
                (Some("XOBJ"), Some(name), Some(dict)) => {
                    model.owned_xobjects.push(parse_dict(&unhex(dict)));
                    model
                        .xobjects
                        .insert(name.to_owned(), model.owned_xobjects.len() - 1);
                }
                (Some("NEWFONT"), Some(dict), None) => model.owned_fonts.push(FontDict {
                    entries: parse_dict(&unhex(dict)),
                    ..FontDict::default()
                }),
                (Some("NEWXOBJ"), Some(dict), None) => {
                    model.owned_xobjects.push(parse_dict(&unhex(dict)));
                }
                (Some("GS"), Some(name), None) => model.gstates.push(name.to_owned()),
                (Some("BODY"), Some(content), None) => body = unhex(content),
                (Some("BODY"), None, None) => {}
                (Some("ADD"), Some(first), rest) => {
                    insertion = Some(parse_insertion(&match rest {
                        Some(rest) => format!("{first} {rest}"),
                        None => first.to_owned(),
                    }));
                }
                _ => panic!("unknown case line {line:?}"),
            }
        }
        model.load_fonts();
        // the resource the insertion adds is always the last one the case file gives
        let new_font = model.owned_fonts.len().saturating_sub(1);
        let new_xobject = model.owned_xobjects.len().saturating_sub(1);

        let Ok(mut editor) = PageEditor::new(model, body) else {
            println!("ERR TOKENIZE");
            continue;
        };
        let outcome = match insertion.expect("every case has an ADD line") {
            Insertion::Text {
                size,
                color,
                at,
                text,
            } => add_text(&mut editor, new_font, &text, size, color, &at).map(|new| new.start),
            Insertion::Image { at, width, height } => {
                add_image(&mut editor, new_xobject, &at, width, height)
            }
            Insertion::Line { from, to, stroke } => add_line(&mut editor, from, to, stroke),
            Insertion::Rect { from, to, style } => add_rect(&mut editor, from, to, &style),
        };
        match outcome {
            // the two sides name their reasons differently, so only the kind compares
            Err(EditError::Glyphs(_)) => println!("ERR GLYPHS"),
            Err(_) => println!("ERR EDIT"),
            Ok(index) => {
                println!("INDEX {index}");
                println!("DATA {}", hex(editor.data()));
                let kinds: Vec<&str> = editor
                    .objects()
                    .iter()
                    .map(|object| object.kind().name())
                    .collect();
                println!("KINDS {}", kinds.join(","));
                println!(
                    "FONTS {}",
                    editor
                        .model()
                        .fonts
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(",")
                );
                println!(
                    "XOBJS {}",
                    editor
                        .model()
                        .xobjects
                        .keys()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
        }
    }
}
