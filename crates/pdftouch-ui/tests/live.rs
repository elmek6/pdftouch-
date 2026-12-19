//! Live mode without the window and without the pipe (`docs/MCP.md`, M6a): the window's MCP
//! server works on the open tabs, the user and the assistant share one undo stack, a write
//! waits for Allow/Deny, and `run_action` refuses what it must.
//!
//! The replies are read as text: `serde_json` belongs to `pdftouch-mcp` alone (layer rule).

use std::path::PathBuf;

use pdftouch_mcp::{Server, handle_line, renderer_available};
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{Controller, Dialog};
use pdftouch_ui::dialogform::{self, Event};
use pdftouch_ui::live::Live;
use pdftouch_ui::shell::Mode;
use pdftouch_ui::store::Store;

macro_rules! pdfium {
    () => {
        if !renderer_available() {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
    };
}

/// A window's controller in Edit mode and its live server, with files below `name`'s folder.
fn live(name: &str) -> (Controller, Live, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("live-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a folder for the test");
    let mut ctl = Controller::new(Store::in_memory());
    ctl.shell.set_mode(Mode::Edit);
    (ctl, Live::with_roots(std::slice::from_ref(&root)), root)
}

/// One `tools/call` line.
fn call(id: u64, tool: &str, arguments: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
    )
}

/// The only reply to a line.
fn ask(ctl: &mut Controller, live: &mut Live, line: &str) -> String {
    let replies = live.handle(ctl, line);
    assert_eq!(replies.len(), 1, "one reply to {line}: {replies:?}");
    replies.into_iter().next().unwrap_or_default()
}

/// The number after `"key":` in the structured part of a reply.
fn number(reply: &str, key: &str) -> u64 {
    let pattern = format!("\"{key}\":");
    let at = reply.find(&pattern).expect("the key is in the reply") + pattern.len();
    reply[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .expect("a number")
}

fn is_error(reply: &str) -> bool {
    reply.contains("\"isError\":true")
}

/// The authors of the history, oldest first, as the reply lists them.
fn authors(reply: &str) -> Vec<&'static str> {
    let structured = &reply[reply.find("structuredContent").unwrap_or(0)..];
    let steps = &structured[structured.find("\"steps\"").unwrap_or(0)..];
    let mut found = Vec::new();
    let mut rest = steps;
    while let Some(at) = rest.find("\"by\":\"") {
        rest = &rest[at + 6..];
        found.push(if rest.starts_with("ai") { "ai" } else { "user" });
    }
    found
}

#[test]
fn a_document_made_by_the_assistant_is_a_tab_of_the_window() {
    pdfium!();
    let (mut ctl, mut live, _) = live("tab");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(1, "new_document", r#"{"size":"A4","pages":1}"#),
    );
    assert!(!is_error(&reply), "{reply}");
    assert_eq!(ctl.shell.docs().len(), 1);
    let doc = number(&reply, "doc");
    assert_eq!(ctl.shell.current().map(|open| open.key), Some(doc));
    let reply = ask(&mut ctl, &mut live, &call(2, "list_documents", "{}"));
    assert!(reply.contains(&format!("\"doc\":{doc}")), "{reply}");
}

#[test]
fn the_user_and_the_assistant_share_one_undo_stack() {
    pdfium!();
    let (mut ctl, mut live, _) = live("undo");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    // the user adds a page, then the assistant a rectangle
    ctl.perform(Action::DuplicatePage);
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(
            1,
            "add_rectangle",
            &format!(
                r#"{{"doc":{doc},"page":1,"rect":{{"left_pt":10,"bottom_pt":10,"right_pt":50,"top_pt":40}},"fill":[1,0,0]}}"#
            ),
        ),
    );
    assert!(!is_error(&reply), "{reply}");
    let history = ask(
        &mut ctl,
        &mut live,
        &call(2, "history", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert_eq!(authors(&history), ["user", "ai"], "{history}");
    assert!(history.contains("add_rectangle page 1"), "{history}");
    // Ctrl+Z takes back the newest step, the assistant's
    ctl.perform(Action::Undo);
    let history = ask(
        &mut ctl,
        &mut live,
        &call(3, "history", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert_eq!(authors(&history), ["user"], "{history}");
    // the tool's undo takes back the user's step
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(4, "undo", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert!(!is_error(&reply), "{reply}");
    assert_eq!(ctl.shell.page_count(), 1);
    // and redo brings the user's step back, still the user's
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(5, "redo", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert!(!is_error(&reply), "{reply}");
    let history = ask(
        &mut ctl,
        &mut live,
        &call(6, "history", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert_eq!(authors(&history), ["user"], "{history}");
    // a step of the user after the assistant's call is the user's again
    ctl.perform(Action::DuplicatePage);
    let history = ask(
        &mut ctl,
        &mut live,
        &call(7, "history", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert_eq!(authors(&history), ["user", "user"], "{history}");
}

#[test]
fn a_base64_picture_is_added_in_live_mode_and_undone() {
    pdfium!();
    let (mut ctl, mut live, _) = live("image-data");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    // a 1 x 1 PNG, as an extension without a file system would send it
    let data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(
            1,
            "add_image",
            &format!(
                r#"{{"doc":{doc},"page":1,"data":"{data}","rect":{{"left_pt":10,"bottom_pt":10,"right_pt":50,"top_pt":40}}}}"#
            ),
        ),
    );
    assert!(!is_error(&reply), "{reply}");
    let index = number(&reply, "index");
    let version = number(&reply, "page_version");
    let object = ask(
        &mut ctl,
        &mut live,
        &call(
            2,
            "get_object",
            &format!(r#"{{"doc":{doc},"page":1,"page_version":{version},"index":{index}}}"#),
        ),
    );
    assert!(
        !is_error(&object) && object.contains(r#""kind":"image""#),
        "{object}"
    );
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(3, "undo", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert!(!is_error(&reply), "{reply}");
    let listed = ask(
        &mut ctl,
        &mut live,
        &call(4, "list_objects", &format!(r#"{{"doc":{doc},"page":1}}"#)),
    );
    assert!(!listed.contains(r#""kind":"image""#), "{listed}");
}

#[test]
fn a_write_waits_for_the_user_and_allow_writes() {
    pdfium!();
    let (mut ctl, mut live, root) = live("allow");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(
            1,
            "save_as",
            &format!(r#"{{"doc":{doc},"path":"out.pdf"}}"#),
        ),
    );
    assert!(!is_error(&reply), "{reply}");
    let job = number(&reply, "job");
    let Some(Dialog::Approve(approval)) = &ctl.dialog else {
        panic!("the window asks");
    };
    assert_eq!(approval.job, job);
    assert!(
        approval.question.contains("out.pdf"),
        "{}",
        approval.question
    );
    let status = ask(&mut ctl, &mut live, &call(2, "status", "{}"));
    assert!(status.contains("\"waiting_for\":\"user\""), "{status}");
    // the tools may not change the document while the user is asked
    let busy = ask(
        &mut ctl,
        &mut live,
        &call(
            3,
            "insert_pages",
            &format!(r#"{{"doc":{doc},"at":1,"size":"A4","count":1}}"#),
        ),
    );
    assert!(busy.contains("busy"), "{busy}");
    assert!(!root.join("out.pdf").exists());
    dialogform::handle(&mut ctl, Event::Ok);
    assert!(ctl.dialog.is_none());
    assert!(live.has_work(&ctl));
    live.pump(&mut ctl);
    assert!(root.join("out.pdf").is_file());
    let done = ask(
        &mut ctl,
        &mut live,
        &call(4, "status", &format!(r#"{{"job":{job}}}"#)),
    );
    assert!(done.contains("\"state\":\"done\""), "{done}");
    let status = ask(&mut ctl, &mut live, &call(5, "status", "{}"));
    assert!(status.contains("\"waiting_for\":\"nothing\""), "{status}");
}

#[test]
fn a_write_the_user_denies_is_denied_by_user() {
    pdfium!();
    let (mut ctl, mut live, root) = live("deny");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(
            1,
            "export_pages",
            &format!(r#"{{"doc":{doc},"pages":[1],"path":"part.pdf"}}"#),
        ),
    );
    let job = number(&reply, "job");
    assert!(matches!(ctl.dialog, Some(Dialog::Approve(_))));
    assert_eq!(dialogform::cancel_text(&ctl), "Deny");
    dialogform::handle(&mut ctl, Event::Cancel);
    live.pump(&mut ctl);
    let failed = ask(
        &mut ctl,
        &mut live,
        &call(2, "status", &format!(r#"{{"job":{job}}}"#)),
    );
    assert!(failed.contains("\"state\":\"failed\""), "{failed}");
    assert!(failed.contains("denied_by_user"), "{failed}");
    assert!(!root.join("part.pdf").exists());
}

#[test]
fn a_parked_wait_is_answered_when_the_user_allows() {
    pdfium!();
    let (mut ctl, mut live, root) = live("wait");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(1, "save_as", &format!(r#"{{"doc":{doc},"path":"w.pdf"}}"#)),
    );
    let job = number(&reply, "job");
    let parked = live.handle(
        &mut ctl,
        &call(2, "wait", &format!(r#"{{"job":{job},"timeout_ms":60000}}"#)),
    );
    assert!(parked.is_empty(), "the wait is parked: {parked:?}");
    dialogform::handle(&mut ctl, Event::Ok);
    let replies = live.pump(&mut ctl);
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert!(replies[0].contains("\"state\":\"done\""), "{replies:?}");
    assert!(root.join("w.pdf").is_file());
}

#[test]
fn a_cancelled_write_closes_its_question() {
    pdfium!();
    let (mut ctl, mut live, _) = live("cancel");
    ctl.new_blank();
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(1, "save_as", &format!(r#"{{"doc":{doc},"path":"c.pdf"}}"#)),
    );
    let job = number(&reply, "job");
    assert!(ctl.dialog.is_some());
    ask(
        &mut ctl,
        &mut live,
        &call(2, "cancel", &format!(r#"{{"job":{job}}}"#)),
    );
    assert!(ctl.dialog.is_none());
}

#[test]
fn run_action_runs_a_command_and_refuses_windows_and_files() {
    pdfium!();
    let (mut ctl, mut live, _) = live("action");
    // nothing open: zooming is not possible now
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(1, "run_action", r#"{"action":"zoom_in"}"#),
    );
    assert!(reply.contains("unavailable"), "{reply}");
    ctl.new_blank();
    let zoom = ctl.shell.zoom();
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(2, "run_action", r#"{"action":"zoom_in"}"#),
    );
    assert!(!is_error(&reply), "{reply}");
    assert!(ctl.shell.zoom() > zoom);
    for refused in ["open", "save_as", "print", "exit", "layout", "insert_page"] {
        let reply = ask(
            &mut ctl,
            &mut live,
            &call(3, "run_action", &format!(r#"{{"action":"{refused}"}}"#)),
        );
        assert!(reply.contains("invalid_argument"), "{refused}: {reply}");
    }
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(4, "run_action", r#"{"action":"no_such_thing"}"#),
    );
    assert!(reply.contains("invalid_argument"), "{reply}");
    // a command that edits is the assistant's step
    let doc = ctl
        .shell
        .current()
        .map(|open| open.key)
        .expect("a document");
    let reply = ask(
        &mut ctl,
        &mut live,
        &call(5, "run_action", r#"{"action":"duplicate_page"}"#),
    );
    assert!(!is_error(&reply), "{reply}");
    let history = ask(
        &mut ctl,
        &mut live,
        &call(6, "history", &format!(r#"{{"doc":{doc}}}"#)),
    );
    assert_eq!(authors(&history), ["ai"], "{history}");
}

#[test]
fn the_tool_list_names_the_window_commands() {
    let (mut ctl, mut live, _) = live("list");
    let reply = ask(
        &mut ctl,
        &mut live,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    );
    assert!(reply.contains("\"run_action\""), "{reply}");
    assert!(reply.contains("\"zoom_in\""), "{reply}");
}

#[test]
fn headless_run_action_is_unavailable() {
    let mut server = Server::new();
    let reply = handle_line(
        &mut server,
        &call(1, "run_action", r#"{"action":"zoom_in"}"#),
    )
    .unwrap_or_default();
    assert!(reply.contains("unavailable"), "{reply}");
}

#[test]
fn the_bridge_answers_alone_when_no_window_listens() {
    let mut server = Server::new();
    let offline = |server: &mut Server, line: &str| {
        pdftouch_mcp::live::offline_reply(server, line).unwrap_or_default()
    };
    let reply = offline(&mut server, &call(1, "help", "{}"));
    assert!(!is_error(&reply), "{reply}");
    let reply = offline(&mut server, &call(2, "status", "{}"));
    assert!(!is_error(&reply), "{reply}");
    let reply = offline(&mut server, &call(3, "list_documents", "{}"));
    assert!(
        reply.contains("unavailable") && reply.contains("open PDF Touch+"),
        "{reply}"
    );
    let reply = offline(
        &mut server,
        r#"{"jsonrpc":"2.0","id":4,"method":"initialize","params":{}}"#,
    );
    assert!(reply.contains("instructions"), "{reply}");
}

#[test]
fn the_title_says_when_an_assistant_is_connected() {
    let mut ctl = Controller::new(Store::in_memory());
    ctl.ai_connected = true;
    let title = ctl.new_title().unwrap_or_default();
    assert!(title.ends_with("AI connected"), "{title}");
}

#[test]
fn the_pipe_names_are_local_pipes_of_this_user() {
    use pdftouch_mcp::live::{PipeWay, pipe_name};
    let to = pipe_name(PipeWay::ToWindow);
    let from = pipe_name(PipeWay::FromWindow);
    assert!(
        to.starts_with(r"\\.\pipe\pdftouch-") && to.ends_with("-in"),
        "{to}"
    );
    assert!(
        from.starts_with(r"\\.\pipe\pdftouch-") && from.ends_with("-out"),
        "{from}"
    );
}

#[test]
fn a_line_with_a_byte_order_mark_is_read() {
    let mut server = Server::new();
    let reply = handle_line(
        &mut server,
        "\u{feff}{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}",
    )
    .unwrap_or_default();
    assert!(reply.contains("\"result\""), "{reply}");
}

#[test]
fn live_mode_files_are_limited_to_the_project_folder() {
    let folder = pdftouch_ui::live::project_folder();
    assert!(folder.join("Cargo.toml").is_file(), "{}", folder.display());
    assert!(folder.join("AGENTS.md").is_file());
}
