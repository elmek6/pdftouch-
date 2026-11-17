//! M4: the job queue (`render_pages`, long `export_pages` and `batch`), `status`, `wait`,
//! `cancel`, expiry, the `busy` rule, and `batch` as one all-or-nothing undo step.
//! Every PDF is built here in code. Tests that draw or edit need `pdfium.dll` and say so and
//! pass without it.

use std::path::PathBuf;

use pdftouch_mcp::{
    ASYNC_BATCH_STEPS, Config, JOB_KEEP_MS, MAX_JOBS, ManualClock, Server, handle_line,
    renderer_available,
};
use serde_json::{Value, json};

const PAGE: &str = concat!(
    "1 0 0 rg 10 10 60 40 re f\n",
    "0 g BT /F1 12 Tf 20 70 Td (Hello) Tj ET\n",
);

/// A file of `count` 200 x 100 pt pages.
fn pdf(count: usize) -> Vec<u8> {
    use lopdf::{Dictionary, Object, Stream};
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));
    let mut kids = Vec::new();
    for _ in 0..count {
        let content = doc.add_object(Object::Stream(Stream::new(
            Dictionary::new(),
            PAGE.as_bytes().to_vec(),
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
        kids.push(Object::Reference(doc.add_object(Object::Dictionary(page))));
    }
    let mut tree = Dictionary::new();
    tree.set("Type", Object::Name(b"Pages".to_vec()));
    tree.set("Count", Object::Integer(kids.len() as i64));
    tree.set("Kids", Object::Array(kids));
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

struct Harness {
    server: Server,
    root: PathBuf,
}

impl Harness {
    fn new(name: &str) -> Self {
        Self::with(name, None, false)
    }

    fn with(name: &str, clock: Option<ManualClock>, allow_write: bool) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-jobs-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test folder is made");
        let config = Config::new(std::slice::from_ref(&root), false)
            .expect("the root exists")
            .allowing_write(allow_write);
        let mut server = Server::with_config(config);
        if let Some(clock) = clock {
            server = server.with_clock(clock);
        }
        Self { server, root }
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

    fn open(&mut self, pages: usize) -> u64 {
        std::fs::write(self.root.join("in.pdf"), pdf(pages)).expect("written");
        self.ok("open_document", json!({"path": "in.pdf"}))["doc"]
            .as_u64()
            .expect("doc")
    }

    fn job(&mut self, tool: &str, arguments: Value) -> u64 {
        let started = self.ok(tool, arguments);
        assert_eq!(
            started.as_object().map(|o| o.len()),
            Some(1),
            "only {{job}}: {started}"
        );
        started["job"].as_u64().expect("a job id")
    }

    fn list(&mut self, doc: u64, page: u64) -> Value {
        self.ok("list_objects", json!({"doc": doc, "page": page}))
    }

    fn history(&mut self, doc: u64) -> Value {
        self.ok("history", json!({"doc": doc}))
    }

    fn dirty(&mut self, doc: u64) -> bool {
        self.ok("document_info", json!({"doc": doc}))["dirty"]
            .as_bool()
            .expect("dirty")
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

fn line(y: f64) -> Value {
    json!({"tool": "add_line", "args": {"page": 1,
        "from": {"x_pt": 5, "y_pt": y}, "to": {"x_pt": 150, "y_pt": y}}})
}

fn kinds(list: &Value) -> Vec<String> {
    list["objects"]
        .as_array()
        .expect("objects")
        .iter()
        .map(|object| object["kind"].as_str().expect("kind").to_owned())
        .collect()
}

// --------------------------------------------------------------------- status and jobs

#[test]
fn the_job_tools_are_listed() {
    let mut h = Harness::new("listed");
    let help = h.call("help", json!({"topic": "async"}));
    let text = help["content"][0]["text"].as_str().expect("text");
    assert!(text.contains("render_pages") && text.contains("busy"));
    let files = h.call("help", json!({"topic": "files"}));
    let text = files["content"][0]["text"].as_str().expect("text");
    assert!(text.contains("--allow-write") && text.contains("overwrite"));
    let error = h.err("wait", json!({"job": 1, "timeout_ms": 60_001}));
    assert_eq!(error["code"], "invalid_argument");
}

#[test]
fn status_is_idle_without_jobs() {
    let mut h = Harness::new("idle");
    assert_eq!(
        h.ok("status", json!({})),
        json!({"busy": false, "jobs": [], "waiting_for": "nothing"})
    );
    assert_eq!(h.err("status", json!({"job": 1}))["code"], "not_found");
    assert_eq!(h.err("cancel", json!({"job": 1}))["code"], "not_found");
}

#[test]
fn render_pages_is_a_job_that_shows_its_progress() {
    pdfium!();
    let mut h = Harness::new("render");
    let doc = h.open(5);
    let job = h.job(
        "render_pages",
        json!({"doc": doc, "pages": [1, 2, 3, 4, 5], "scale": 0.5}),
    );
    let status = h.ok("status", json!({}));
    assert_eq!(status["busy"], true);
    assert_eq!(status["waiting_for"], "job");
    assert_eq!(
        status["jobs"],
        json!([{"job": job, "tool": "render_pages", "state": "queued", "progress": 0.0}])
    );
    assert!(h.server.tick());
    assert!(h.server.tick());
    let detail = h.ok("status", json!({"job": job}));
    assert_eq!(detail["state"], "running");
    assert_eq!(detail["step"], 2);
    assert_eq!(detail["steps"], 5);
    assert!((detail["progress"].as_f64().expect("progress") - 0.4).abs() < 1e-9);
    assert!(detail["eta_ms"].is_u64());

    let done = h.call("wait", json!({"job": job, "timeout_ms": 60000}));
    assert!(done.get("isError").is_none(), "{done}");
    assert_eq!(done["structuredContent"]["state"], "done");
    assert_eq!(done["structuredContent"]["progress"], 1.0);
    let content = done["content"].as_array().expect("content");
    let images: Vec<&Value> = content
        .iter()
        .filter(|part| part["type"] == "image")
        .collect();
    assert_eq!(images.len(), 5);
    for (n, part) in content
        .iter()
        .filter(|p| p["type"] == "text")
        .skip(1)
        .enumerate()
    {
        let meta: Value = serde_json::from_str(part["text"].as_str().expect("text")).expect("json");
        assert_eq!(meta["page"], n + 1);
        assert_eq!(meta["width_px"], 100);
    }
    assert!(images.iter().all(|image| {
        image["data"]
            .as_str()
            .expect("data")
            .starts_with("iVBORw0KGgo")
    }));
    assert_eq!(h.ok("status", json!({}))["busy"], false);
    // the result stays until it expires
    assert_eq!(h.ok("status", json!({"job": job}))["state"], "done");
    // a bad page is refused before any job starts
    assert_eq!(
        h.err("render_pages", json!({"doc": doc, "pages": [6]}))["code"],
        "invalid_argument"
    );
}

#[test]
fn a_job_can_be_cancelled_and_cancelling_again_is_quiet() {
    pdfium!();
    let mut h = Harness::new("cancel");
    let doc = h.open(3);
    let job = h.job("render_pages", json!({"doc": doc, "pages": [1, 2, 3]}));
    assert!(h.server.tick());
    assert_eq!(h.call("cancel", json!({"job": job}))["content"], json!([]));
    let detail = h.ok("status", json!({"job": job}));
    assert_eq!(detail["state"], "cancelled");
    assert_eq!(detail["error"]["code"], "cancelled");
    assert_eq!(h.call("cancel", json!({"job": job}))["content"], json!([]));
    assert!(!h.server.tick(), "nothing is left to do");
    let waited = h.ok("wait", json!({"job": job, "timeout_ms": 0}));
    assert_eq!(waited["state"], "cancelled");
}

#[test]
fn an_old_job_expires_and_the_list_is_bounded() {
    pdfium!();
    let clock = ManualClock::new();
    let mut h = Harness::with("expire", Some(clock.clone()), false);
    let doc = h.open(1);
    let job = h.job(
        "render_pages",
        json!({"doc": doc, "pages": [1], "scale": 0.1}),
    );
    assert_eq!(h.ok("wait", json!({"job": job}))["state"], "done");
    clock.advance(JOB_KEEP_MS - 1);
    assert_eq!(h.ok("status", json!({"job": job}))["state"], "done");
    clock.advance(1);
    assert_eq!(h.err("status", json!({"job": job}))["code"], "job_expired");
    assert_eq!(h.err("wait", json!({"job": job}))["code"], "job_expired");
    assert_eq!(h.call("cancel", json!({"job": job}))["content"], json!([]));
    assert_eq!(h.ok("status", json!({}))["jobs"], json!([]));

    // at most 32 jobs; with all of them waiting there is no room for another
    let mut ids = Vec::new();
    for _ in 0..MAX_JOBS {
        ids.push(h.job(
            "render_pages",
            json!({"doc": doc, "pages": [1], "scale": 0.1}),
        ));
    }
    let full = h.err(
        "render_pages",
        json!({"doc": doc, "pages": [1], "scale": 0.1}),
    );
    assert_eq!(full["code"], "limit_exceeded");
    assert_eq!(full["retryable"], true);
    let first = ids.first().copied().expect("a job");
    assert_eq!(h.ok("wait", json!({"job": first}))["state"], "done");
    let next = h.job(
        "render_pages",
        json!({"doc": doc, "pages": [1], "scale": 0.1}),
    );
    assert_eq!(
        h.err("status", json!({"job": first}))["code"],
        "job_expired"
    );
    assert_eq!(h.ok("wait", json!({"job": next}))["state"], "done");
}

#[test]
fn a_document_with_a_job_refuses_changes_but_not_reading() {
    pdfium!();
    let mut h = Harness::new("busy");
    let doc = h.open(2);
    let job = h.job("render_pages", json!({"doc": doc, "pages": [1, 2]}));
    let mut args = line(50.0)["args"].clone();
    args["doc"] = json!(doc);
    let busy = h.err("add_line", args.clone());
    assert_eq!(busy["code"], "busy");
    assert_eq!(busy["retryable"], true);
    assert_eq!(
        h.err("delete_pages", json!({"doc": doc, "pages": [2]}))["code"],
        "busy"
    );
    assert_eq!(h.err("close_document", json!({"doc": doc}))["code"], "busy");
    assert_eq!(h.err("undo", json!({"doc": doc}))["code"], "busy");
    // reading is free, and another document is not busy
    h.list(doc, 1);
    h.ok("document_info", json!({"doc": doc}));
    let other = h.ok("new_document", json!({"size": "A4", "pages": 1}))["doc"]
        .as_u64()
        .expect("doc");
    h.ok(
        "add_line",
        json!({"doc": other, "page": 1, "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 9, "y_pt": 9}}),
    );
    assert_eq!(h.ok("wait", json!({"job": job}))["state"], "done");
    h.ok("add_line", args);
}

// --------------------------------------------------------------------- batch

#[test]
fn a_batch_is_one_undo_step_and_undo_takes_all_of_it_back() {
    pdfium!();
    let mut h = Harness::new("batch");
    let doc = h.open(2);
    let before = h.list(doc, 1);
    let version = before["page_version"].clone();
    let done = h.ok(
        "batch",
        json!({"doc": doc, "steps": [
            line(50.0),
            {"tool": "add_rectangle", "args": {"page": 1,
                "rect": {"left_pt": 100, "bottom_pt": 10, "right_pt": 150, "top_pt": 40}}},
            // the address of the page before the batch: brought up to date by the batch
            {"tool": "set_opacity", "args": {"page": 1, "page_version": version, "index": 0, "alpha": 0.5}},
            {"tool": "delete_object", "args": {"page": 1, "page_version": version, "index": 1}}
        ]}),
    );
    let steps = done["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0]["index"], 2);
    assert!(steps.iter().all(|step| step["page_version"].is_u64()));
    assert!(done.get("dry_run").is_none());
    let after = h.list(doc, 1);
    assert_eq!(kinds(&after), ["path", "path", "path"]);
    let history = h.history(doc);
    assert_eq!(
        history["steps"],
        json!([{"step": 1, "by": "ai", "label": "batch: 4 steps"}])
    );
    assert!(h.dirty(doc));
    h.ok("undo", json!({"doc": doc}));
    let undone = h.list(doc, 1);
    assert_eq!(undone["objects"], before["objects"]);
    assert_eq!(h.history(doc)["steps"], json!([]));
    h.ok("redo", json!({"doc": doc}));
    assert_eq!(h.list(doc, 1)["objects"], after["objects"]);

    // pages and objects together are one step too
    let pages = h.ok(
        "batch",
        json!({"doc": doc, "steps": [
            {"tool": "insert_pages", "args": {"at": 3, "size": "A5", "count": 2}},
            line(20.0)
        ]}),
    );
    assert!(pages["steps"][0]["epoch"].is_u64());
    assert_eq!(h.ok("document_info", json!({"doc": doc}))["pages"], 4);
    h.ok("undo", json!({"doc": doc}));
    assert_eq!(h.ok("document_info", json!({"doc": doc}))["pages"], 2);
    assert_eq!(h.list(doc, 1)["objects"], after["objects"]);
}

#[test]
fn a_failing_step_leaves_the_document_as_it_was() {
    pdfium!();
    let mut h = Harness::new("batch-fail");
    let doc = h.open(2);
    let before = h.list(doc, 1);
    let version = before["page_version"].clone();
    let error = h.err(
        "batch",
        json!({"doc": doc, "steps": [
            line(50.0),
            {"tool": "rotate_pages", "args": {"pages": [2], "degrees": 90}},
            {"tool": "delete_object", "args": {"page": 1, "page_version": version, "index": 99}}
        ]}),
    );
    assert_eq!(error["step"], 3);
    assert!(
        error["message"]
            .as_str()
            .expect("message")
            .starts_with("step 3")
    );
    let after = h.list(doc, 1);
    assert_eq!(after["objects"], before["objects"]);
    assert_eq!(after["page_version"], before["page_version"]);
    assert_eq!(
        h.ok("document_info", json!({"doc": doc}))["page_sizes"][1]["rotation_deg"],
        0
    );
    assert_eq!(h.history(doc)["steps"], json!([]));
    assert!(!h.dirty(doc));
    let undo = h.err("undo", json!({"doc": doc}));
    assert_eq!(undo["code"], "invalid_argument");
}

#[test]
fn only_editing_tools_can_be_steps() {
    let mut h = Harness::new("batch-tools");
    let doc = h.ok("new_document", json!({"size": "A4", "pages": 1}))["doc"]
        .as_u64()
        .expect("doc");
    for (steps, step) in [
        (json!([{"tool": "save"}]), 1),
        (
            json!([line(10.0), {"tool": "render_pages", "args": {"pages": [1]}}]),
            2,
        ),
        (
            json!([line(10.0), line(20.0), {"tool": "batch", "args": {"steps": []}}]),
            3,
        ),
        (json!([{"tool": "undo"}]), 1),
        (
            json!([{"tool": "export_pages", "args": {"pages": [1], "path": "x.pdf"}}]),
            1,
        ),
        (json!([{"tool": "nonsense"}]), 1),
        (
            json!([line(10.0), {"tool": "add_line", "args": {"doc": doc + 1, "page": 1}}]),
            2,
        ),
        (
            json!([{"tool": "add_line", "args": {"page": 1, "dry_run": true,
            "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 9, "y_pt": 9}}}]),
            1,
        ),
        (json!([{"tool": "add_line", "args": {"page": 1}}]), 1),
    ] {
        let error = h.err("batch", json!({"doc": doc, "steps": steps}));
        assert_eq!(error["code"], "invalid_argument", "{steps}");
        assert_eq!(error["step"], step, "{steps}");
    }
    assert_eq!(
        h.err("batch", json!({"doc": doc, "steps": []}))["code"],
        "invalid_argument"
    );
    let many: Vec<Value> = (0..1001).map(|n| line(f64::from(n % 90))).collect();
    assert_eq!(
        h.err("batch", json!({"doc": doc, "steps": many}))["code"],
        "limit_exceeded"
    );
    assert_eq!(h.history(doc)["steps"], json!([]));
}

#[test]
fn a_dry_run_batch_changes_nothing() {
    pdfium!();
    let mut h = Harness::new("batch-dry");
    let doc = h.open(1);
    let before = h.list(doc, 1);
    let dry = h.ok(
        "batch",
        json!({"doc": doc, "dry_run": true, "steps": [line(50.0), line(60.0)]}),
    );
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["steps"][1]["index"], 3);
    let after = h.list(doc, 1);
    assert_eq!(after["objects"], before["objects"]);
    assert_eq!(after["page_version"], before["page_version"]);
    assert_eq!(h.history(doc)["steps"], json!([]));
    assert!(!h.dirty(doc));
}

#[test]
fn a_long_batch_is_a_job_and_cancelling_it_takes_it_back() {
    pdfium!();
    let mut h = Harness::new("batch-job");
    let doc = h.open(1);
    let before = h.list(doc, 1);
    let steps: Vec<Value> = (0..=ASYNC_BATCH_STEPS)
        .map(|n| line(5.0 + n as f64))
        .collect();
    let job = h.job("batch", json!({"doc": doc, "steps": steps.clone()}));
    assert!(h.server.tick());
    assert_eq!(
        h.err(
            "add_line",
            json!({"doc": doc, "page": 1,
        "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 9, "y_pt": 9}})
        )["code"],
        "busy"
    );
    assert_eq!(
        h.err("batch", json!({"doc": doc, "steps": [line(1.0)]}))["code"],
        "busy"
    );
    h.ok("cancel", json!({"job": job}));
    assert_eq!(h.list(doc, 1)["objects"], before["objects"]);
    assert_eq!(h.history(doc)["steps"], json!([]));
    assert!(!h.dirty(doc));

    let job = h.job("batch", json!({"doc": doc, "steps": steps}));
    let done = h.ok("wait", json!({"job": job}));
    assert_eq!(done["state"], "done");
    assert_eq!(
        done["result"]["steps"].as_array().map(Vec::len),
        Some(ASYNC_BATCH_STEPS + 1)
    );
    assert_eq!(
        h.history(doc)["steps"],
        json!([{"step": 1, "by": "ai", "label": format!("batch: {} steps", ASYNC_BATCH_STEPS + 1)}])
    );
    h.ok("undo", json!({"doc": doc}));
    assert_eq!(h.list(doc, 1)["objects"], before["objects"]);
}

#[test]
fn a_long_export_is_a_job() {
    pdfium!();
    let mut h = Harness::with("export", None, true);
    let doc = h.open(25);
    let pages: Vec<u64> = (1..=21).collect();
    let job = h.job(
        "export_pages",
        json!({"doc": doc, "pages": pages, "path": "out.pdf"}),
    );
    assert_eq!(h.ok("wait", json!({"job": job}))["state"], "done");
    let written = std::fs::read(h.root.join("out.pdf")).expect("written");
    let file = lopdf::Document::load_mem(&written).expect("a PDF");
    assert_eq!(file.get_pages().len(), 21);
    // a short export is at once (quiet), and its checks come first for a long one too
    assert_eq!(
        h.call(
            "export_pages",
            json!({"doc": doc, "pages": [1], "path": "one.pdf"})
        )["content"],
        json!([])
    );
    let exists = h.err(
        "export_pages",
        json!({"doc": doc, "pages": pages, "path": "out.pdf"}),
    );
    assert_eq!(exists["code"], "file_exists");
}
