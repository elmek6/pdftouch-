//! The M3 edit tools, end to end through `tools/call`: objects, pages, undo, dry runs, saving.
//! Every file (PDF, font, picture) is built here in code; nothing is read from outside the test
//! folder. Tests that edit need `pdfium.dll` (a page is editable only when PDFium and the
//! interpreter agree about its objects) and say so and pass without it.

use std::path::PathBuf;

use pdftouch_core::editor::TextEdit;
use pdftouch_core::kinds::Kind;
use pdftouch_doc::Document;
use pdftouch_mcp::{Config, Server, Tool, handle_line, renderer_available};
use pdftouch_pdf::{PdfFile, PdfWorkspace};
use serde_json::{Value, json};

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

// --------------------------------------------------------------------- building files

const PAGE_ONE: &str = concat!(
    "1 0 0 rg 10 10 60 40 re f\n",
    "0 0 1 RG 100 10 m 150 60 l S\n",
    "0 g BT /F1 12 Tf 20 70 Td (Hello World) Tj ET\n",
);
const PAGE_TWO: &str = "BT /F1 12 Tf 20 70 Td (Second page) Tj ET\n";

/// A file of 200 x 100 pt pages with this content each.
fn pdf_of(contents: &[&str]) -> Vec<u8> {
    use lopdf::{Dictionary, Object, Stream};
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));
    let mut page_ids = Vec::new();
    for content in contents {
        let content = doc.add_object(Object::Stream(Stream::new(
            Dictionary::new(),
            content.as_bytes().to_vec(),
        )));
        let mut fonts = Dictionary::new();
        fonts.set("F1", Object::Reference(font_id));
        let mut resources = Dictionary::new();
        resources.set("Font", Object::Dictionary(fonts));
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages_id));
        page.set("Contents", Object::Reference(content));
        page.set("Resources", Object::Dictionary(resources));
        page.set(
            "MediaBox",
            pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
        );
        page_ids.push(doc.add_object(Object::Dictionary(page)));
    }
    let mut tree = Dictionary::new();
    tree.set("Type", Object::Name(b"Pages".to_vec()));
    tree.set(
        "Kids",
        Object::Array(page_ids.iter().map(|id| Object::Reference(*id)).collect()),
    );
    tree.set("Count", Object::Integer(page_ids.len() as i64));
    doc.objects.insert(pages_id, Object::Dictionary(tree));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    let mut data = Vec::new();
    doc.save_to(&mut data).expect("the file is written");
    data
}

fn two_pages() -> Vec<u8> {
    pdf_of(&[PAGE_ONE, PAGE_TWO])
}

/// A 4 x 4 red PNG.
fn small_png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 4, 4);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let pixels: Vec<u8> = (0..16).flat_map(|_| [255u8, 0, 0]).collect();
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("the end");
    out
}

fn font_file() -> Vec<u8> {
    ttf::ttf(&ttf::Builder {
        chars: "ABHi ".chars().collect(),
        ..ttf::Builder::default()
    })
}

// --------------------------------------------------------------------- the harness

struct Harness {
    server: Server,
    root: PathBuf,
}

impl Harness {
    fn new(name: &str, allow_write: bool) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-edit-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test folder is made");
        let config = Config::new(std::slice::from_ref(&root), false)
            .expect("the root exists")
            .allowing_write(allow_write);
        Self {
            server: Server::with_config(config),
            root,
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.root.join(name), bytes).expect("the file is written");
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.root.join(name)).expect("the file is there")
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                             "params": {"name": tool, "arguments": arguments}});
        let reply = handle_line(&mut self.server, &request.to_string()).expect("a reply");
        let reply: Value = serde_json::from_str(&reply).expect("JSON");
        reply["result"].clone()
    }

    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert!(result.get("isError").is_none(), "{tool}: {result}");
        result["structuredContent"].clone()
    }

    fn err(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], true, "{tool} should fail: {result}");
        serde_json::from_str(result["content"][0]["text"].as_str().expect("text")).expect("JSON")
    }

    fn open(&mut self, name: &str, bytes: &[u8]) -> u64 {
        self.write(name, bytes);
        self.ok("open_document", json!({"path": name}))["doc"]
            .as_u64()
            .expect("a doc id")
    }

    fn list(&mut self, doc: u64, page: u64) -> Value {
        self.ok("list_objects", json!({"doc": doc, "page": page}))
    }

    fn version(&mut self, doc: u64, page: u64) -> u64 {
        self.list(doc, page)["page_version"]
            .as_u64()
            .expect("version")
    }

    fn info(&mut self, doc: u64) -> Value {
        self.ok("document_info", json!({"doc": doc}))
    }

    fn dirty(&mut self, doc: u64) -> bool {
        self.info(doc)["dirty"].as_bool().expect("dirty")
    }

    fn history(&mut self, doc: u64) -> Value {
        self.ok("history", json!({"doc": doc}))
    }
}

macro_rules! pdfium {
    () => {
        if !renderer_available() {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
    };
}

/// The address arguments of an object on page 1 of document `doc`.
fn at(doc: u64, version: u64, index: u64) -> Value {
    json!({"doc": doc, "page": 1, "page_version": version, "index": index})
}

/// An address with more arguments.
fn with(mut base: Value, more: Value) -> Value {
    if let (Some(base), Some(more)) = (base.as_object_mut(), more.as_object()) {
        for (key, value) in more {
            base.insert(key.clone(), value.clone());
        }
    }
    base
}

fn kinds_of(bytes: &[u8], page: usize) -> Vec<Kind> {
    let file = PdfFile::open(&PdfWorkspace::new(), bytes).expect("the file opens");
    let editor = file.editor(page).expect("the page can be read");
    editor
        .objects()
        .iter()
        .map(|object| object.kind())
        .collect()
}

fn content_of(bytes: &[u8], page: usize) -> Vec<u8> {
    let mut doc = Document::open(&PdfWorkspace::new(), bytes).expect("the file opens");
    doc.editor(page).expect("a page").data().to_vec()
}

/// Every object of a file but the cross-reference stream, whose number grows with every save.
fn objects_of(bytes: &[u8]) -> Vec<(lopdf::ObjectId, lopdf::Object)> {
    let file = lopdf::Document::load_mem(bytes).expect("the file loads");
    file.objects
        .into_iter()
        .filter(|(_, object)| match object {
            lopdf::Object::Stream(stream) => {
                stream.dict.get(b"Type").ok().and_then(|t| t.as_name().ok()) != Some(b"XRef")
            }
            _ => true,
        })
        .collect()
}

fn object_kind_names(list: &Value) -> Vec<String> {
    list["objects"]
        .as_array()
        .expect("objects")
        .iter()
        .map(|object| object["kind"].as_str().expect("kind").to_owned())
        .collect()
}

// --------------------------------------------------------------------- the tool table

#[test]
fn every_edit_tool_is_listed_with_a_consistent_schema() {
    for wanted in [
        "edit_text",
        "move_object",
        "set_style",
        "set_opacity",
        "delete_object",
        "add_text",
        "add_line",
        "add_rectangle",
        "add_image",
        "insert_pages",
        "import_pages",
        "delete_pages",
        "duplicate_page",
        "move_page",
        "rotate_pages",
        "page_setup",
        "layout",
        "set_info",
        "undo",
        "redo",
        "history",
        "save",
        "save_as",
        "export_pages",
    ] {
        assert!(
            Tool::ALL.iter().any(|tool| tool.name() == wanted),
            "{wanted} is missing"
        );
    }
    for tool in Tool::ALL {
        let schema = tool.input_schema();
        let properties = schema["properties"].as_object().expect("properties");
        for required in schema["required"].as_array().into_iter().flatten() {
            let name = required.as_str().expect("a name");
            assert!(
                properties.contains_key(name),
                "{}: required {name} is not a property",
                tool.name()
            );
        }
        assert!(!tool.description().is_empty());
    }
    // every object tool and every adding tool can be tried out
    for tool in [
        Tool::EditText,
        Tool::MoveObject,
        Tool::SetStyle,
        Tool::SetOpacity,
        Tool::DeleteObject,
        Tool::AddText,
        Tool::AddLine,
        Tool::AddRectangle,
        Tool::AddImage,
    ] {
        let schema = tool.input_schema();
        assert!(
            schema["properties"]["dry_run"].is_object(),
            "{}",
            tool.name()
        );
        assert!(
            schema["properties"]["render"].is_object(),
            "{}",
            tool.name()
        );
    }
}

// --------------------------------------------------------------------- objects

#[test]
fn edit_text_is_quiet_stales_the_old_address_and_can_be_undone() {
    pdfium!();
    let mut h = Harness::new("edit_text", true);
    let doc = h.open("a.pdf", &two_pages());
    let v0 = h.version(doc, 1);
    let reply = h.ok(
        "edit_text",
        with(at(doc, v0, 2), json!({"text": "Changed"})),
    );
    // success is quiet: only the new version
    assert_eq!(reply, json!({"page_version": v0 + 1}));
    // the old address is stale, and the error says what is current
    let stale = h.err("edit_text", with(at(doc, v0, 2), json!({"text": "Again"})));
    assert_eq!(stale["code"], "stale");
    assert_eq!(stale["current_page_version"], v0 + 1);
    let listed = h.list(doc, 1);
    assert_eq!(listed["page_version"], v0 + 1);
    assert_eq!(listed["editable"], true);
    assert_eq!(listed["objects"][2]["text"], "Changed");
    assert!(h.dirty(doc));
    // history, undo, redo
    let history = h.history(doc);
    assert_eq!(history["steps"].as_array().map(Vec::len), Some(1));
    assert_eq!(history["steps"][0]["step"], 1);
    assert_eq!(history["steps"][0]["by"], "ai");
    assert!(
        history["steps"][0]["label"]
            .as_str()
            .expect("label")
            .starts_with("edit_text")
    );
    let undone = h.ok("undo", json!({"doc": doc}));
    assert_eq!(undone["page"], 1);
    assert_eq!(h.list(doc, 1)["objects"][2]["text"], "Hello World");
    let history = h.history(doc);
    assert_eq!(history["steps"].as_array().map(Vec::len), Some(0));
    assert_eq!(history["redo"].as_array().map(Vec::len), Some(1));
    h.ok("redo", json!({"doc": doc}));
    assert_eq!(h.list(doc, 1)["objects"][2]["text"], "Changed");
    // nothing more to redo, and a new edit clears the redo stack
    assert_eq!(
        h.err("redo", json!({"doc": doc}))["code"],
        "invalid_argument"
    );
    h.ok("undo", json!({"doc": doc}));
    let v = h.version(doc, 1);
    h.ok("set_opacity", with(at(doc, v, 0), json!({"alpha": 0.5})));
    assert_eq!(h.history(doc)["redo"].as_array().map(Vec::len), Some(0));
    // errors: no such object, not text, a bad document
    let v = h.version(doc, 1);
    assert_eq!(
        h.err("edit_text", with(at(doc, v, 99), json!({"text": "x"})))["code"],
        "not_found"
    );
    assert_eq!(
        h.err("edit_text", with(at(doc, v, 0), json!({"text": "x"})))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("edit_text", with(at(77, v, 2), json!({"text": "x"})))["code"],
        "not_found"
    );
    // the failed calls changed nothing
    assert_eq!(h.version(doc, 1), v);
}

#[test]
fn the_saved_content_is_what_the_program_s_own_core_makes() {
    pdfium!();
    let mut h = Harness::new("core", true);
    let bytes = two_pages();
    let doc = h.open("a.pdf", &bytes);
    let v = h.version(doc, 1);
    h.ok("edit_text", with(at(doc, v, 2), json!({"text": "Changed"})));
    h.ok("save_as", json!({"doc": doc, "path": "out.pdf"}));
    // the same edit, made straight on the document layer as the window program makes it
    let mut direct = Document::open(&PdfWorkspace::new(), &bytes).expect("opens");
    direct
        .edit(0, |editor| {
            editor.edit_text(2, &TextEdit::new().with_text("Changed"))
        })
        .expect("the edit works");
    let expected = direct.editor(0).expect("page").data().to_vec();
    assert_eq!(content_of(&h.read("out.pdf"), 0), expected);
}

#[test]
fn move_object_moves_by_offset_or_by_matrix() {
    pdfium!();
    let mut h = Harness::new("move", false);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    h.ok(
        "move_object",
        with(at(doc, v, 0), json!({"dx_pt": 10.0, "dy_pt": -5.0})),
    );
    let listed = h.list(doc, 1);
    let bbox = &listed["objects"][0]["bbox"];
    assert!(
        (bbox["left_pt"].as_f64().expect("left") - 20.0).abs() < 0.5,
        "{bbox}"
    );
    assert!(
        (bbox["bottom_pt"].as_f64().expect("bottom") - 5.0).abs() < 0.5,
        "{bbox}"
    );
    let v = listed["page_version"].as_u64().expect("version");
    h.ok(
        "move_object",
        with(at(doc, v, 0), json!({"matrix": [1, 0, 0, 1, 0, 20]})),
    );
    let bbox = h.list(doc, 1)["objects"][0]["bbox"].clone();
    assert!(
        (bbox["bottom_pt"].as_f64().expect("bottom") - 25.0).abs() < 0.5,
        "{bbox}"
    );
    // text moves too
    let v = h.version(doc, 1);
    h.ok("move_object", with(at(doc, v, 2), json!({"dx_pt": 30.0})));
    let moved = h.list(doc, 1)["objects"][2]["bbox"]["left_pt"]
        .as_f64()
        .expect("left");
    assert!((moved - 50.0).abs() < 1.0, "{moved}");
    // exactly one way
    let v = h.version(doc, 1);
    for arguments in [
        json!({}),
        json!({"dx_pt": 1, "matrix": [1, 0, 0, 1, 0, 0]}),
        json!({"dx_pt": 1.0e30}),
        json!({"matrix": [1, 0, 0, 1, 0, 1.0e30]}),
    ] {
        let error = h.err("move_object", with(at(doc, v, 0), arguments));
        assert_eq!(error["code"], "invalid_argument");
    }
    assert_eq!(h.version(doc, 1), v);
}

#[test]
fn set_style_and_opacity_change_what_list_objects_shows() {
    pdfium!();
    let mut h = Harness::new("style", true);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    h.ok("set_style", with(at(doc, v, 0), json!({"fill": [0, 1, 0]})));
    let v = h.version(doc, 1);
    h.ok(
        "set_style",
        with(
            at(doc, v, 1),
            json!({"stroke": [1, 0, 1], "line_width_pt": 3.0}),
        ),
    );
    let v = h.version(doc, 1);
    h.ok("set_style", with(at(doc, v, 2), json!({"fill": [0, 0, 1]})));
    let listed = h.list(doc, 1);
    assert_eq!(listed["objects"][0]["fill"], json!([0.0, 1.0, 0.0]));
    assert_eq!(listed["objects"][1]["stroke"], json!([1.0, 0.0, 1.0]));
    assert_eq!(listed["objects"][2]["fill"], json!([0.0, 0.0, 1.0]));
    let v = listed["page_version"].as_u64().expect("version");
    let detail = h.ok("get_object", at(doc, v, 1));
    assert_eq!(detail["line_width_pt"], 3.0);
    // refused: nothing to set, a bad colour, a line width on text
    for (index, arguments) in [
        (0, json!({})),
        (0, json!({"fill": [2, 0, 0]})),
        (0, json!({"fill": [0, 0]})),
        (2, json!({"line_width_pt": 2.0})),
        (0, json!({"line_width_pt": -1.0})),
    ] {
        let error = h.err("set_style", with(at(doc, v, index), arguments));
        assert_eq!(error["code"], "invalid_argument", "{error}");
    }
    // opacity of a path, and of text (which needs the two gs of invariant 3)
    h.ok("set_opacity", with(at(doc, v, 0), json!({"alpha": 0.5})));
    let v = h.version(doc, 1);
    h.ok("set_opacity", with(at(doc, v, 2), json!({"alpha": 0.25})));
    let listed = h.list(doc, 1);
    assert_eq!(listed["objects"][0]["opacity"], 0.5);
    assert_eq!(listed["objects"][2]["opacity"], 0.25);
    assert_eq!(listed["editable"], true);
    let v = listed["page_version"].as_u64().expect("version");
    for alpha in [json!(1.5), json!(-0.1)] {
        let error = h.err("set_opacity", with(at(doc, v, 0), json!({"alpha": alpha})));
        assert_eq!(error["code"], "invalid_argument");
    }
    h.ok("save_as", json!({"doc": doc, "path": "out.pdf"}));
    let content = String::from_utf8_lossy(&content_of(&h.read("out.pdf"), 0)).into_owned();
    // the text is not wrapped in q/Q: its opacity is set before and put back after it
    let text_at = content
        .find("(Hello World)")
        .expect("the text is still there");
    let (before, after) = content.split_at(text_at);
    assert!(
        before.rfind(" gs").is_some() && after.contains(" gs"),
        "{content}"
    );
    assert!(
        !before[before.rfind("BT").unwrap_or(0)..].contains(" q "),
        "{content}"
    );
}

#[test]
fn delete_object_removes_it_and_shifts_the_rest() {
    pdfium!();
    let mut h = Harness::new("delete", false);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    let reply = h.ok("delete_object", at(doc, v, 0));
    assert_eq!(reply, json!({"page_version": v + 1}));
    let listed = h.list(doc, 1);
    assert_eq!(object_kind_names(&listed), ["path", "text"]);
    assert_eq!(listed["editable"], true);
    h.ok("undo", json!({"doc": doc}));
    assert_eq!(object_kind_names(&h.list(doc, 1)), ["path", "path", "text"]);
}

#[test]
fn adding_objects_puts_them_on_top_and_answers_their_index() {
    pdfium!();
    let mut h = Harness::new("add", true);
    h.write("f.ttf", &font_file());
    h.write("p.png", &small_png());
    let doc = h.open("a.pdf", &two_pages());
    let page = |h: &mut Harness| h.version(doc, 1);
    // text
    let v = page(&mut h);
    let reply = h.ok(
        "add_text",
        json!({"doc": doc, "page": 1, "x_pt": 20, "y_pt": 20, "text": "AB", "font": "f.ttf",
               "size_pt": 12, "colour": [1, 0, 0]}),
    );
    assert_eq!(reply, json!({"page_version": v + 1, "index": 3}));
    // line
    let v = page(&mut h);
    let reply = h.ok(
        "add_line",
        json!({"doc": doc, "page": 1, "from": {"x_pt": 5, "y_pt": 5}, "to": {"x_pt": 90, "y_pt": 90},
               "stroke": [0, 0, 1], "width_pt": 2}),
    );
    assert_eq!(reply, json!({"page_version": v + 1, "index": 4}));
    // rectangle: fill only, then stroke by default
    let v = page(&mut h);
    let reply = h.ok(
        "add_rectangle",
        json!({"doc": doc, "page": 1,
               "rect": {"left_pt": 100, "bottom_pt": 20, "right_pt": 150, "top_pt": 40},
               "fill": [0, 1, 0]}),
    );
    assert_eq!(reply, json!({"page_version": v + 1, "index": 5}));
    let reply = h.ok(
        "add_rectangle",
        json!({"doc": doc, "page": 1,
               "rect": {"left_pt": 160, "bottom_pt": 20, "right_pt": 190, "top_pt": 40}}),
    );
    assert_eq!(reply["index"], 6);
    // image
    let reply = h.ok(
        "add_image",
        json!({"doc": doc, "page": 1, "path": "p.png",
               "rect": {"left_pt": 110, "bottom_pt": 50, "right_pt": 140, "top_pt": 90}}),
    );
    assert_eq!(reply["index"], 7);
    let listed = h.list(doc, 1);
    assert_eq!(listed["editable"], true);
    assert_eq!(
        object_kind_names(&listed),
        [
            "path", "path", "text", "text", "path", "path", "path", "image"
        ]
    );
    assert_eq!(listed["objects"][3]["text"], "AB");
    assert_eq!(listed["objects"][3]["fill"], json!([1.0, 0.0, 0.0]));
    assert_eq!(listed["objects"][5]["fill"], json!([0.0, 1.0, 0.0]));
    let image = &listed["objects"][7]["bbox"];
    assert!(
        (image["left_pt"].as_f64().expect("left") - 110.0).abs() < 1.0,
        "{image}"
    );
    assert!(
        (image["top_pt"].as_f64().expect("top") - 90.0).abs() < 1.0,
        "{image}"
    );
    assert!(
        (image["right_pt"].as_f64().expect("right") - 140.0).abs() < 1.0,
        "{image}"
    );
    // the order PDFium has is the order the interpreter has, after saving too
    h.ok("save_as", json!({"doc": doc, "path": "out.pdf"}));
    let kinds = kinds_of(&h.read("out.pdf"), 0);
    assert_eq!(kinds.len(), 8);
    assert_eq!(kinds[7], Kind::Image);
    // refused
    let refused = [
        // no glyph, no such font, no text, a size out of range
        (
            "add_text",
            json!({"x_pt": 1, "y_pt": 1, "text": "Z", "font": "f.ttf", "size_pt": 12}),
            "font_missing_glyph",
        ),
        (
            "add_text",
            json!({"x_pt": 1, "y_pt": 1, "text": "A", "font": "no-such-font-xyz", "size_pt": 12}),
            "not_found",
        ),
        (
            "add_text",
            json!({"x_pt": 1, "y_pt": 1, "text": "  ", "font": "f.ttf", "size_pt": 12}),
            "invalid_argument",
        ),
        (
            "add_text",
            json!({"x_pt": 1, "y_pt": 1, "text": "A", "font": "f.ttf", "size_pt": 0}),
            "invalid_argument",
        ),
        (
            "add_text",
            json!({"x_pt": 1e30, "y_pt": 1, "text": "A", "font": "f.ttf", "size_pt": 12}),
            "invalid_argument",
        ),
        // a line of one point is not an object (invariant 2)
        (
            "add_line",
            json!({"from": {"x_pt": 5, "y_pt": 5}, "to": {"x_pt": 5, "y_pt": 5}}),
            "invalid_argument",
        ),
        (
            "add_rectangle",
            json!({"rect": {"left_pt": 5, "bottom_pt": 5, "right_pt": 5, "top_pt": 5}}),
            "invalid_argument",
        ),
        (
            "add_rectangle",
            json!({"rect": {"left_pt": 5, "bottom_pt": 5, "right_pt": 9, "top_pt": 9}, "fill": [0, 0, 7]}),
            "invalid_argument",
        ),
        (
            "add_image",
            json!({"path": "missing.png", "rect": {"left_pt": 0, "bottom_pt": 0, "right_pt": 9, "top_pt": 9}}),
            "not_found",
        ),
        (
            "add_image",
            json!({"path": "f.ttf", "rect": {"left_pt": 0, "bottom_pt": 0, "right_pt": 9, "top_pt": 9}}),
            "invalid_argument",
        ),
        (
            "add_image",
            json!({"path": "p.png", "rect": {"left_pt": 0, "bottom_pt": 0, "right_pt": 0, "top_pt": 9}}),
            "invalid_argument",
        ),
    ];
    let v = page(&mut h);
    for (tool, arguments, code) in refused {
        let error = h.err(tool, with(json!({"doc": doc, "page": 1}), arguments));
        assert_eq!(error["code"], code, "{tool}: {error}");
    }
    assert_eq!(page(&mut h), v, "a refused call changes nothing");
    // a font outside the roots is refused
    let outside = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-edit-outside-font.ttf");
    std::fs::write(&outside, font_file()).expect("written");
    let error = h.err(
        "add_text",
        json!({"doc": doc, "page": 1, "x_pt": 1, "y_pt": 1, "text": "A",
               "font": outside.display().to_string(), "size_pt": 12}),
    );
    assert_eq!(error["code"], "path_outside_root");
}

/// Base64 (RFC 4648) for the tests.
fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(ABC[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn add_image_takes_base64_data_and_undo_takes_it_back() {
    pdfium!();
    let mut h = Harness::new("add-data", true);
    let doc = h.open("a.pdf", &two_pages());
    let rect = json!({"left_pt": 110, "bottom_pt": 50, "right_pt": 140, "top_pt": 90});
    let before = h.list(doc, 1)["objects"].as_array().expect("objects").len();
    // a dry run leaves the page alone
    let v = h.version(doc, 1);
    h.ok(
        "add_image",
        json!({"doc": doc, "page": 1, "data": base64(&small_png()), "rect": rect, "dry_run": true}),
    );
    assert_eq!(h.version(doc, 1), v);
    let reply = h.ok(
        "add_image",
        json!({"doc": doc, "page": 1, "data": base64(&small_png()), "rect": rect}),
    );
    let index = reply["index"].as_u64().expect("index");
    assert_eq!(index as usize, before);
    let v = reply["page_version"].as_u64().expect("version");
    let detail = h.ok("get_object", at(doc, v, index));
    assert_eq!(detail["kind"], "image", "{detail}");
    h.ok("undo", json!({"doc": doc}));
    let listed = h.list(doc, 1);
    assert_eq!(listed["objects"].as_array().expect("objects").len(), before);
    // refused: both, neither, not base64, not a picture, a broken picture, too big
    let png = small_png();
    h.write("p.png", &png);
    let mut huge = b"\x89PNG\r\n\x1a\n".to_vec();
    huge.resize(8 * 1024 * 1024 + 3, 0);
    let refused = [
        (
            json!({"path": "p.png", "data": base64(&png)}),
            "invalid_argument",
        ),
        (json!({}), "invalid_argument"),
        (json!({"data": "not base64!"}), "invalid_argument"),
        (json!({"data": "QUJD="}), "invalid_argument"),
        (json!({"data": base64(b"GIF89a....")}), "invalid_argument"),
        (json!({"data": base64(&png[..20])}), "invalid_argument"),
        (json!({"data": base64(&huge)}), "limit_exceeded"),
    ];
    for (more, code) in refused {
        let arguments = with(json!({"doc": doc, "page": 1, "rect": rect}), more.clone());
        let error = h.err("add_image", arguments);
        assert_eq!(error["code"], code, "{more}: {error}");
    }
    assert_eq!(
        h.list(doc, 1)["objects"].as_array().expect("objects").len(),
        before
    );
}

#[test]
fn a_page_the_interpreter_cannot_read_is_read_only() {
    pdfium!();
    let mut h = Harness::new("readonly", false);
    let junk = "BT BT (((( Tj ET q q q Q Q Q Q Q 1 2 re ] >> << /F9 99 Tf <zz> TJ\n\x00\x01 Do";
    let doc = h.open("junk.pdf", &pdf_of(&[junk, PAGE_TWO]));
    let listed = h.list(doc, 1);
    if listed["editable"] == true {
        eprintln!("die Seite ist hier bearbeitbar, der Test hat nichts zu pruefen");
        return;
    }
    let v = listed["page_version"].as_u64().expect("version");
    assert_eq!(
        h.err("delete_object", at(doc, v, 0))["code"],
        "read_only_page"
    );
    assert_eq!(
        h.err(
            "add_line",
            json!({"doc": doc, "page": 1, "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 9, "y_pt": 9}})
        )["code"],
        "read_only_page"
    );
    // the other page is fine, and a page tool works on the damaged one
    let v2 = h.ok("list_objects", json!({"doc": doc, "page": 2}))["page_version"]
        .as_u64()
        .expect("version");
    h.ok(
        "delete_object",
        json!({"doc": doc, "page": 2, "page_version": v2, "index": 0}),
    );
    h.ok(
        "rotate_pages",
        json!({"doc": doc, "pages": [1], "degrees": 90}),
    );
}

// --------------------------------------------------------------------- dry runs

#[test]
fn a_dry_run_changes_neither_the_document_nor_its_undo_stack() {
    pdfium!();
    type Make = Box<dyn Fn(u64, u64) -> Value>;
    let cases: Vec<(&str, Make)> = vec![
        (
            "edit_text",
            Box::new(|d, v| with(at(d, v, 2), json!({"text": "Dry"}))),
        ),
        (
            "move_object",
            Box::new(|d, v| with(at(d, v, 0), json!({"dx_pt": 7}))),
        ),
        (
            "set_style",
            Box::new(|d, v| with(at(d, v, 0), json!({"fill": [0, 1, 1]}))),
        ),
        (
            "set_opacity",
            Box::new(|d, v| with(at(d, v, 2), json!({"alpha": 0.1}))),
        ),
        ("delete_object", Box::new(|d, v| at(d, v, 1))),
        (
            "add_text",
            Box::new(
                |d, _| json!({"doc": d, "page": 1, "x_pt": 20, "y_pt": 20, "text": "AB", "font": "f.ttf", "size_pt": 12}),
            ),
        ),
        (
            "add_line",
            Box::new(
                |d, _| json!({"doc": d, "page": 1, "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 9, "y_pt": 9}}),
            ),
        ),
        (
            "add_rectangle",
            Box::new(
                |d, _| json!({"doc": d, "page": 1, "rect": {"left_pt": 1, "bottom_pt": 1, "right_pt": 9, "top_pt": 9}}),
            ),
        ),
        (
            "add_image",
            Box::new(|d, _| {
                json!({"doc": d, "page": 1, "path": "p.png",
                       "rect": {"left_pt": 10, "bottom_pt": 50, "right_pt": 40, "top_pt": 90}})
            }),
        ),
    ];
    for (tool, arguments) in cases {
        let mut h = Harness::new(&format!("dry-{tool}"), true);
        h.write("f.ttf", &font_file());
        h.write("p.png", &small_png());
        let doc = h.open("a.pdf", &two_pages());
        // a step on the stack and one on the redo stack
        let v = h.version(doc, 1);
        h.ok("set_opacity", with(at(doc, v, 0), json!({"alpha": 0.5})));
        let v = h.version(doc, 1);
        h.ok("set_opacity", with(at(doc, v, 0), json!({"alpha": 0.75})));
        h.ok("undo", json!({"doc": doc}));
        h.ok("save_as", json!({"doc": doc, "path": "before.pdf"}));
        let v = h.version(doc, 1);
        let history = h.history(doc);
        let list = h.list(doc, 1);
        let info = h.info(doc);
        assert_eq!(info["dirty"], false);
        let before = h.read("before.pdf");

        let dry = h.ok(tool, with(arguments(doc, v), json!({"dry_run": true})));
        assert_eq!(dry["dry_run"], true, "{tool}");
        assert_eq!(
            dry["page_version"],
            v + 1,
            "{tool}: what a real run would give"
        );
        assert_eq!(h.history(doc), history, "{tool}: the undo and redo stacks");
        assert_eq!(h.list(doc, 1), list, "{tool}: the page");
        assert_eq!(
            h.info(doc),
            info,
            "{tool}: the document (dirty flag, epoch)"
        );
        h.ok("save_as", json!({"doc": doc, "path": "after.pdf"}));
        assert_eq!(
            objects_of(&h.read("after.pdf")),
            objects_of(&before),
            "{tool}: the objects of the file (a dry run leaves no orphan font, picture or state)"
        );
        // redo still works: the redo stack was not touched
        h.ok("redo", json!({"doc": doc}));
        h.ok("undo", json!({"doc": doc}));
        // the real run gives what the dry run said
        let v = h.version(doc, 1);
        let real = h.ok(tool, arguments(doc, v));
        assert_eq!(real["page_version"], v + 1, "{tool}");
        assert_eq!(real.get("index"), dry.get("index"), "{tool}");
    }
}

#[test]
fn render_true_answers_with_a_picture_of_the_page_after_the_change() {
    pdfium!();
    let mut h = Harness::new("render", false);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    let before = h.call("render_page", json!({"doc": doc, "page": 1, "scale": 1.0}));
    let result = h.call(
        "move_object",
        with(
            at(doc, v, 0),
            json!({"dx_pt": 100, "dry_run": true, "render": true, "scale": 1.0}),
        ),
    );
    assert!(result.get("isError").is_none(), "{result}");
    assert_eq!(result["content"][0]["type"], "image");
    let meta: Value =
        serde_json::from_str(result["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    assert_eq!(meta["dry_run"], true);
    assert_eq!(meta["page_version"], v + 1);
    assert_eq!(meta["width_px"], 200);
    assert_ne!(
        result["content"][0]["data"], before["content"][0]["data"],
        "the square moved in the picture"
    );
    // a dry run left the page as it was
    let after = h.call("render_page", json!({"doc": doc, "page": 1, "scale": 1.0}));
    assert_eq!(after["content"][0]["data"], before["content"][0]["data"]);
    assert_eq!(h.version(doc, 1), v);
    // a real run with a picture is a real run
    let real = h.call(
        "move_object",
        with(
            at(doc, v, 0),
            json!({"dx_pt": 100, "render": true, "scale": 1.0}),
        ),
    );
    assert_eq!(real["content"][0]["data"], result["content"][0]["data"]);
    assert_eq!(h.version(doc, 1), v + 1);
    // a picture needs the scale to be a number above 0
    let v = h.version(doc, 1);
    let error = h.err(
        "move_object",
        with(
            at(doc, v, 0),
            json!({"dx_pt": 1, "render": true, "scale": 0}),
        ),
    );
    assert_eq!(error["code"], "invalid_argument");
    assert_eq!(h.version(doc, 1), v);
}

// --------------------------------------------------------------------- pages

#[test]
fn page_tools_answer_the_epoch_and_make_every_address_stale() {
    pdfium!();
    let mut h = Harness::new("pages", true);
    h.write("other.pdf", &pdf_of(&[PAGE_TWO, PAGE_TWO, PAGE_ONE]));
    let doc = h.open("a.pdf", &two_pages());
    let epoch = |h: &mut Harness| h.info(doc)["epoch"].as_u64().expect("epoch");
    let pages = |h: &mut Harness| h.info(doc)["pages"].as_u64().expect("pages");
    let mut last = epoch(&mut h);

    // an address taken now dies with every page operation
    let v = h.version(doc, 1);
    let stale_probe = |h: &mut Harness, v: u64| {
        let error = h.err("get_object", at(doc, v, 2));
        assert_eq!(error["code"], "stale", "{error}");
        assert!(error["current_page_version"].as_u64().expect("current") > v);
    };

    let reply = h.ok(
        "insert_pages",
        json!({"doc": doc, "at": 2, "size": "A4", "count": 2}),
    );
    assert!(reply["epoch"].as_u64().expect("epoch") > last);
    assert_eq!(
        reply.as_object().map(|o| o.len()),
        Some(1),
        "quiet: only the epoch"
    );
    last = epoch(&mut h);
    assert_eq!(pages(&mut h), 4);
    stale_probe(&mut h, v);
    let sizes = h.info(doc)["page_sizes"].clone();
    assert!(
        (sizes[1]["width_mm"].as_f64().expect("w") - 210.0).abs() < 0.5,
        "{sizes}"
    );
    // the first page is as it was, the second old page is now the fourth
    assert_eq!(object_kind_names(&h.list(doc, 1)), ["path", "path", "text"]);
    assert_eq!(h.list(doc, 4)["objects"][0]["text"], "Second page");
    assert_eq!(
        h.err(
            "insert_pages",
            json!({"doc": doc, "at": 9, "size": "A4", "count": 1})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "insert_pages",
            json!({"doc": doc, "at": 1, "size": "A4", "count": 0})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "insert_pages",
            json!({"doc": doc, "at": 1, "size": "A4", "count": 5000})
        )["code"],
        "limit_exceeded"
    );

    // delete: at least one page stays
    h.ok("delete_pages", json!({"doc": doc, "pages": [2, 3, 3]}));
    assert_eq!(pages(&mut h), 2);
    assert!(epoch(&mut h) > last);
    last = epoch(&mut h);
    assert_eq!(
        h.err("delete_pages", json!({"doc": doc, "pages": [1, 2]}))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("delete_pages", json!({"doc": doc, "pages": []}))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("delete_pages", json!({"doc": doc, "pages": [3]}))["code"],
        "invalid_argument"
    );
    assert_eq!(pages(&mut h), 2);

    // import page 3 of another file in front
    h.ok(
        "import_pages",
        json!({"doc": doc, "at": 1, "path": "other.pdf", "pages": [3]}),
    );
    assert_eq!(pages(&mut h), 3);
    assert_eq!(object_kind_names(&h.list(doc, 1)), ["path", "path", "text"]);
    h.ok(
        "import_pages",
        json!({"doc": doc, "at": 4, "path": "other.pdf"}),
    );
    assert_eq!(pages(&mut h), 6);
    assert_eq!(
        h.err(
            "import_pages",
            json!({"doc": doc, "at": 1, "path": "other.pdf", "pages": [9]})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "import_pages",
            json!({"doc": doc, "at": 1, "path": "other.pdf", "pages": [0]})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "import_pages",
            json!({"doc": doc, "at": 1, "path": "nope.pdf"})
        )["code"],
        "not_found"
    );
    h.ok("delete_pages", json!({"doc": doc, "pages": [4, 5, 6]}));
    assert_eq!(pages(&mut h), 3);
    last = epoch(&mut h).max(last);

    // duplicate and move
    h.ok("duplicate_page", json!({"doc": doc, "page": 1}));
    assert_eq!(pages(&mut h), 4);
    assert_eq!(object_kind_names(&h.list(doc, 2)), ["path", "path", "text"]);
    h.ok("move_page", json!({"doc": doc, "page": 4, "to": 1}));
    assert_eq!(h.list(doc, 1)["objects"][0]["text"], "Second page");
    assert_eq!(
        h.err("move_page", json!({"doc": doc, "page": 4, "to": 9}))["code"],
        "invalid_argument"
    );
    assert!(epoch(&mut h) > last);

    // rotation: a multiple of 90, else invalid_argument and nothing changes
    let before = epoch(&mut h);
    for degrees in [45, 91, i64::MAX, i64::MIN] {
        let error = h.err(
            "rotate_pages",
            json!({"doc": doc, "pages": [1], "degrees": degrees}),
        );
        assert_eq!(error["code"], "invalid_argument", "{degrees}");
    }
    assert_eq!(epoch(&mut h), before);
    h.ok(
        "rotate_pages",
        json!({"doc": doc, "pages": [1, 2], "degrees": 90}),
    );
    let sizes = h.info(doc)["page_sizes"].clone();
    assert_eq!(sizes[0]["rotation_deg"], 90);
    assert_eq!(sizes[1]["rotation_deg"], 90);
    assert_eq!(sizes[2]["rotation_deg"], 0);
    // a turned page still lists its objects, in the same order
    assert_eq!(object_kind_names(&h.list(doc, 2)), ["path", "path", "text"]);
    h.ok(
        "rotate_pages",
        json!({"doc": doc, "pages": [1, 2], "degrees": -90}),
    );

    // page setup and layout
    h.ok(
        "page_setup",
        json!({"doc": doc, "pages": [3], "width_mm": 100, "height_mm": 50}),
    );
    let size = h.info(doc)["page_sizes"][2].clone();
    assert!(
        (size["width_mm"].as_f64().expect("w") - 100.0).abs() < 0.1,
        "{size}"
    );
    assert!(
        (size["height_mm"].as_f64().expect("h") - 50.0).abs() < 0.1,
        "{size}"
    );
    for arguments in [
        json!({"doc": doc, "pages": [3], "width_mm": 100}),
        json!({"doc": doc, "pages": [3]}),
        json!({"doc": doc, "pages": [3], "width_mm": 0, "height_mm": 5}),
        json!({"doc": doc, "pages": [3], "rotation_deg": 45}),
    ] {
        assert_eq!(h.err("page_setup", arguments)["code"], "invalid_argument");
    }
    h.ok(
        "layout",
        json!({"doc": doc, "pages": [3],
               "media": {"left_pt": 0, "bottom_pt": 0, "right_pt": 300, "top_pt": 300}, "rotation_deg": 180}),
    );
    let size = h.info(doc)["page_sizes"][2].clone();
    assert!(
        (size["width_mm"].as_f64().expect("w") - 300.0 * 25.4 / 72.0).abs() < 0.1,
        "{size}"
    );
    assert_eq!(size["rotation_deg"], 180);
    let error = h.err(
        "layout",
        json!({"doc": doc, "pages": [3],
               "media": {"left_pt": 0, "bottom_pt": 0, "right_pt": 0, "top_pt": 300}}),
    );
    assert_eq!(error["code"], "invalid_argument");

    // information fields
    h.ok(
        "set_info",
        json!({"doc": doc, "fields": {"title": "Title two", "author": "Me"}}),
    );
    let info = h.info(doc);
    assert_eq!(info["info"]["title"]["text"], "Title two");
    assert_eq!(info["info"]["author"]["text"], "Me");
    h.ok("set_info", json!({"doc": doc, "fields": {"author": ""}}));
    assert!(h.info(doc)["info"].get("author").is_none());
    assert_eq!(
        h.err("set_info", json!({"doc": doc, "fields": {}}))["code"],
        "invalid_argument"
    );

    // every one of them is a step of the shared undo stack, and undo takes them back
    let steps = h.history(doc)["steps"].as_array().cloned().expect("steps");
    assert!(steps.iter().all(|step| step["by"] == "ai"));
    let labels: Vec<&str> = steps
        .iter()
        .map(|s| s["label"].as_str().expect("label"))
        .collect();
    assert!(
        labels.contains(&"insert_pages") && labels.contains(&"set_info"),
        "{labels:?}"
    );
    let epoch_before = epoch(&mut h);
    h.ok("undo", json!({"doc": doc}));
    assert!(
        epoch(&mut h) > epoch_before,
        "undoing a page operation is one too"
    );
    assert!(h.info(doc)["info"]["author"]["text"] == "Me");
}

#[test]
fn an_object_edit_after_a_page_operation_needs_a_fresh_address() {
    pdfium!();
    let mut h = Harness::new("after-pageop", false);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    h.ok("duplicate_page", json!({"doc": doc, "page": 2}));
    let error = h.err("delete_object", at(doc, v, 0));
    assert_eq!(error["code"], "stale");
    let fresh = h.version(doc, 1);
    assert_ne!(fresh, v);
    h.ok("delete_object", at(doc, fresh, 0));
}

// --------------------------------------------------------------------- writing

#[test]
fn nothing_is_written_without_allow_write() {
    pdfium!();
    let mut h = Harness::new("denied", false);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    h.ok("delete_object", at(doc, v, 0));
    let original = h.read("a.pdf");
    for (tool, arguments) in [
        ("save", json!({"doc": doc})),
        ("save_as", json!({"doc": doc, "path": "new.pdf"})),
        (
            "save_as",
            json!({"doc": doc, "path": "a.pdf", "overwrite": true}),
        ),
        (
            "export_pages",
            json!({"doc": doc, "pages": [1], "path": "new.pdf"}),
        ),
    ] {
        let error = h.err(tool, arguments);
        assert_eq!(error["code"], "denied_by_user", "{tool}: {error}");
        assert!(
            error["hint"]
                .as_str()
                .expect("hint")
                .contains("--allow-write")
        );
    }
    assert!(!h.root.join("new.pdf").exists());
    assert_eq!(h.read("a.pdf"), original);
    assert!(h.dirty(doc), "still unsaved");
    // closing says so, and discard closes
    assert_eq!(
        h.err("close_document", json!({"doc": doc}))["code"],
        "unsaved"
    );
    h.ok("close_document", json!({"doc": doc, "discard": true}));
}

#[test]
fn save_as_and_save_write_below_the_roots_and_clear_the_dirty_flag() {
    pdfium!();
    let mut h = Harness::new("saving", true);
    let doc = h.open("a.pdf", &two_pages());
    let v = h.version(doc, 1);
    h.ok("edit_text", with(at(doc, v, 2), json!({"text": "Changed"})));
    assert!(h.dirty(doc));

    // refused: outside the roots, not a .pdf, no such folder, a folder, no name
    let outside = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-edit-outside.pdf");
    for (path, code) in [
        (outside.display().to_string(), "path_outside_root"),
        ("../up.pdf".to_owned(), "path_outside_root"),
        ("a.txt".to_owned(), "invalid_argument"),
        ("noplace/a.pdf".to_owned(), "not_found"),
        (String::new(), "invalid_argument"),
    ] {
        let error = h.err(
            "save_as",
            json!({"doc": doc, "path": path, "overwrite": true}),
        );
        assert_eq!(error["code"], code, "{path:?}: {error}");
    }
    assert!(!outside.exists());
    assert!(h.dirty(doc), "a refused save changes nothing");

    h.ok("save_as", json!({"doc": doc, "path": "new.pdf"}));
    assert!(!h.dirty(doc));
    assert!(h.root.join("new.pdf").exists());
    // the document belongs to the new file now: list_documents says so
    let documents = h.ok("list_documents", json!({}));
    assert_eq!(documents["documents"][0]["name"], "new.pdf");

    // an existing file needs overwrite
    let existing = h.read("new.pdf");
    let error = h.err("save_as", json!({"doc": doc, "path": "new.pdf"}));
    assert_eq!(error["code"], "file_exists");
    let error = h.err("save_as", json!({"doc": doc, "path": "a.pdf"}));
    assert_eq!(error["code"], "file_exists");
    assert_eq!(h.read("new.pdf"), existing);
    h.ok(
        "save_as",
        json!({"doc": doc, "path": "new.pdf", "overwrite": true}),
    );

    // save goes back to the document's own file, and keeps the changes
    let v = h.version(doc, 1);
    h.ok("set_opacity", with(at(doc, v, 0), json!({"alpha": 0.5})));
    assert!(h.dirty(doc));
    h.ok("save", json!({"doc": doc}));
    assert!(!h.dirty(doc));
    // a document with no file yet cannot be saved, only saved as
    let fresh = h.ok("new_document", json!({"size": "A4", "pages": 1}))["doc"]
        .as_u64()
        .expect("doc");
    assert_eq!(
        h.err("save", json!({"doc": fresh}))["code"],
        "invalid_argument"
    );

    // reopen the written file: the change is there
    h.ok("close_document", json!({"doc": doc}));
    let again = h.ok("open_document", json!({"path": "new.pdf"}))["doc"]
        .as_u64()
        .expect("doc");
    let listed = h.list(again, 1);
    assert_eq!(listed["objects"][2]["text"], "Changed");
    assert_eq!(listed["objects"][0]["opacity"], 0.5);
    // the original file was never touched
    assert_eq!(h.read("a.pdf"), two_pages());
}

#[test]
fn export_pages_writes_a_new_file_and_leaves_the_document_alone() {
    pdfium!();
    let mut h = Harness::new("export", true);
    let doc = h.open("a.pdf", &two_pages());
    let version = h.version(doc, 2);
    let history = h.history(doc);
    h.ok(
        "export_pages",
        json!({"doc": doc, "pages": [2], "path": "p2.pdf"}),
    );
    assert_eq!(h.version(doc, 2), version);
    assert_eq!(h.history(doc), history);
    assert!(!h.dirty(doc));
    let other = h.ok("open_document", json!({"path": "p2.pdf"}))["doc"]
        .as_u64()
        .expect("doc");
    assert_eq!(h.info(other)["pages"], 1);
    assert_eq!(h.list(other, 1)["objects"][0]["text"], "Second page");
    assert_eq!(
        h.err(
            "export_pages",
            json!({"doc": doc, "pages": [2], "path": "p2.pdf"})
        )["code"],
        "file_exists"
    );
    h.ok(
        "export_pages",
        json!({"doc": doc, "pages": [1, 2], "path": "p2.pdf", "overwrite": true}),
    );
    // the document's own file is not a target
    assert_eq!(
        h.err(
            "export_pages",
            json!({"doc": doc, "pages": [1], "path": "a.pdf", "overwrite": true})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "export_pages",
            json!({"doc": doc, "pages": [5], "path": "x.pdf"})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "export_pages",
            json!({"doc": doc, "pages": [], "path": "x.pdf"})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err(
            "export_pages",
            json!({"doc": doc, "pages": [1], "path": "../x.pdf"})
        )["code"],
        "path_outside_root"
    );
}

// --------------------------------------------------------------------- hostile input

#[test]
fn hostile_arguments_give_errors_and_never_the_internal_one() {
    let mut h = Harness::new("hostile", true);
    h.write("f.ttf", &font_file());
    let doc = h.open("a.pdf", &two_pages());
    let big = json!(1.0e308);
    let cases = [
        (
            "edit_text",
            json!({"doc": doc, "page": u64::MAX, "page_version": 0, "index": 0, "text": "x"}),
        ),
        (
            "edit_text",
            json!({"doc": doc, "page": 1, "page_version": u64::MAX, "index": u64::MAX, "text": "x"}),
        ),
        (
            "move_object",
            json!({"doc": doc, "page": 1, "page_version": 0, "index": 0, "dx_pt": big}),
        ),
        (
            "set_opacity",
            json!({"doc": doc, "page": 1, "page_version": 0, "index": 0, "alpha": big}),
        ),
        (
            "add_text",
            json!({"doc": doc, "page": 1, "x_pt": 0, "y_pt": 0, "text": "A", "font": "f.ttf", "size_pt": big}),
        ),
        (
            "add_line",
            json!({"doc": doc, "page": 1, "from": {"x_pt": big, "y_pt": 0}, "to": {"x_pt": 1, "y_pt": 1}}),
        ),
        (
            "add_rectangle",
            json!({"doc": doc, "page": 0, "rect": {"left_pt": 0, "bottom_pt": 0, "right_pt": 1, "top_pt": 1}}),
        ),
        (
            "insert_pages",
            json!({"doc": doc, "at": u64::MAX, "size": "A4", "count": 1}),
        ),
        (
            "insert_pages",
            json!({"doc": doc, "at": 1, "size": "A4", "count": u64::MAX}),
        ),
        (
            "rotate_pages",
            json!({"doc": doc, "pages": [1], "degrees": i64::MAX}),
        ),
        (
            "rotate_pages",
            json!({"doc": doc, "pages": [u64::MAX], "degrees": 90}),
        ),
        (
            "page_setup",
            json!({"doc": doc, "pages": [1], "width_mm": big, "height_mm": big}),
        ),
        (
            "page_setup",
            json!({"doc": doc, "pages": [1], "rotation_deg": i64::MIN}),
        ),
        (
            "layout",
            json!({"doc": doc, "pages": [1], "media": {"left_pt": -1e308, "bottom_pt": 0, "right_pt": 1e308, "top_pt": 5}}),
        ),
        ("move_page", json!({"doc": doc, "page": 1, "to": u64::MAX})),
        ("delete_pages", json!({"doc": doc, "pages": [0]})),
        ("duplicate_page", json!({"doc": doc, "page": 0})),
        ("undo", json!({"doc": 12345})),
        ("history", json!({"doc": 12345})),
        ("save", json!({"doc": 12345})),
    ];
    for (tool, arguments) in cases {
        let result = h.call(tool, arguments);
        if result["isError"] == true {
            let error: Value =
                serde_json::from_str(result["content"][0]["text"].as_str().expect("text"))
                    .expect("JSON");
            assert_ne!(error["code"], "internal", "{tool}: {error}");
        }
    }
    // unknown fields are refused, not ignored
    assert_eq!(
        h.err(
            "edit_text",
            json!({"doc": doc, "page": 1, "page_version": 0, "index": 0, "text": "x", "bogus": 1})
        )["code"],
        "invalid_argument"
    );
    // and the server still works
    assert_eq!(h.ok("document_info", json!({"doc": doc}))["pages"], 2);
}

// --------------------------------------------------------------------- ocr_image

/// "HELLO HERO" as black dot-matrix capitals (5 x 7 dots, 8 pixels a dot) on white, as a PNG.
fn ocr_png() -> Vec<u8> {
    const GLYPHS: &[(char, [&str; 7])] = &[
        (
            'H',
            [
                "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
            ],
        ),
        (
            'E',
            [
                "#####", "#....", "#....", "####.", "#....", "#....", "#####",
            ],
        ),
        (
            'L',
            [
                "#....", "#....", "#....", "#....", "#....", "#....", "#####",
            ],
        ),
        (
            'O',
            [
                ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
            ],
        ),
        (
            'R',
            [
                "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
            ],
        ),
        (
            ' ',
            [
                ".....", ".....", ".....", ".....", ".....", ".....", ".....",
            ],
        ),
    ];
    let (text, scale, margin) = ("HELLO HERO", 8usize, 24usize);
    let width = margin * 2 + text.len() * 6 * scale;
    let height = margin * 2 + 7 * scale;
    let mut rgb = vec![255u8; width * height * 3];
    for (at, letter) in text.chars().enumerate() {
        let rows = GLYPHS
            .iter()
            .find(|(c, _)| *c == letter)
            .expect("a glyph")
            .1;
        for (row, line) in rows.iter().enumerate() {
            for (col, dot) in line.chars().enumerate() {
                if dot == '#' {
                    for y in 0..scale {
                        for x in 0..scale {
                            let px = margin + (at * 6 + col) * scale + x;
                            let py = margin + row * scale + y;
                            rgb[(py * width + px) * 3..][..3].copy_from_slice(&[0, 0, 0]);
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    writer.write_image_data(&rgb).expect("the pixels");
    writer.finish().expect("the end");
    out
}

#[test]
fn ocr_image_writes_the_text_of_an_image_as_one_undo_step() {
    pdfium!();
    let mut h = Harness::new("ocr", true);
    let font = ttf::ttf(&ttf::Builder {
        chars: "HELO R".chars().collect(),
        ..ttf::Builder::default()
    });
    h.write("f.ttf", &font);
    h.write("t.png", &ocr_png());
    let doc = h.open("a.pdf", &pdf_of(&["0 g 0 0 1 1 re f\n"]));
    h.ok(
        "add_image",
        json!({"doc": doc, "page": 1, "path": "t.png",
               "rect": {"left_pt": 10, "bottom_pt": 10, "right_pt": 190, "top_pt": 60}}),
    );
    let before = h.history(doc)["steps"].as_array().expect("steps").len();
    let v = h.version(doc, 1);
    let args = with(at(doc, v, 1), json!({"font": "f.ttf", "invisible": true}));
    let result = h.call("ocr_image", args);
    if result.get("isError").is_some() {
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        assert!(text.contains("unavailable"), "{result}");
        eprintln!("OCR atlandi: {text}");
        return;
    }
    let listed = h.list(doc, 1);
    let texts: Vec<String> = listed["objects"]
        .as_array()
        .expect("objects")
        .iter()
        .filter(|object| object["kind"] == "text")
        .map(|object| object["text"].as_str().unwrap_or_default().to_uppercase())
        .collect();
    eprintln!("OCR text objects: {texts:?}");
    assert!(texts.iter().any(|text| text.contains("HELLO")), "{texts:?}");
    let v = h.version(doc, 1);
    let detail = h.ok("get_object", at(doc, v, 2));
    assert_eq!(detail["render_mode"], 3, "{detail}");
    let after = h.history(doc)["steps"].as_array().expect("steps").len();
    assert_eq!(after, before + 1, "all lines are one undo step");
    // a rectangle is not an image
    let v = h.version(doc, 1);
    let refused = h.err("ocr_image", with(at(doc, v, 0), json!({"font": "f.ttf"})));
    assert_eq!(refused["code"], "invalid_argument", "{refused}");
}

/// A 40 x 20 blue JPEG.
fn small_jpeg() -> Vec<u8> {
    let rgb: Vec<u8> = (0..40 * 20).flat_map(|_| [0u8, 0, 255]).collect();
    pdftouch_pdf::encode_jpeg(40, 20, &rgb, 72.0, 90).expect("a JPEG")
}

#[test]
fn list_images_and_extract_image_small_and_original() {
    pdfium!();
    let mut h = Harness::new("images", false);
    let doc = h.open("a.pdf", &two_pages());
    assert_eq!(h.ok("list_images", json!({"doc": doc}))["total"], 0);
    let png_rect = json!({"left_pt": 110, "bottom_pt": 50, "right_pt": 182, "top_pt": 86});
    let jpeg_rect = json!({"left_pt": 10, "bottom_pt": 10, "right_pt": 50, "top_pt": 30});
    h.ok(
        "add_image",
        json!({"doc": doc, "page": 1, "data": base64(&small_png()), "rect": png_rect}),
    );
    h.ok(
        "add_image",
        json!({"doc": doc, "page": 2, "data": base64(&small_jpeg()), "rect": jpeg_rect}),
    );
    let list = h.ok("list_images", json!({"doc": doc}));
    assert_eq!(list["total"], 2, "{list}");
    let first = &list["images"][0];
    assert_eq!(first["page"], 1);
    assert_eq!(
        (
            first["pixel_width"].as_i64(),
            first["pixel_height"].as_i64()
        ),
        (Some(4), Some(4))
    );
    assert!(first["encoded_bytes"].as_u64().expect("bytes") > 0);
    assert!((first["bbox_pt"]["left_pt"].as_f64().expect("bbox") - 110.0).abs() < 1.0);
    let jpeg = list["images"][1].clone();
    assert_eq!(jpeg["filter"], "DCTDecode", "{jpeg}");
    // paging
    let one = h.ok("list_images", json!({"doc": doc, "offset": 1, "limit": 1}));
    assert_eq!(one["images"][0]["page"], 2);
    // small: 72 x 36 pt at 100 dpi is about 100 x 50 px
    let address = |row: &Value| json!({"doc": doc, "page": row["page"], "page_version": row["page_version"], "index": row["index"]});
    let small = h.call("extract_image", address(first));
    let meta: Value =
        serde_json::from_str(small["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    let width = meta["width_px"].as_u64().expect("width");
    assert!((95..=106).contains(&width), "{meta}");
    // original of a JPEG: the stored bytes
    let original = h.call("extract_image", {
        let mut a = address(&jpeg);
        a["original"] = json!(true);
        a
    });
    assert_eq!(
        original["content"][0]["mimeType"], "image/jpeg",
        "{original}"
    );
    let mut a = address(first);
    a["original"] = json!(true);
    let native = h.call("extract_image", a.clone());
    let meta: Value =
        serde_json::from_str(native["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    assert!(meta["width_px"].as_u64().expect("w") <= 16, "{meta}");
    // refused: original with dpi; not an image; stale
    a["dpi"] = json!(50);
    assert_eq!(h.err("extract_image", a)["code"], "invalid_argument");
    let text = json!({"doc": doc, "page": 1, "page_version": first["page_version"], "index": 0});
    assert_eq!(h.err("extract_image", text)["code"], "invalid_argument");
    let stale = json!({"doc": doc, "page": 1, "page_version": 999, "index": first["index"]});
    assert_eq!(h.err("extract_image", stale)["code"], "stale");
}

#[test]
fn move_object_takes_the_object_out_of_a_clip_that_only_framed_it() {
    pdfium!();
    let mut h = Harness::new("move-clip", false);
    let framed = "q 0 0 70 60 re W n 1 0 0 rg 10 10 20 20 re f 40 40 10 10 re f Q\n";
    let doc = h.open("a.pdf", &pdf_of(&[framed]));
    let v = h.version(doc, 1);
    let reply = h.ok("move_object", with(at(doc, v, 0), json!({"dx_pt": 100.0})));
    assert!(reply.get("index").is_none(), "it kept its place: {reply}");
    let v = reply["page_version"].as_u64().expect("version");
    let moved = h.ok("get_object", at(doc, v, 0));
    assert_eq!(moved["clips"], 0, "{moved}");
    assert_eq!(h.ok("get_object", at(doc, v, 1))["clips"], 1);
    // one step back, clip and all
    h.ok("undo", json!({"doc": doc}));
    let v = h.version(doc, 1);
    assert_eq!(h.ok("get_object", at(doc, v, 0))["clips"], 1);
}

#[test]
fn move_object_answers_the_new_index_of_an_object_drawn_again_on_top() {
    pdfium!();
    let mut h = Harness::new("move-top", false);
    // a surplus Q leaves no way to close the clip in place
    let page = "Q 0 0 70 60 re W n 1 0 0 rg 10 10 20 20 re f 40 40 10 10 re f\n";
    let doc = h.open("a.pdf", &pdf_of(&[page]));
    let v = h.version(doc, 1);
    let reply = h.ok("move_object", with(at(doc, v, 0), json!({"dx_pt": 100.0})));
    assert_eq!(reply["index"], 1, "{reply}");
    let v = reply["page_version"].as_u64().expect("version");
    let bbox = h.ok("get_object", at(doc, v, 1))["bbox"].clone();
    assert!(
        (bbox["left_pt"].as_f64().expect("left") - 110.0).abs() < 0.5,
        "{bbox}"
    );
}
