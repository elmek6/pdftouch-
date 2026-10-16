//! Replay an edit script and dump the resulting content stream, for comparison against the
//! Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_edits -- <directory>`
//!
//! Each file in the directory is a script: a `CONTENT <hex>` line followed by one `EDIT`
//! line per operation. The Python side parses the same scripts and prints the same format,
//! so the two must agree byte for byte — which is the whole claim of surgical editing.

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

use pdftouch_core::editor::{
    EditError, PageEditor, PageModel, PathStyle, ResourceCategory, Rgb, TextEdit,
};
use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::interpreter::{Operator, PageObject, Resources};
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::{Name, tokenize};
use pdftouch_core::matrix::Matrix;

/// One `/ExtGState` of the page, as `_alpha_state` and `opacity` see it.
struct ExtGState {
    name: String,
    fill: Option<f64>,
    stroke: Option<f64>,
    /// Whether its keys are only `/Type`, `/ca` and `/CA`, which is what makes it reusable.
    alpha_only: bool,
}

/// The page's object model, mirroring what the Python harness builds with pikepdf.
struct TestModel {
    fonts: BTreeMap<String, FontInfo>,
    ext_gstates: Vec<ExtGState>,
    content: Option<Vec<u8>>,
}

impl TestModel {
    fn new() -> Self {
        // F1 Helvetica and F2 Courier, both with /Widths over FirstChar 32..LastChar 126
        let font = |base: &str, width: f64| FontInfo {
            resource_name: String::new(),
            base_font: base.to_owned(),
            has_widths: true,
            cmap_supported: true,
            code_bytes: CodeBytes::One,
            default_width: 0.0,
            widths: (32..=126).map(|code| (code, width)).collect(),
            simple_map: (32..=126)
                .map(|code| (code, char::from(code as u8).to_string()))
                .collect(),
            ..FontInfo::default()
        };
        let mut fonts = BTreeMap::new();
        fonts.insert("F1".to_owned(), font("Helvetica", 500.0));
        fonts.insert("F2".to_owned(), font("Courier", 600.0));
        Self {
            fonts,
            // the page starts with one unrelated ExtGState, so reuse has something to skip
            ext_gstates: vec![ExtGState {
                name: "GS0".to_owned(),
                fill: Some(0.5),
                stroke: None,
                alpha_only: false,
            }],
            content: None,
        }
    }

    fn find(&self, name: &str) -> Option<&ExtGState> {
        self.ext_gstates.iter().find(|e| e.name == name)
    }
}

impl Resources for TestModel {
    fn xobject_kind(&self, name: &str) -> Kind {
        match name {
            "Im0" | "Im1" => Kind::Image,
            _ => Kind::Form,
        }
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.fonts.get(name)
    }
}

impl PageModel for TestModel {
    // the comparison corpus never inserts a new object, so no resource is ever added
    type Resource = usize;

    fn add_resource(&mut self, _category: ResourceCategory, _resource: usize) -> Name {
        unreachable!("the edit corpus adds no resources")
    }

    fn alpha_state(&mut self, fill: f64, stroke: f64) -> Name {
        // the Python original walks /GSa1, /GSa2, ... and stops at the first free number
        for n in 1usize.. {
            let name = format!("GSa{n}");
            match self.find(&name) {
                None => {
                    self.ext_gstates.push(ExtGState {
                        name: name.clone(),
                        fill: Some(fill),
                        stroke: Some(stroke),
                        alpha_only: true,
                    });
                    return Name::new(name);
                }
                Some(existing)
                    if existing.alpha_only
                        && existing.fill == Some(fill)
                        && existing.stroke == Some(stroke) =>
                {
                    return Name::new(name);
                }
                Some(_) => {}
            }
        }
        unreachable!("the loop always returns")
    }

    fn opacity(&self, object: &PageObject) -> (f64, f64) {
        let (mut fill, mut stroke) = (1.0, 1.0);
        for state_op in &object.state.state_ops {
            if state_op.op != Operator::SetExtGState {
                continue;
            }
            let Ok(instructions) = tokenize(&state_op.raw) else {
                continue;
            };
            let Some(name) = instructions
                .first()
                .and_then(|i| i.operands.first())
                .and_then(|o| o.as_name())
            else {
                continue;
            };
            let Some(existing) = self.find(name) else {
                continue;
            };
            if let Some(value) = existing.fill {
                fill = value;
            }
            if let Some(value) = existing.stroke {
                stroke = value;
            }
        }
        (fill, stroke)
    }

    fn write_content(&mut self, data: &[u8]) {
        self.content = Some(data.to_vec());
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

fn floats(text: &str) -> Vec<f64> {
    text.split(',')
        .map(|part| part.parse().expect("number"))
        .collect()
}

fn rgb(text: &str) -> Rgb {
    let v = floats(text);
    Rgb::new(v[0], v[1], v[2])
}

fn matrix(text: &str) -> Matrix {
    let v = floats(text);
    Matrix::new(v[0], v[1], v[2], v[3], v[4], v[5])
}

/// Parse a `text` edit's `key=value` arguments.
fn text_edit(args: &[&str]) -> TextEdit {
    let mut edit = TextEdit::new();
    for arg in args {
        let (key, value) = arg.split_once('=').expect("key=value");
        match key {
            "text" => edit.text = Some(String::from_utf8(unhex(value)).expect("utf-8")),
            "font" => edit.font = Some(value.to_owned()),
            "size" => edit.font_size = Some(value.parse().expect("number")),
            "tc" => edit.char_space = Some(value.parse().expect("number")),
            "tw" => edit.word_space = Some(value.parse().expect("number")),
            "tz" => edit.hscale = Some(value.parse().expect("number")),
            "tl" => edit.leading = Some(value.parse().expect("number")),
            "ts" => edit.rise = Some(value.parse().expect("number")),
            "tr" => edit.render_mode = Some(value.parse().expect("integer")),
            "fill" => edit.fill_rgb = Some(rgb(value)),
            "stroke" => edit.stroke_rgb = Some(rgb(value)),
            "move" => edit.move_by = Some(matrix(value)),
            other => panic!("unknown text edit key {other}"),
        }
    }
    edit
}

/// Parse a `pathstyle` edit's `key=value` arguments.
fn path_style(args: &[&str]) -> PathStyle {
    let mut style = PathStyle::default();
    for arg in args {
        let (key, value) = arg.split_once('=').expect("key=value");
        match key {
            "fill" => style.fill_rgb = Some(rgb(value)),
            "stroke" => style.stroke_rgb = Some(rgb(value)),
            "width" => style.line_width = Some(value.parse().expect("number")),
            other => panic!("unknown path style key {other}"),
        }
    }
    style
}

/// The error as the Python harness reports it, so the two can be compared.
fn error_tag(error: &EditError) -> String {
    match error {
        EditError::Glyphs(missing) => format!("GLYPHS {}", hex(missing.chars.as_bytes())),
        EditError::ZeroFontSize => "ZERO".to_owned(),
        EditError::NoSuchObject(_) => "NOOBJ".to_owned(),
        other => other.to_string(),
    }
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_edits <directory>");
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
        let script = fs::read_to_string(&path).expect("file must be readable");
        let mut lines = script.lines();
        let content = lines
            .next()
            .and_then(|line| line.strip_prefix("CONTENT "))
            .map(unhex)
            .expect("the first line must be CONTENT");

        let mut editor = match PageEditor::new(TestModel::new(), content) {
            Ok(editor) => editor,
            Err(error) => {
                println!("OPEN ERR {}", error_tag(&error));
                continue;
            }
        };
        println!("OPEN {} {}", editor.objects().len(), hex(editor.data()));

        for line in lines {
            let Some(line) = line.strip_prefix("EDIT ") else {
                continue;
            };
            let parts: Vec<&str> = line.split_whitespace().collect();
            let (command, args) = parts.split_first().expect("a command");
            let index = || args[0].parse::<usize>().expect("index");
            let outcome = match *command {
                "text" => editor.edit_text(index(), &text_edit(&args[1..])),
                "transform" => editor.transform_object(index(), matrix(args[1])),
                "pathstyle" => editor.set_path_style(index(), &path_style(&args[1..])),
                "opacity" => editor.set_opacity(index(), args[1].parse().expect("alpha")),
                "delete" => editor.delete_object(index()),
                "append" => editor.append(&unhex(args[0])),
                "prepend" => editor.prepend(&unhex(args[0])),
                "isolated" => editor.append_isolated(&unhex(args[0])).map(|_| ()),
                "restore" => editor.restore(unhex(args[0])),
                "commit" => {
                    editor.commit();
                    Ok(())
                }
                other => panic!("unknown command {other}"),
            };
            match outcome {
                Ok(()) => println!(
                    "{} OK {} {} {}",
                    command,
                    editor.objects().len(),
                    u8::from(editor.modified()),
                    hex(editor.data())
                ),
                Err(error) => println!("{} ERR {}", command, error_tag(&error)),
            }
        }

        let history: Vec<String> = editor
            .history()
            .iter()
            .map(|splice| format!("{}:{}:{}", splice.start, splice.end, hex(&splice.new)))
            .collect();
        println!("HISTORY {}", history.join(","));
        println!("GSTATES {}", editor.model().ext_gstates.len());
    }
}
