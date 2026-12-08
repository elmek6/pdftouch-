//! `list_form_fields` and `fill_form`, end to end through `tools/call`. The form is built
//! here in code. Tests need `pdfium.dll` (as the other edit tests do) and pass without it.

use std::path::PathBuf;

use lopdf::{Dictionary, Object, Stream};
use pdftouch_mcp::{Config, Server, handle_line, renderer_available};
use pdftouch_pdf::{FormValue, PdfFile, PdfWorkspace};
use serde_json::{Value, json};

macro_rules! pdfium {
    () => {
        if !renderer_available() {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
    };
}

fn name(text: &str) -> Object {
    Object::Name(text.as_bytes().to_vec())
}

fn rect(values: [i64; 4]) -> Object {
    Object::Array(values.into_iter().map(Object::Integer).collect())
}

/// A page with a text box `name` and a check box `agree`.
fn form() -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let mut text = Dictionary::new();
    text.set("Type", name("Annot"));
    text.set("Subtype", name("Widget"));
    text.set("FT", name("Tx"));
    text.set("T", Object::string_literal("name"));
    text.set("Rect", rect([20, 60, 180, 80]));
    let text = doc.add_object(Object::Dictionary(text));
    let stream = |doc: &mut lopdf::Document| {
        doc.add_object(Object::Stream(Stream::new(
            Dictionary::new(),
            b"0 0 m".to_vec(),
        )))
    };
    let (on, off) = (stream(&mut doc), stream(&mut doc));
    let mut states = Dictionary::new();
    states.set("Yes", Object::Reference(on));
    states.set("Off", Object::Reference(off));
    let mut ap = Dictionary::new();
    ap.set("N", Object::Dictionary(states));
    let mut check = Dictionary::new();
    check.set("Type", name("Annot"));
    check.set("Subtype", name("Widget"));
    check.set("FT", name("Btn"));
    check.set("T", Object::string_literal("agree"));
    check.set("AS", name("Off"));
    check.set("AP", Object::Dictionary(ap));
    check.set("Rect", rect([20, 20, 34, 34]));
    let check = doc.add_object(Object::Dictionary(check));
    let mut page = Dictionary::new();
    page.set("Type", name("Page"));
    page.set("Parent", Object::Reference(pages_id));
    page.set("MediaBox", rect([0, 0, 200, 100]));
    page.set(
        "Annots",
        Object::Array(vec![Object::Reference(text), Object::Reference(check)]),
    );
    doc.objects.insert(page_id, Object::Dictionary(page));
    let mut tree = Dictionary::new();
    tree.set("Type", name("Pages"));
    tree.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    tree.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(tree));
    let mut form = Dictionary::new();
    form.set(
        "Fields",
        Object::Array(vec![Object::Reference(text), Object::Reference(check)]),
    );
    let mut catalog = Dictionary::new();
    catalog.set("Type", name("Catalog"));
    catalog.set("Pages", Object::Reference(pages_id));
    catalog.set("AcroForm", Object::Dictionary(form));
    let catalog = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog));
    let mut data = Vec::new();
    doc.save_to(&mut data).expect("the file is written");
    data
}

struct Harness {
    server: Server,
    root: PathBuf,
}

impl Harness {
    fn new(case: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-form-{case}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test folder is made");
        let config = Config::new(std::slice::from_ref(&root), false)
            .expect("the root exists")
            .allowing_write(true);
        Self {
            server: Server::with_config(config),
            root,
        }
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

    fn open(&mut self) -> u64 {
        std::fs::write(self.root.join("form.pdf"), form()).expect("written");
        self.ok("open_document", json!({"path": "form.pdf"}))["doc"]
            .as_u64()
            .expect("doc")
    }

    fn fields(&mut self, doc: u64) -> Vec<Value> {
        self.ok("list_form_fields", json!({"doc": doc}))["fields"]
            .as_array()
            .cloned()
            .expect("fields")
    }
}

#[test]
fn lists_fills_undoes_and_saves() {
    pdfium!();
    let mut h = Harness::new("main");
    let doc = h.open();
    let fields = h.fields(doc);
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0]["name"], "name");
    assert_eq!(fields[0]["kind"], "text");
    assert_eq!(fields[0]["page"], 1);
    assert_eq!(fields[1]["kind"], "check_box");
    assert_eq!(fields[1]["options"], json!(["Yes"]));

    let epoch = h.ok(
        "fill_form",
        json!({"doc": doc, "values": {"name": "Ada Lovelace", "agree": true}}),
    );
    assert!(epoch["epoch"].is_u64());
    let fields = h.fields(doc);
    assert_eq!(fields[0]["value"], "Ada Lovelace");
    assert_eq!(fields[1]["value"], "Yes");
    let history = h.ok("history", json!({"doc": doc}));
    assert_eq!(history["steps"][0]["label"], "fill_form");
    assert_eq!(history["steps"][0]["by"], "ai");

    h.ok("save_as", json!({"doc": doc, "path": "filled.pdf"}));
    let saved = PdfFile::open_path(&PdfWorkspace::new(), h.root.join("filled.pdf")).expect("opens");
    let values: Vec<(String, String)> = saved
        .form_fields()
        .into_iter()
        .map(|field| (field.name, field.value))
        .collect();
    assert_eq!(
        values,
        [
            ("name".to_owned(), "Ada Lovelace".to_owned()),
            ("agree".to_owned(), "Yes".to_owned())
        ]
    );
    let _ = FormValue::Checked(true);

    h.ok("undo", json!({"doc": doc}));
    let fields = h.fields(doc);
    assert_eq!(fields[0]["value"], "");
    assert_eq!(fields[1]["value"], "");
}

#[test]
fn one_bad_value_changes_nothing_and_says_which() {
    pdfium!();
    let mut h = Harness::new("bad");
    let doc = h.open();
    let error = h.err(
        "fill_form",
        json!({"doc": doc, "values": {"name": "Ada", "nope": "x"}}),
    );
    assert_eq!(error["code"], "invalid_argument");
    assert!(error["message"].as_str().expect("text").contains("nope"));
    assert_eq!(h.fields(doc)[0]["value"], "", "the good value was not kept");
    let error = h.err("fill_form", json!({"doc": doc, "values": {"agree": "yes"}}));
    assert_eq!(error["code"], "invalid_argument");
    let error = h.err("fill_form", json!({"doc": doc, "values": {}}));
    assert_eq!(error["code"], "invalid_argument");
}

#[test]
fn fill_form_is_a_step_of_a_batch() {
    pdfium!();
    let mut h = Harness::new("batch");
    let doc = h.open();
    h.ok(
        "batch",
        json!({"doc": doc, "steps": [
            {"tool": "fill_form", "args": {"values": {"name": "Batch"}}},
            {"tool": "fill_form", "args": {"values": {"agree": true}}}
        ]}),
    );
    let fields = h.fields(doc);
    assert_eq!(fields[0]["value"], "Batch");
    assert_eq!(fields[1]["value"], "Yes");
}
