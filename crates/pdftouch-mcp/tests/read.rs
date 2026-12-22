//! The M2 read tools, end to end through `tools/call`: open, list, info, close, objects, text,
//! pictures. Every file is built here in code; nothing is read from outside the test folder.
//! Tests that need `pdfium.dll` say so and pass without it.

use std::io::Cursor;
use std::path::PathBuf;

use pdftouch_core::kinds::Kind;
use pdftouch_mcp::{Config, Server, handle_line, renderer_available};
use pdftouch_pdf::{PdfFile, PdfWorkspace};
use serde_json::{Value, json};

// --------------------------------------------------------------------- building files

const PAGE_ONE: &str = concat!(
    "1 0 0 rg 10 10 60 40 re f\n",
    "0 0 1 RG 100 10 m 150 60 l S\n",
    "0 g BT /F1 12 Tf 20 70 Td (Hello World) Tj ET\n",
);
const PAGE_TWO: &str = "BT /F1 12 Tf 20 70 Td (Second page) Tj ET\n";

/// A file of 200 x 100 pt pages with this content each, and a `/Title`.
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
    let mut info = Dictionary::new();
    info.set("Title", Object::string_literal("Secret Title"));
    let info_id = doc.add_object(Object::Dictionary(info));
    doc.trailer.set("Info", Object::Reference(info_id));
    let mut data = Vec::new();
    doc.save_to(&mut data).expect("the file is written");
    data
}

// --------------------------------------------------------------------- the harness

struct Harness {
    server: Server,
    root: PathBuf,
}

impl Harness {
    fn new(name: &str, redact: bool) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-read-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test folder is made");
        let config = Config::new(std::slice::from_ref(&root), redact).expect("the root exists");
        Self {
            server: Server::with_config(config),
            root,
        }
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.root.join(name), bytes).expect("the file is written");
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                             "params": {"name": tool, "arguments": arguments}});
        let reply = handle_line(&mut self.server, &request.to_string()).expect("a reply");
        let reply: Value = serde_json::from_str(&reply).expect("JSON");
        reply["result"].clone()
    }

    /// A successful call's structured data.
    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert!(result.get("isError").is_none(), "{tool}: {result}");
        result["structuredContent"].clone()
    }

    /// A failed call's error object.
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
}

fn two_pages() -> Vec<u8> {
    pdf_of(&[PAGE_ONE, PAGE_TWO])
}

macro_rules! pdfium {
    () => {
        if !renderer_available() {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
    };
}

fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for c in text.bytes() {
        if let Some(v) = value(c) {
            bits = (bits << 6) | u32::from(v);
            count += 6;
            if count >= 8 {
                count -= 8;
                out.push((bits >> count) as u8);
                bits &= (1 << count) - 1;
            }
        }
    }
    out
}

/// The PNG of an image reply, decoded: (width, height, RGB or RGBA bytes, has alpha).
fn decode_picture(result: &Value) -> (usize, usize, Vec<u8>, bool) {
    assert!(result.get("isError").is_none(), "{result}");
    assert_eq!(result["content"][0]["type"], "image");
    assert_eq!(result["content"][0]["mimeType"], "image/png");
    let png = base64_decode(result["content"][0]["data"].as_str().expect("data"));
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let decoder = png::Decoder::new(Cursor::new(png));
    let mut reader = decoder.read_info().expect("a PNG header");
    let mut buffer = vec![0; reader.output_buffer_size().expect("a size")];
    let frame = reader.next_frame(&mut buffer).expect("a PNG frame");
    buffer.truncate(frame.buffer_size());
    let alpha = frame.color_type == png::ColorType::Rgba;
    (frame.width as usize, frame.height as usize, buffer, alpha)
}

// --------------------------------------------------------------------- documents

#[test]
fn open_list_info_close() {
    let mut h = Harness::new("docs", false);
    let doc = h.open("a.pdf", &two_pages());
    assert_eq!(doc, 1);
    let list = h.ok("list_documents", json!({}));
    assert_eq!(list["documents"][0]["name"], "a.pdf");
    assert_eq!(list["documents"][0]["pages"], 2);
    assert_eq!(list["documents"][0]["dirty"], false);
    let info = h.ok("document_info", json!({"doc": doc}));
    assert_eq!(info["pages"], 2);
    assert_eq!(info["epoch"], 0);
    assert_eq!(info["info"]["title"]["text"], "Secret Title");
    let sizes = info["page_sizes"].as_array().expect("sizes");
    assert_eq!(sizes.len(), 2);
    assert_eq!(sizes[0]["page"], 1);
    let width = sizes[0]["width_mm"].as_f64().expect("mm");
    assert!((width - 200.0 * 25.4 / 72.0).abs() < 0.01, "{width}");
    h.ok("close_document", json!({"doc": doc}));
    assert_eq!(h.ok("list_documents", json!({}))["documents"], json!([]));
    assert_eq!(
        h.err("document_info", json!({"doc": doc}))["code"],
        "not_found"
    );
}

#[test]
fn opening_a_file_twice_gives_the_same_document() {
    let mut h = Harness::new("twice", false);
    let first = h.open("a.pdf", &two_pages());
    let again = h.ok("open_document", json!({"path": "a.pdf"}));
    assert_eq!(again["doc"], first);
    assert_eq!(
        h.ok("list_documents", json!({}))["documents"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[test]
fn open_reports_read_only_pages_only_without_the_renderer() {
    let mut h = Harness::new("readonly", false);
    h.write("a.pdf", &two_pages());
    let opened = h.ok("open_document", json!({"path": "a.pdf"}));
    assert_eq!(opened["pages"], 2);
    if renderer_available() {
        assert_eq!(opened["read_only_pages"], json!([]));
    } else {
        assert_eq!(opened["read_only_pages"], json!([1, 2]));
    }
}

#[test]
fn a_new_document_is_unsaved_until_discarded() {
    let mut h = Harness::new("new", false);
    let made = h.ok("new_document", json!({"size": "A4", "pages": 3}));
    assert_eq!(made["pages"], 3);
    let doc = made["doc"].as_u64().expect("doc");
    assert_eq!(
        h.ok("list_documents", json!({}))["documents"][0]["dirty"],
        true
    );
    assert_eq!(
        h.err("close_document", json!({"doc": doc}))["code"],
        "unsaved"
    );
    h.ok("close_document", json!({"doc": doc, "discard": true}));
    assert_eq!(
        h.err("new_document", json!({"size": "A4", "pages": 0}))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("new_document", json!({"size": "A4", "pages": 100000}))["code"],
        "limit_exceeded"
    );
    assert_eq!(
        h.err("new_document", json!({"size": "A9", "pages": 1}))["code"],
        "invalid_argument"
    );
}

// --------------------------------------------------------------------- roots

#[test]
fn files_outside_the_roots_are_refused() {
    let mut h = Harness::new("roots", false);
    let outside = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-read-roots-outside.pdf");
    std::fs::write(&outside, two_pages()).expect("the file is written");
    let absolute = outside.to_string_lossy().into_owned();
    assert_eq!(
        h.err("open_document", json!({"path": absolute}))["code"],
        "path_outside_root"
    );
    // `..` does not get out either
    let escape = "../mcp-read-roots-outside.pdf";
    assert_eq!(
        h.err("open_document", json!({"path": escape}))["code"],
        "path_outside_root"
    );
    // a file inside opens, by relative and by absolute path
    h.write("in.pdf", &two_pages());
    h.ok("open_document", json!({"path": "in.pdf"}));
    let inside = h.root.join("in.pdf").to_string_lossy().into_owned();
    h.ok("open_document", json!({"path": inside}));
    assert_eq!(
        h.err("open_document", json!({"path": "missing.pdf"}))["code"],
        "not_found"
    );
}

#[test]
fn without_a_root_nothing_opens() {
    let mut server = Server::new();
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "open_document", "arguments": {"path": "a.pdf"}}});
    let reply = handle_line(&mut server, &request.to_string()).expect("a reply");
    let reply: Value = serde_json::from_str(&reply).expect("JSON");
    assert_eq!(reply["result"]["isError"], true);
    let error: Value = serde_json::from_str(
        reply["result"]["content"][0]["text"]
            .as_str()
            .expect("text"),
    )
    .expect("JSON");
    assert_eq!(error["code"], "path_outside_root");
    assert!(error["hint"].as_str().expect("hint").contains("--root"));
}

// --------------------------------------------------------------------- objects

#[test]
fn list_objects_follows_the_interpreter_order() {
    let mut h = Harness::new("order", false);
    let bytes = two_pages();
    let doc = h.open("a.pdf", &bytes);
    let listed = h.ok("list_objects", json!({"doc": doc, "page": 1}));
    // what the interpreter says about the same bytes
    let file = PdfFile::open(&PdfWorkspace::new(), &bytes).expect("the file opens");
    let editor = file.editor(0).expect("the page can be read");
    let expected: Vec<(Kind, String)> = editor
        .objects()
        .iter()
        .map(|object| {
            (
                object.kind(),
                object.text().map(|t| t.text.clone()).unwrap_or_default(),
            )
        })
        .collect();
    let objects = listed["objects"].as_array().expect("objects");
    assert_eq!(objects.len(), expected.len());
    for (at, (object, (kind, text))) in objects.iter().zip(&expected).enumerate() {
        assert_eq!(object["index"], at);
        let name = match kind {
            Kind::Text => "text",
            Kind::Path => "path",
            Kind::Image => "image",
            Kind::Shading => "shading",
            Kind::Form => "form",
            Kind::Other => "other",
        };
        assert_eq!(object["kind"], name);
        if *kind == Kind::Text {
            assert_eq!(object["text"], text.as_str());
            assert_eq!(object["font"]["name"], "Helvetica");
            assert_eq!(object["font"]["size_pt"], 12.0);
        }
    }
    assert_eq!(listed["width_pt"], 200.0);
    assert_eq!(listed["page_version"], 0);
    // colours are 0..1
    assert_eq!(objects[0]["fill"], json!([1.0, 0.0, 0.0]));
    assert_eq!(objects[1]["stroke"], json!([0.0, 0.0, 1.0]));
    if renderer_available() {
        assert_eq!(listed["editable"], true);
        let bbox = &objects[0]["bbox"];
        assert!((bbox["left_pt"].as_f64().expect("left") - 10.0).abs() < 0.5);
        assert!((bbox["top_pt"].as_f64().expect("top") - 50.0).abs() < 0.5);
    }
}

#[test]
fn list_objects_filters_by_kind_and_rectangle() {
    pdfium!();
    let mut h = Harness::new("filter", false);
    let doc = h.open("a.pdf", &two_pages());
    let texts = h.ok(
        "list_objects",
        json!({"doc": doc, "page": 1, "kinds": ["text"]}),
    );
    assert_eq!(texts["objects"].as_array().map(Vec::len), Some(1));
    assert_eq!(texts["objects"][0]["index"], 2);
    // the red square only
    let corner = h.ok(
        "list_objects",
        json!({"doc": doc, "page": 1, "in_rect": {
            "left_pt": 0, "bottom_pt": 0, "right_pt": 30, "top_pt": 30}}),
    );
    assert_eq!(corner["objects"].as_array().map(Vec::len), Some(1));
    assert_eq!(corner["objects"][0]["index"], 0);
}

#[test]
fn get_object_gives_detail_and_refuses_a_stale_version() {
    let mut h = Harness::new("get", false);
    let doc = h.open("a.pdf", &two_pages());
    let version = h.ok("list_objects", json!({"doc": doc, "page": 1}))["page_version"]
        .as_u64()
        .expect("version");
    let text = h.ok(
        "get_object",
        json!({"doc": doc, "page": 1, "page_version": version, "index": 2}),
    );
    assert_eq!(text["kind"], "text");
    assert_eq!(text["text"], "Hello World");
    assert_eq!(text["font_detail"]["embedded"], false);
    assert_eq!(text["render_mode"], 0);
    let path = h.ok(
        "get_object",
        json!({"doc": doc, "page": 1, "page_version": version, "index": 1}),
    );
    assert_eq!(path["paint"], "S");
    assert_eq!(path["has_clip"], false);
    // an old version: stale, and the error says what is current
    let error = h.err(
        "get_object",
        json!({"doc": doc, "page": 1, "page_version": version + 1, "index": 2}),
    );
    assert_eq!(error["code"], "stale");
    assert_eq!(error["retryable"], true);
    assert_eq!(error["current_page_version"], version);
    assert!(
        error["hint"]
            .as_str()
            .expect("hint")
            .contains("list_objects")
    );
    // no such object, no such page
    assert_eq!(
        h.err(
            "get_object",
            json!({"doc": doc, "page": 1, "page_version": version, "index": 99})
        )["code"],
        "not_found"
    );
    assert_eq!(
        h.err(
            "get_object",
            json!({"doc": doc, "page": 3, "page_version": version, "index": 0})
        )["code"],
        "invalid_argument"
    );
}

#[test]
fn pages_count_from_one() {
    let mut h = Harness::new("pages", false);
    let doc = h.open("a.pdf", &two_pages());
    for page in [0, 3] {
        let error = h.err("list_objects", json!({"doc": doc, "page": page}));
        assert_eq!(error["code"], "invalid_argument", "page {page}");
    }
    let second = h.ok("list_objects", json!({"doc": doc, "page": 2}));
    assert_eq!(second["objects"][0]["text"], "Second page");
}

#[test]
fn redact_replaces_text_by_its_hash() {
    let mut h = Harness::new("redact", true);
    let doc = h.open("a.pdf", &two_pages());
    let result = h.call("list_objects", json!({"doc": doc, "page": 1}));
    let whole = result.to_string();
    assert!(!whole.contains("Hello World"), "{whole}");
    let listed = &result["structuredContent"];
    assert!(listed["objects"][2].get("text").is_none());
    // SHA-256 of "Hello World"
    assert_eq!(
        listed["objects"][2]["text_sha256"],
        "a591a6d40bf420404a011733cfb7b190d62c65bf0bcda32b57b277d9ad9f146e"
    );
    let info = h.call("document_info", json!({"doc": doc}));
    assert!(!info.to_string().contains("Secret Title"));
    assert!(info["structuredContent"]["info"]["title"]["text_sha256"].is_string());
    let detail = h.call(
        "get_object",
        json!({"doc": doc, "page": 1, "page_version": 0, "index": 2}),
    );
    assert!(!detail.to_string().contains("Hello World"));
}

// --------------------------------------------------------------------- find

#[test]
fn find_text_finds_hits_on_the_right_pages() {
    pdfium!();
    let mut h = Harness::new("find", false);
    let doc = h.open("a.pdf", &two_pages());
    let hits = h.ok("find_text", json!({"doc": doc, "query": "hello"}));
    assert_eq!(hits["hits"].as_array().map(Vec::len), Some(1));
    assert_eq!(hits["hits"][0]["page"], 1);
    let rect = &hits["hits"][0]["rects"][0];
    assert!(rect["left_pt"].as_f64().expect("left") >= 19.0);
    assert!(rect["bottom_pt"].as_f64().expect("bottom") > 60.0);
    // case matters on request
    let none = h.ok(
        "find_text",
        json!({"doc": doc, "query": "hello", "case": true}),
    );
    assert_eq!(none["hits"], json!([]));
    // a regular expression over both pages, then only one of them
    let both = h.ok(
        "find_text",
        json!({"doc": doc, "query": "o\\w+", "regex": true}),
    );
    assert!(both["hits"].as_array().map_or(0, Vec::len) >= 2);
    let second = h.ok(
        "find_text",
        json!({"doc": doc, "query": "page", "pages": [2]}),
    );
    assert_eq!(second["hits"][0]["page"], 2);
    let whole = h.ok(
        "find_text",
        json!({"doc": doc, "query": "Hell", "whole_word": true}),
    );
    assert_eq!(whole["hits"], json!([]));
    // bad queries
    assert_eq!(
        h.err(
            "find_text",
            json!({"doc": doc, "query": "("  , "regex": true})
        )["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("find_text", json!({"doc": doc, "query": ""}))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("find_text", json!({"doc": doc, "query": "x", "pages": [9]}))["code"],
        "invalid_argument"
    );
}

// --------------------------------------------------------------------- pictures

/// The JSON text next to the picture of a reply.
fn picture_meta(result: &Value) -> Value {
    serde_json::from_str(result["content"][1]["text"].as_str().expect("meta")).expect("JSON")
}

#[test]
fn lists_page_with_offset_limit_and_pick_fields() {
    pdfium!();
    let mut h = Harness::new("paging", false);
    let doc = h.open("a.pdf", &two_pages());
    let all = h.ok("list_objects", json!({"doc": doc, "page": 1}));
    let count = all["objects"].as_array().expect("objects").len();
    assert_eq!(all["total"], count);
    let part = h.ok(
        "list_objects",
        json!({"doc": doc, "page": 1, "offset": 1, "limit": 1, "fields": ["text"]}),
    );
    assert_eq!(part["total"], count);
    let objects = part["objects"].as_array().expect("objects");
    assert_eq!(objects.len(), 1);
    assert_eq!(objects[0]["index"], 1);
    assert!(objects[0].get("bbox").is_none() && objects[0].get("kind").is_some());
    let hits = h.ok("find_text", json!({"doc": doc, "query": "e", "limit": 1}));
    assert_eq!(hits["hits"].as_array().expect("hits").len(), 1);
    assert!(hits["total"].as_u64().expect("total") > 1, "{hits}");
}

#[test]
fn render_options_dpi_jpeg_clip_and_sizes() {
    pdfium!();
    let mut h = Harness::new("render-look", false);
    let doc = h.open("a.pdf", &two_pages());
    // the default is 100 dpi: 200 x 100 pt is about 278 x 139 px
    let result = h.call("render_page", json!({"doc": doc, "page": 1}));
    let (width, _, _, _) = decode_picture(&result);
    assert!((277..=279).contains(&width), "{width}");
    let meta = picture_meta(&result);
    assert_eq!(meta["dpi"], 100.0);
    assert!(meta["bytes"].as_u64().expect("bytes") > 0);
    // dpi 144 is scale 2
    let (width, _, _, _) =
        decode_picture(&h.call("render_page", json!({"doc": doc, "page": 1, "dpi": 144})));
    assert_eq!(width, 400);
    // jpeg
    let result = h.call(
        "render_page",
        json!({"doc": doc, "page": 1, "format": "jpeg", "quality": 50}),
    );
    assert_eq!(result["content"][0]["mimeType"], "image/jpeg", "{result}");
    let jpeg = base64_decode(result["content"][0]["data"].as_str().expect("data"));
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    assert_eq!(picture_meta(&result)["bytes"], jpeg.len());
    // clip: the red square only, at 72 dpi it is 60 x 40 px
    let result = h.call(
        "render_page",
        json!({"doc": doc, "page": 1, "dpi": 72,
               "clip": {"x_pt": 10, "y_pt": 10, "width_pt": 60, "height_pt": 40}}),
    );
    let (width, height, pixels, _) = decode_picture(&result);
    assert_eq!((width, height), (60, 40));
    assert_eq!(
        pixels[(20 * width + 30) * 3..(20 * width + 30) * 3 + 3],
        [255, 0, 0]
    );
    // render_pages and render_object take the options too
    let object = h.call(
        "render_object",
        json!({"doc": doc, "page": 1, "page_version": 0, "index": 0, "format": "jpeg", "max_px": 20}),
    );
    assert_eq!(object["content"][0]["mimeType"], "image/jpeg", "{object}");
    assert!(picture_meta(&object)["width_px"].as_u64().expect("w") <= 20);
    // refused
    for bad in [
        json!({"scale": 1, "dpi": 72}),
        json!({"dpi": 0}),
        json!({"quality": 0}),
        json!({"quality": 101}),
        json!({"format": "gif"}),
        json!({"clip": {"x_pt": 0, "y_pt": 0, "width_pt": 0, "height_pt": 5}}),
        json!({"clip": {"x_pt": 5000, "y_pt": 5000, "width_pt": 5, "height_pt": 5}}),
    ] {
        let mut arguments = json!({"doc": doc, "page": 1});
        for (key, value) in bad.as_object().expect("object") {
            arguments[key] = value.clone();
        }
        assert_eq!(
            h.err("render_page", arguments)["code"],
            "invalid_argument",
            "{bad}"
        );
    }
}

#[test]
fn render_page_gives_a_png_of_the_right_size_and_colours() {
    pdfium!();
    let mut h = Harness::new("render", false);
    let doc = h.open("a.pdf", &two_pages());
    let result = h.call("render_page", json!({"doc": doc, "page": 1, "scale": 1.5}));
    let (width, height, pixels, alpha) = decode_picture(&result);
    assert!(!alpha);
    // 200 x 100 pt at 1.5 px/pt
    assert_eq!((width, height), (300, 150));
    // the red square (x 10..70 pt, y 10..50 pt from the bottom) is red, the corner white
    let at = |x: usize, y: usize| {
        let start = (y * width + x) * 3;
        pixels[start..start + 3].to_vec()
    };
    assert_eq!(at(45, 100), vec![255, 0, 0]);
    assert_eq!(at(290, 10), vec![255, 255, 255]);
    let meta: Value =
        serde_json::from_str(result["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    assert_eq!(meta["width_px"], 300);
    assert_eq!(meta["page_version"], 0);
    // a smaller max_px is obeyed
    let small = h.call("render_page", json!({"doc": doc, "page": 1, "max_px": 50}));
    let (width, height, _, _) = decode_picture(&small);
    assert_eq!((width, height), (50, 25));
    // bad numbers
    for scale in [0.0, -1.0] {
        assert_eq!(
            h.err(
                "render_page",
                json!({"doc": doc, "page": 1, "scale": scale})
            )["code"],
            "invalid_argument"
        );
    }
    assert_eq!(
        h.err("render_page", json!({"doc": doc, "page": 1, "max_px": 0}))["code"],
        "invalid_argument"
    );
}

#[test]
fn render_page_is_cut_down_to_4096_pixels() {
    pdfium!();
    let mut h = Harness::new("limit", false);
    let made = h.ok("new_document", json!({"size": "A3", "pages": 1}));
    let doc = made["doc"].as_u64().expect("doc");
    // A3 is 841.89 x 1190.55 pt: at 10 px/pt that would be 11906 px high
    let result = h.call("render_page", json!({"doc": doc, "page": 1, "scale": 10.0}));
    let (width, height, _, _) = decode_picture(&result);
    assert_eq!(height, 4096);
    assert!(width < 4096 && width > 2800, "{width}");
    let meta: Value =
        serde_json::from_str(result["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    assert!(meta["scale"].as_f64().expect("scale") < 4.0);
    // a max_px above the limit does not raise it
    let again = h.call(
        "render_page",
        json!({"doc": doc, "page": 1, "scale": 10.0, "max_px": 4096}),
    );
    assert_eq!(decode_picture(&again).1, 4096);
}

#[test]
fn render_object_cuts_the_object_out_on_a_see_through_ground() {
    pdfium!();
    let mut h = Harness::new("object", false);
    let doc = h.open("a.pdf", &two_pages());
    let result = h.call(
        "render_object",
        json!({"doc": doc, "page": 1, "page_version": 0, "index": 0, "scale": 2.0}),
    );
    let (width, height, pixels, alpha) = decode_picture(&result);
    assert!(alpha);
    // the 60 x 40 pt square, 2 px/pt, a little margin
    assert!((120..=130).contains(&width), "{width}");
    assert!((80..=90).contains(&height), "{height}");
    let middle = ((height / 2) * width + width / 2) * 4;
    assert_eq!(&pixels[middle..middle + 4], &[255, 0, 0, 255]);
    let corner = &pixels[0..4];
    assert_eq!(corner[3], 0, "the ground is see-through");
    let error = h.err(
        "render_object",
        json!({"doc": doc, "page": 1, "page_version": 5, "index": 0}),
    );
    assert_eq!(error["code"], "stale");
    assert_eq!(
        h.err(
            "render_object",
            json!({"doc": doc, "page": 1, "page_version": 0, "index": 40})
        )["code"],
        "not_found"
    );
}

// --------------------------------------------------------------------- hostile input

#[test]
fn damaged_files_give_errors_and_the_server_goes_on() {
    let mut h = Harness::new("hostile", false);
    for (name, bytes) in [
        ("empty.pdf", Vec::new()),
        ("text.pdf", b"this is not a pdf".to_vec()),
        ("head.pdf", b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog".to_vec()),
        ("noise.pdf", (0..=255u8).cycle().take(5000).collect()),
    ] {
        h.write(name, &bytes);
        let error = h.err("open_document", json!({"path": name}));
        assert!(
            ["pdf_error", "not_found"].contains(&error["code"].as_str().unwrap_or_default()),
            "{name}: {error}"
        );
    }
    // still alive, and a good file still opens
    h.open("good.pdf", &two_pages());
    assert_eq!(
        h.ok("list_documents", json!({}))["documents"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[test]
fn a_page_with_a_broken_content_stream_does_not_crash_anything() {
    let mut h = Harness::new("broken", false);
    let junk = "BT BT (((( Tj ET q q q Q Q Q Q Q 1 2 re ] >> << /F9 99 Tf <zz> TJ\n\x00\x01 Do";
    let doc = h.open("junk.pdf", &pdf_of(&[junk, PAGE_TWO]));
    let listed = h.call("list_objects", json!({"doc": doc, "page": 1}));
    assert!(listed.get("isError").is_none(), "{listed}");
    // whatever it found, the second page is fine and the rest of the tools answer
    let second = h.ok("list_objects", json!({"doc": doc, "page": 2}));
    assert_eq!(second["objects"][0]["text"], "Second page");
    h.ok("document_info", json!({"doc": doc}));
    if renderer_available() {
        let picture = h.call("render_page", json!({"doc": doc, "page": 1}));
        assert!(picture.get("isError").is_none(), "{picture}");
        h.ok("find_text", json!({"doc": doc, "query": "x"}));
    }
}

#[test]
fn estimate_gives_size_and_count_without_the_reply() {
    pdfium!();
    let mut h = Harness::new("estimate", false);
    let doc = h.open("a.pdf", &two_pages());
    let full = h.call("list_objects", json!({"doc": doc, "page": 1}));
    let full_bytes = full["content"][0]["text"].as_str().expect("text").len();
    let guess = h.ok(
        "list_objects",
        json!({"doc": doc, "page": 1, "estimate": true}),
    );
    assert_eq!(guess["bytes"], full_bytes, "{guess}");
    assert_eq!(guess["items"], 3);
    assert!(guess.get("objects").is_none());
    // a picture: base64 size and pixels, no picture
    let shot = h.call(
        "render_page",
        json!({"doc": doc, "page": 1, "estimate": true}),
    );
    assert!(shot["content"][0].get("data").is_none(), "{shot}");
    let shot = shot["structuredContent"].clone();
    let real = h.call("render_page", json!({"doc": doc, "page": 1}));
    let sent = real["content"][0]["data"].as_str().expect("data").len();
    assert_eq!(shot["bytes"], sent);
    assert_eq!(shot["width_px"], picture_meta(&real)["width_px"]);
    // estimate:false is the plain reply; a tool without estimate refuses it
    let plain = h.ok(
        "find_text",
        json!({"doc": doc, "query": "e", "estimate": false}),
    );
    assert!(plain.get("hits").is_some());
    assert_eq!(
        h.err("undo", json!({"doc": doc, "estimate": true}))["code"],
        "invalid_argument"
    );
    // errors stay errors
    assert_eq!(
        h.err(
            "list_objects",
            json!({"doc": 99, "page": 1, "estimate": true})
        )["code"],
        "not_found"
    );
}

#[test]
fn a_big_list_says_its_size() {
    pdfium!();
    let mut h = Harness::new("bigreply", false);
    let content: String = (0..120)
        .map(|i| format!("0 0 1 rg {} 5 1 1 re f\n", i % 190))
        .collect();
    let doc = h.open("a.pdf", &pdf_of(&[&content]));
    let list = h.call("list_objects", json!({"doc": doc, "page": 1}));
    let text = list["content"][0]["text"].as_str().expect("text");
    let data: Value = serde_json::from_str(text).expect("JSON");
    let bytes = data["bytes"].as_u64().expect("bytes on a big reply");
    assert!(bytes >= 4096);
    assert!(bytes.abs_diff(text.len() as u64) < 32);
    let small = h.ok("list_objects", json!({"doc": doc, "page": 1, "limit": 1}));
    assert!(small.get("bytes").is_none());
}

#[test]
fn get_text_gives_lines_in_order_with_paging() {
    let mut h = Harness::new("gettext", false);
    let page = concat!(
        "BT /F1 12 Tf 20 80 Td (Hello) Tj ET\n",
        "BT /F1 12 Tf 60 80 Td (World) Tj ET\n",
        "BT /F1 12 Tf 20 60 Td (Second line) Tj ET\n",
        "1 0 0 rg 10 10 5 5 re f\n",
        "BT /F1 12 Tf 20 40 Td (Third) Tj ET\n",
    );
    let doc = h.open("a.pdf", &pdf_of(&[page, PAGE_TWO]));
    let all = h.ok("get_text", json!({"doc": doc}));
    let texts: Vec<(u64, u64, String)> = all["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| {
            (
                line["page"].as_u64().expect("page"),
                line["line"].as_u64().expect("line"),
                line["text"].as_str().expect("text").to_owned(),
            )
        })
        .collect();
    assert_eq!(
        texts,
        vec![
            (1, 1, "Hello World".to_owned()),
            (1, 2, "Second line".to_owned()),
            (1, 3, "Third".to_owned()),
            (2, 4, "Second page".to_owned()),
        ]
    );
    assert!(all.get("next").is_none());
    // a part, and a budget that stops early with a next
    let part = h.ok(
        "get_text",
        json!({"doc": doc, "from_line": 2, "to_line": 3}),
    );
    assert_eq!(part["lines"].as_array().expect("lines").len(), 2);
    let short = h.ok("get_text", json!({"doc": doc, "max_chars": 15}));
    assert_eq!(short["lines"].as_array().expect("lines").len(), 1);
    assert_eq!(short["next"], 2);
    let more = h.ok(
        "get_text",
        json!({"doc": doc, "from_line": 2, "max_chars": 15}),
    );
    assert_eq!(more["lines"][0]["text"], "Second line");
    // a line longer than the budget comes cut, and the next call goes on after it
    let cut = h.ok("get_text", json!({"doc": doc, "max_chars": 3}));
    assert_eq!(cut["lines"][0]["text"], "Hel");
    assert_eq!(cut["lines"][0]["cut"], true);
    assert_eq!(cut["next"], 2);
    // only page 2: lines count over the pages asked for
    let two = h.ok("get_text", json!({"doc": doc, "pages": [2]}));
    assert_eq!(two["lines"][0]["line"], 1);
    for bad in [
        json!({"max_chars": 0}),
        json!({"from_line": 3, "to_line": 2}),
        json!({"pages": [9]}),
    ] {
        let mut arguments = json!({"doc": doc});
        for (key, value) in bad.as_object().expect("object") {
            arguments[key] = value.clone();
        }
        assert_eq!(
            h.err("get_text", arguments)["code"],
            "invalid_argument",
            "{bad}"
        );
    }
}

#[test]
fn get_text_boxes_and_redaction() {
    pdfium!();
    let mut h = Harness::new("gettext-box", false);
    let doc = h.open("a.pdf", &two_pages());
    let boxed = h.ok(
        "get_text",
        json!({"doc": doc, "pages": [1], "with_boxes": true}),
    );
    let bbox = &boxed["lines"][0]["bbox_pt"];
    assert!(bbox["left_pt"].as_f64().expect("left") >= 19.0, "{boxed}");
    let mut r = Harness::new("gettext-redact", true);
    let doc = r.open("a.pdf", &two_pages());
    let hidden = r.ok("get_text", json!({"doc": doc, "pages": [1]}));
    let line = &hidden["lines"][0];
    assert!(line.get("text").is_none());
    assert_eq!(line["text_sha256"].as_str().expect("hash").len(), 64);
}

#[test]
fn get_pdf_gives_the_file_or_some_pages_as_base64() {
    let mut h = Harness::new("getpdf", false);
    let doc = h.open("a.pdf", &two_pages());
    let result = h.call("get_pdf", json!({"doc": doc}));
    assert!(result.get("isError").is_none(), "{result}");
    let resource = &result["content"][0]["resource"];
    assert_eq!(resource["mimeType"], "application/pdf");
    let bytes = base64_decode(resource["blob"].as_str().expect("blob"));
    assert!(bytes.starts_with(b"%PDF"));
    assert_eq!(
        lopdf::Document::load_mem(&bytes)
            .expect("a PDF")
            .get_pages()
            .len(),
        2
    );
    let meta: Value =
        serde_json::from_str(result["content"][1]["text"].as_str().expect("meta")).expect("JSON");
    assert_eq!(meta["bytes"], bytes.len());
    // one page as a new file
    let part = h.call("get_pdf", json!({"doc": doc, "pages": [2]}));
    let bytes = base64_decode(
        part["content"][0]["resource"]["blob"]
            .as_str()
            .expect("blob"),
    );
    assert_eq!(
        lopdf::Document::load_mem(&bytes)
            .expect("a PDF")
            .get_pages()
            .len(),
        1
    );
    // estimate, limits
    let guess = h.ok("get_pdf", json!({"doc": doc, "estimate": true}));
    assert!(guess["bytes"].as_u64().expect("bytes") > 100);
    assert_eq!(
        h.err("get_pdf", json!({"doc": doc, "max_bytes": 10}))["code"],
        "limit_exceeded"
    );
    assert_eq!(
        h.err("get_pdf", json!({"doc": doc, "max_bytes": 7_000_000}))["code"],
        "invalid_argument"
    );
    assert_eq!(
        h.err("get_pdf", json!({"doc": doc, "pages": [3]}))["code"],
        "invalid_argument"
    );
    // refused with --redact
    let mut r = Harness::new("getpdf-redact", true);
    let doc = r.open("a.pdf", &two_pages());
    assert_eq!(r.err("get_pdf", json!({"doc": doc}))["code"], "unavailable");
}

// --------------------------------------------------------------------- columns

/// One text object at a place, Helvetica of `size`.
fn show(x: i32, y: i32, size: i32, text: &str) -> String {
    format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET\n")
}

fn texts_of(content: &str) -> Vec<String> {
    let mut h = Harness::new(&format!("columns-{:?}", std::thread::current().id()), false);
    let doc = h.open("a.pdf", &pdf_of(&[content]));
    h.ok("get_text", json!({"doc": doc}))["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|line| line["text"].as_str().expect("text").to_owned())
        .collect()
}

// Size 4 text: about 2 pt a character, so 30 characters are about 55 pt.
fn left_line(row: usize) -> String {
    format!("left column running text row {row}")
}

fn right_line(row: usize) -> String {
    format!("right column running text row {row}")
}

fn column(line: fn(usize) -> String) -> Vec<String> {
    (0..6).map(line).collect()
}

#[test]
fn get_text_reads_two_columns_one_after_the_other() {
    pdfium!(); // Helvetica has no widths here: the boxes say where text ends
    let mut content = show(20, 90, 4, &"A heading across the whole page ".repeat(3));
    // the footer is drawn early, the rows of the columns alternately, unaligned by 2 pt
    content += &show(20, 10, 4, &"A footer across the whole page ".repeat(3));
    for row in 0..6 {
        let y = 80 - 8 * row as i32;
        content += &show(20, y, 4, &left_line(row));
        content += &show(105, y - 2, 4, &right_line(row));
    }
    let mut expected = vec![
        "A heading across the whole page "
            .repeat(3)
            .trim()
            .to_owned(),
    ];
    expected.extend(column(left_line));
    expected.extend(column(right_line));
    expected.push(
        "A footer across the whole page "
            .repeat(3)
            .trim()
            .to_owned(),
    );
    assert_eq!(texts_of(&content), expected);
}

#[test]
fn get_text_keeps_columns_that_are_drawn_column_by_column() {
    pdfium!(); // Helvetica has no widths here: the boxes say where text ends
    let mut content = String::new();
    for row in 0..6 {
        content += &show(20, 80 - 8 * row, 4, &left_line(row as usize));
    }
    for row in 0..6 {
        content += &show(105, 80 - 8 * row, 4, &right_line(row as usize));
    }
    let mut expected = column(left_line);
    expected.extend(column(right_line));
    assert_eq!(texts_of(&content), expected);
}

#[test]
fn get_text_reads_three_columns() {
    pdfium!(); // Helvetica has no widths here: the boxes say where text ends
    let line = |name: &str, row: usize| format!("{name} column words row {row}");
    let mut content = String::new();
    for row in 0..6 {
        let y = 80 - 8 * row as i32;
        content += &show(5, y, 3, &line("first", row));
        content += &show(70, y, 3, &line("second", row));
        content += &show(135, y, 3, &line("third", row));
    }
    let expected: Vec<String> = ["first", "second", "third"]
        .iter()
        .flat_map(|name| (0..6).map(move |row| line(name, row)))
        .collect();
    assert_eq!(texts_of(&content), expected);
}

#[test]
fn get_text_keeps_the_rows_of_tables_and_forms_whole() {
    pdfium!(); // Helvetica has no widths here: the boxes say where text ends
    // labels and values, and a table of short cells
    let mut form = String::new();
    let mut table = String::new();
    for row in 0..8 {
        let y = 90 - 10 * row;
        form += &show(
            10,
            y,
            4,
            &format!("A rather long label of field {row} ......"),
        );
        form += &show(120, y, 4, &format!("{row}00"));
        for (x, cell) in [(10, "name"), (60, "12.50"), (110, "3"), (160, "37.50")] {
            table += &show(x, y, 4, &format!("{cell} {row}"));
        }
    }
    let form = texts_of(&form);
    assert_eq!(form.len(), 8, "{form:?}");
    assert_eq!(form[0], "A rather long label of field 0 ...... 000");
    let table = texts_of(&table);
    assert_eq!(table.len(), 8, "{table:?}");
    assert_eq!(table[0], "name 0 12.50 0 3 0 37.50 0");
}

// --------------------------------------------------------------------- pictures

#[test]
fn list_images_gives_the_stored_length_of_an_inline_image() {
    let mut h = Harness::new("inline", false);
    let content = "q 40 0 0 20 10 10 cm BI /W 2 /H 1 /CS /RGB /BPC 8 ID abcdef EI Q\n";
    let doc = h.open("a.pdf", &pdf_of(&[content]));
    let images = h.ok("list_images", json!({"doc": doc}));
    assert_eq!(images["images"][0]["inline"], true, "{images}");
    assert_eq!(images["images"][0]["encoded_bytes"], 6, "{images}");
}

#[test]
fn extract_image_cuts_a_clipped_picture_to_what_shows() {
    pdfium!();
    let mut h = Harness::new("clipped", false);
    // 100 x 60 pt at (20, 20); of it 40 x 30 pt show
    let image = "100 0 0 60 20 20 cm BI /W 2 /H 1 /CS /RGB /BPC 8 ID \u{7f}\0\0\0\u{7f}\0 EI";
    let content = format!(
        "q 30 30 40 30 re W n {image} Q\nq {image} Q\nq 0 0 5 5 re W n {image} Q\n\
         q 0 0 200 100 re W n {image} Q\n"
    );
    let doc = h.open("a.pdf", &pdf_of(&[&content]));
    let mut size = |index: u64, original: bool| {
        let mut arguments = json!({"doc": doc, "page": 1, "page_version": 0, "index": index});
        if original {
            arguments["original"] = json!(true);
        } else {
            arguments["dpi"] = json!(144);
        }
        let (width, height, _, _) = decode_picture(&h.call("extract_image", arguments));
        (width, height)
    };
    assert_eq!(size(0, false), (80, 60));
    let unclipped = size(1, false);
    assert!((200..=206).contains(&unclipped.0), "{unclipped:?}");
    // nothing of it shows: the whole box, as before
    assert_eq!(size(2, false), unclipped);
    // a clip that cuts nothing changes nothing
    assert_eq!(size(3, false), unclipped);
    // at its own pixel size the cut picture still comes
    let own = size(0, true);
    assert!(own.0 >= 1 && own.1 >= 1, "{own:?}");
}
