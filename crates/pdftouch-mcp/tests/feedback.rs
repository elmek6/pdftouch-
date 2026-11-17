//! M5: `feedback`, `feedback_list`, the Markdown TODO file, dedup and privacy.
//! (The automatic record of `internal` errors is tested inside the crate, where a panic can
//! be injected: `src/feedback.rs`.)

use std::path::{Path, PathBuf};

use pdftouch_mcp::{Config, MAX_DETAIL, MAX_SUMMARY, Server, Tool, handle_line};
use serde_json::{Value, json};

fn file(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-feedback");
    std::fs::create_dir_all(&dir).expect("the folder is made");
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

fn server(file: &Path) -> Server {
    Server::with_config(Config::default().with_feedback(Some(file.to_path_buf())))
}

fn call(server: &mut Server, tool: &str, arguments: Value) -> Value {
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                         "params": {"name": tool, "arguments": arguments}});
    let reply = handle_line(server, &request.to_string()).expect("a reply");
    let reply: Value = serde_json::from_str(&reply).expect("JSON");
    reply["result"].clone()
}

fn ok(server: &mut Server, tool: &str, arguments: Value) -> Value {
    let result = call(server, tool, arguments);
    assert!(result.get("isError").is_none(), "{tool}: {result}");
    result["structuredContent"].clone()
}

fn err_code(server: &mut Server, tool: &str, arguments: Value) -> String {
    let result = call(server, tool, arguments);
    assert_eq!(result["isError"], true, "{result}");
    let error: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().expect("text")).expect("JSON");
    error["code"].as_str().expect("code").to_owned()
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).expect("the file exists")
}

fn report(server: &mut Server, summary: &str) -> Value {
    ok(
        server,
        "feedback",
        json!({"kind": "bug", "tool": "edit_text", "error_code": "stale", "summary": summary}),
    )
}

#[test]
fn a_new_report_is_a_line_with_a_title_above_it() {
    let path = file("new.md");
    let mut s = server(&path);
    let answer = ok(
        &mut s,
        "feedback",
        json!({"kind": "wrong_result", "tool": "find_text", "error_code": "pdf_error",
               "summary": "Hits  are\noff", "detail": "line one\nline two"}),
    );
    assert_eq!(answer, json!({"id": 1}));
    let text = read(&path);
    assert!(text.starts_with("# MCP feedback"), "{text}");
    let line = text
        .lines()
        .find(|line| line.starts_with("- [ ] #1 "))
        .expect("the record line");
    assert!(
        line.starts_with("- [ ] #1 (wrong_result) find_text — Hits are off · pdf_error · "),
        "{line}"
    );
    assert!(line.ends_with(" · 1×"), "{line}");
    let date = line.rsplit(" · ").nth(1).expect("a date");
    assert_eq!(date.len(), 10);
    assert_eq!(date.matches('-').count(), 2);
    assert!(text.contains("\n  line one line two\n"), "{text}");
    // no tool, no code: dashes
    ok(
        &mut s,
        "feedback",
        json!({"kind": "docs", "summary": "help is thin"}),
    );
    assert!(read(&path).contains("- [ ] #2 (docs) - — help is thin · - · "));
}

#[test]
fn the_same_report_raises_the_counter_in_place() {
    let path = file("dedup.md");
    let mut s = server(&path);
    assert_eq!(report(&mut s, "Stale after edit"), json!({"id": 1}));
    report(&mut s, "something else");
    // case and spaces do not matter
    let again = report(&mut s, "  stale   AFTER edit ");
    assert_eq!(again, json!({"id": 1, "duplicate_of": 1}));
    report(&mut s, "stale after edit");
    let text = read(&path);
    assert_eq!(text.matches("#1 ").count(), 1, "{text}");
    assert!(text.contains("Stale after edit · stale · "), "{text}");
    assert!(
        text.lines()
            .any(|line| line.starts_with("- [ ] #1 ") && line.ends_with(" · 3×")),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.starts_with("- [ ] #2 ") && line.ends_with(" · 1×")),
        "{text}"
    );
    // another tool or code is another report
    let other = ok(
        &mut s,
        "feedback",
        json!({"kind": "bug", "tool": "move_object", "error_code": "stale",
               "summary": "Stale after edit"}),
    );
    assert_eq!(other, json!({"id": 3}));
}

#[test]
fn a_closed_record_does_not_take_duplicates() {
    let path = file("closed.md");
    let mut s = server(&path);
    report(&mut s, "Stale after edit");
    let text = read(&path).replacen("- [ ] #1 ", "- [x] #1 ", 1);
    std::fs::write(&path, text).expect("edited");
    let mut s = server(&path);
    // the developer closed #1; the same report is new now
    assert_eq!(report(&mut s, "Stale after edit"), json!({"id": 2}));
    assert_eq!(report(&mut s, "Stale after edit")["duplicate_of"], 2);
    let text = read(&path);
    assert!(
        text.contains("- [x] #1 ") && text.contains("- [ ] #2 "),
        "{text}"
    );
    let open = ok(&mut s, "feedback_list", json!({}));
    assert_eq!(open["items"].as_array().map(Vec::len), Some(1));
    let closed = ok(&mut s, "feedback_list", json!({"state": "closed"}));
    assert_eq!(closed["items"][0]["id"], 1);
    assert_eq!(closed["items"][0]["closed"], true);
    let all = ok(&mut s, "feedback_list", json!({"state": "all"}));
    assert_eq!(all["items"].as_array().map(Vec::len), Some(2));
}

#[test]
fn a_restart_goes_on_counting_and_recognises_old_reports() {
    let path = file("restart.md");
    let mut s = server(&path);
    report(&mut s, "first");
    report(&mut s, "second");
    drop(s);
    let mut s = server(&path);
    assert_eq!(report(&mut s, "third"), json!({"id": 3}));
    assert_eq!(
        report(&mut s, "second"),
        json!({"id": 2, "duplicate_of": 2})
    );
    let text = read(&path);
    assert!(
        text.lines()
            .any(|line| line.starts_with("- [ ] #2 ") && line.ends_with(" · 2×")),
        "{text}"
    );
    let list = ok(&mut s, "feedback_list", json!({}));
    let ids: Vec<u64> = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert_eq!(ids, [1, 2, 3]);
    let second = &list["items"][1];
    assert_eq!(second["kind"], "bug");
    assert_eq!(second["tool"], "edit_text");
    assert_eq!(second["error_code"], "stale");
    assert_eq!(second["count"], 2);
    assert_eq!(second["summary"], "second");
}

#[test]
fn broken_lines_are_ignored_and_the_file_is_kept() {
    let path = file("broken.md");
    let rubbish = "# my notes\n\nsome words\n- [ ] #x (bug) edit_text — no number · - · 2026-01-01 · 1×\n\
- [ ] #9 (nonsense) edit_text — bad kind · - · 2026-01-01 · 1×\n\
- [ ] #9 (bug) no_such_tool — bad tool · - · 2026-01-01 · 1×\n\
- [?] #9 (bug) edit_text — bad mark · - · 2026-01-01 · 1×\n\
- [ ] #9 (bug) edit_text — no count · - · 2026-01-01\n\
- [ ] #9\n- [ ] #\n- [\n\u{00e9}\u{00e9}\u{00e9}\n\
- [ ] #5 (slow) render_page — a good one · - · 2026-01-01 · 4×\n";
    let rubbish = format!("{rubbish}  a detail line\n");
    std::fs::write(&path, &rubbish).expect("written");
    let mut s = server(&path);
    let list = ok(&mut s, "feedback_list", json!({"state": "all"}));
    assert_eq!(list["items"].as_array().map(Vec::len), Some(1), "{list}");
    assert_eq!(list["items"][0]["id"], 5);
    assert_eq!(list["items"][0]["count"], 4);
    assert_eq!(
        ok(
            &mut s,
            "feedback",
            json!({"kind": "slow", "tool": "render_page", "summary": "a good one"})
        ),
        json!({"id": 5, "duplicate_of": 5})
    );
    assert_eq!(report(&mut s, "new")["id"], 6);
    let text = read(&path);
    assert!(text.starts_with(rubbish.split("- [ ] #5").next().expect("head")));
    assert!(text.contains("a good one · - · 2026-01-01 · 5×\n  a detail line\n"));
}

#[test]
fn lengths_are_limited() {
    let path = file("limits.md");
    let mut s = server(&path);
    let long_summary = "x".repeat(MAX_SUMMARY + 1);
    assert_eq!(
        err_code(
            &mut s,
            "feedback",
            json!({"kind": "bug", "summary": long_summary})
        ),
        "invalid_argument"
    );
    let long_detail = "y".repeat(MAX_DETAIL + 1);
    assert_eq!(
        err_code(
            &mut s,
            "feedback",
            json!({"kind": "bug", "summary": "ok", "detail": long_detail})
        ),
        "invalid_argument"
    );
    assert_eq!(
        err_code(
            &mut s,
            "feedback",
            json!({"kind": "bug", "summary": "  \n "})
        ),
        "invalid_argument"
    );
    assert_eq!(
        err_code(&mut s, "feedback", json!({"kind": "nope", "summary": "ok"})),
        "invalid_argument"
    );
    assert!(!path.exists(), "nothing was written");
    // the limits themselves are fine (characters, not bytes)
    let edge = "é".repeat(MAX_SUMMARY);
    let edge_detail = "d".repeat(MAX_DETAIL);
    ok(
        &mut s,
        "feedback",
        json!({"kind": "bug", "summary": edge, "detail": edge_detail}),
    );
}

#[test]
fn text_in_args_is_stored_only_as_a_hash() {
    let path = file("privacy.md");
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-feedback-root");
    std::fs::create_dir_all(&root).expect("root");
    let config = Config::new(std::slice::from_ref(&root), false)
        .expect("root")
        .with_feedback(Some(path.clone()));
    let mut s = Server::with_config(config);
    let inside = std::fs::canonicalize(&root)
        .expect("canonical")
        .join("sub")
        .join("a.ttf");
    let answer = ok(
        &mut s,
        "feedback",
        json!({"kind": "bug", "tool": "add_text", "error_code": "font_missing_glyph",
               "summary": "glyph missing",
               "args": {"doc": 1, "page": 2, "text": "Secret Invoice 4711",
                        "font": inside.to_string_lossy(), "path": "C:\\Users\\someone\\private\\scan.png",
                        "kinds": ["text"], "nested": {"query": "Secret Name"}}}),
    );
    assert_eq!(answer["id"], 1);
    let text = read(&path);
    assert!(!text.contains("Secret"), "{text}");
    assert!(!text.contains("someone"), "{text}");
    assert!(!text.contains("Users"), "{text}");
    assert!(text.contains("\"text\":\"sha256:"), "{text}");
    assert!(text.contains("\"query\":\"sha256:"), "{text}");
    assert!(text.contains("\"font\":\"sub/a.ttf\""), "{text}");
    assert!(text.contains("\"path\":\"scan.png\""), "{text}");
    assert!(text.contains("\"kinds\":[\"text\"]"), "{text}");
    assert!(text.contains("\"page\":2"), "{text}");
    // the hash is the SHA-256 of the text
    let hash = text
        .split("\"text\":\"sha256:")
        .nth(1)
        .and_then(|rest| rest.get(..12))
        .expect("a hash");
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()), "{hash}");
}

#[test]
fn without_a_file_records_live_in_memory_and_say_so() {
    let mut s = Server::new();
    let first = report(&mut s, "Stale after edit");
    assert_eq!(first["id"], 1);
    let hint = first["hint"].as_str().expect("a hint");
    assert!(hint.contains("--feedback"), "{hint}");
    let again = report(&mut s, "stale after edit");
    assert_eq!(again["duplicate_of"], 1);
    assert!(again["hint"].is_string());
    let list = ok(&mut s, "feedback_list", json!({}));
    assert_eq!(list["items"][0]["count"], 2);
    // with a file there is no such hint
    let path = file("hint.md");
    let mut s = server(&path);
    assert!(report(&mut s, "x").get("hint").is_none());
}

#[test]
fn an_unwritable_file_is_a_hint_not_an_error() {
    // the "file" is a folder: writing fails, the record stays in memory
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-feedback-dir");
    std::fs::create_dir_all(&dir).expect("folder");
    let mut s = server(&dir);
    let answer = report(&mut s, "x");
    assert_eq!(answer["id"], 1);
    assert!(answer["hint"].is_string(), "{answer}");
    assert_eq!(
        ok(&mut s, "feedback_list", json!({}))["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
}

#[test]
fn the_tools_are_listed_and_documented() {
    assert!(Tool::ALL.contains(&Tool::Feedback));
    assert!(Tool::ALL.contains(&Tool::FeedbackList));
    let mut s = Server::new();
    let result = call(&mut s, "help", json!({"topic": "feedback"}));
    let text = result["content"][0]["text"].as_str().expect("text");
    assert!(
        text.contains("--feedback") && text.contains("feedback_list"),
        "{text}"
    );
    let schema = Tool::Feedback.input_schema();
    assert_eq!(schema["required"], json!(["kind", "summary"]));
    assert!(
        schema["properties"]["error_code"]["enum"]
            .as_array()
            .is_some_and(|names| names.contains(&json!("internal")))
    );
}
