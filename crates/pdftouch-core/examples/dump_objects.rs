//! Dump the interpreted page objects of every file in a directory, for comparison against
//! the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_objects -- <directory>`
//!
//! Invariant 1 (objects in PDFium's order) and Invariant 2 (a lone moveto is no object)
//! live in the interpreter, so this dump is what proves the port kept them. Floats are
//! printed as their raw bits and byte strings as hex: exact, and no document content is
//! ever readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::interpreter::{GState, Interpreter, ObjectData, Resources};
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::{Object, serialize, tokenize};
use pdftouch_core::matrix::Matrix;

/// The fonts and XObjects the comparison corpus refers to. The Python side builds the
/// same ones, so both interpreters see identical resources.
struct TestResources {
    fonts: BTreeMap<String, FontInfo>,
}

impl TestResources {
    fn new() -> Self {
        let mut fonts = BTreeMap::new();

        // F1: a simple one-byte font with widths
        fonts.insert(
            "F1".to_owned(),
            FontInfo {
                resource_name: "F1".to_owned(),
                base_font: "Helvetica".to_owned(),
                has_widths: true,
                cmap_supported: true,
                code_bytes: CodeBytes::One,
                default_width: 500.0,
                widths: [(32, 278.0), (65, 667.0), (66, 667.0), (97, 556.0)]
                    .into_iter()
                    .collect(),
                simple_map: [(32, " "), (65, "A"), (66, "B"), (97, "a")]
                    .into_iter()
                    .map(|(c, t)| (c, t.to_owned()))
                    .collect(),
                ..FontInfo::default()
            },
        );

        // F2: a two-byte composite font
        fonts.insert(
            "F2".to_owned(),
            FontInfo {
                resource_name: "F2".to_owned(),
                base_font: "ABCDEF+Arial".to_owned(),
                is_type0: true,
                subset: true,
                embedded: true,
                has_widths: true,
                cmap_supported: true,
                code_bytes: CodeBytes::Two,
                default_width: 1000.0,
                widths: [(3, 500.0), (4, 600.0)].into_iter().collect(),
                to_unicode: [(3, "X"), (4, "Y")]
                    .into_iter()
                    .map(|(c, t)| (c, t.to_owned()))
                    .collect(),
                ..FontInfo::default()
            },
        );

        // FV: vertical, so advances are unknown
        let mut vertical = fonts["F2"].clone();
        vertical.resource_name = "FV".to_owned();
        vertical.vertical = true;
        fonts.insert("FV".to_owned(), vertical);

        // FN: no widths at all, so advances are unknown
        let mut widthless = fonts["F1"].clone();
        widthless.resource_name = "FN".to_owned();
        widthless.has_widths = false;
        fonts.insert("FN".to_owned(), widthless);

        Self { fonts }
    }
}

impl Resources for TestResources {
    fn xobject_kind(&self, name: &str) -> Kind {
        // the Python stub's XObject dictionary lists Im0 and Im1 as images
        match name {
            "Im0" | "Im1" => Kind::Image,
            _ => Kind::Form,
        }
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.fonts.get(name)
    }
}

/// A float as its raw bits, so the two languages compare exactly.
fn f(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn matrix(m: Matrix) -> String {
    m.values().map(f).join(" ")
}

fn maybe(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), f)
}

fn state(gs: &GState) -> String {
    let ops: Vec<String> = gs
        .state_ops
        .iter()
        .map(|s| format!("{}:{}", s.op.as_str(), hex(&s.raw)))
        .collect();
    let clips: Vec<String> = gs
        .clips
        .iter()
        .map(|c| format!("{}:{}:{}", c.rule.as_str(), matrix(c.ctm), hex(&c.path)))
        .collect();
    [
        gs.font.clone().unwrap_or_else(|| "-".to_owned()),
        f(gs.font_size),
        f(gs.char_space),
        f(gs.word_space),
        f(gs.hscale),
        f(gs.leading),
        f(gs.rise),
        gs.render_mode.to_string(),
        f(gs.line_width),
        hex(&gs.fill_space),
        hex(&gs.fill_color),
        hex(&gs.stroke_space),
        hex(&gs.stroke_color),
        hex(&gs.fill_restore()),
        hex(&gs.stroke_restore()),
        ops.join(","),
        clips.join(","),
    ]
    .join(" ")
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_objects <directory>");
    let resources = TestResources::new();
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
        let Ok(instructions) = tokenize(&data) else {
            println!("ERROR");
            continue;
        };
        let page = Interpreter::new(&data, &instructions, &resources).run();
        for object in &page.objects {
            let payload = match &object.data {
                ObjectData::Text(t) => format!(
                    "{} | {} | {} {} {} {}",
                    matrix(t.tm),
                    matrix(t.tlm),
                    maybe(t.h0),
                    maybe(t.advance),
                    u8::from(t.followers),
                    hex(t.text.as_bytes())
                ),
                ObjectData::Path(p) => format!("{} {}", p.paint.as_str(), u8::from(p.has_clip)),
                ObjectData::XObject(x) => format!("{} {}", x.name, x.kind.name()),
                ObjectData::InlineImage(image) => format!(
                    "{}:{}",
                    hex(&serialize(&Object::Dict(image.params.clone()))),
                    hex(&image.data)
                ),
                ObjectData::Shading => "-".to_owned(),
            };
            println!(
                "OBJ {} {} {} {} | {} | {} | {} | {}",
                object.index,
                object.kind().name(),
                object.first,
                object.last,
                matrix(object.state.ctm),
                matrix(object.page_matrix()),
                state(&object.state),
                payload
            );
        }
        println!("END | {}", state(&page.end_state));
    }
}
