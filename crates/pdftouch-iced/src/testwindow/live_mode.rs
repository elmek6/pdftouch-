//! Live mode in a window drawn without a screen (`docs/MCP.md`, M6b): `screenshot`, the virtual
//! mouse and keyboard, `ui_state`, the refusal while the user is asked, and the one-second rule.
//! One test: the clock of the person's own input is one for the whole process.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use pdftouch_mcp::http::GateEvent;
use pdftouch_mcp::renderer_available;
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::Dialog;
use pdftouch_ui::shell::Mode;

use super::TestWindow;
use crate::{Message, live};

struct Assistant {
    window: TestWindow,
    replies: Receiver<String>,
    next: u64,
}

impl Assistant {
    fn connect(mut window: TestWindow) -> Self {
        let (sender, replies) = mpsc::channel();
        window.app.bridge.queue(GateEvent::Connected(sender));
        window.send(Message::LiveWake);
        Self {
            window,
            replies,
            next: 0,
        }
    }

    /// Call a tool and give its one reply.
    fn ask(&mut self, tool: &str, arguments: &str) -> String {
        self.next += 1;
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#,
            self.next
        );
        self.window.app.bridge.queue(GateEvent::Line(line));
        self.window.send(Message::LiveWake);
        let replies: Vec<String> = self.replies.try_iter().collect();
        assert_eq!(replies.len(), 1, "one reply to {tool}: {replies:?}");
        replies.into_iter().next().unwrap_or_default()
    }
}

fn is_error(reply: &str) -> bool {
    reply.contains("\"isError\":true")
}

/// The width and height of the picture in a screenshot reply, from its PNG header.
fn png_size(reply: &str) -> (u32, u32) {
    let at = reply.find("\"data\":\"").expect("a picture") + 8;
    // the 24 bytes up to the height are the first 32 base64 letters
    let head = decode64(&reply[at..at + 32]);
    assert_eq!(&head[..8], b"\x89PNG\r\n\x1a\n", "a PNG signature");
    let width = u32::from_be_bytes(head[16..20].try_into().expect("width"));
    let height = u32::from_be_bytes(head[20..24].try_into().expect("height"));
    (width, height)
}

fn decode64(text: &str) -> Vec<u8> {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    for chunk in text.as_bytes().chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            let value = LETTERS.find(char::from(*c)).expect("a base64 letter");
            n |= (value as u32) << (18 - 6 * i);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..]);
    }
    out
}

#[test]
fn the_assistant_sees_and_uses_the_window() {
    let size = (1100u32, 760u32);
    let mut ai = Assistant::connect(TestWindow::new(size.0 as f32, size.1 as f32));
    live::set_user_input(None);

    // the whole window, and a smaller copy
    let shot = ai.ask("screenshot", "{}");
    assert!(!is_error(&shot), "{shot}");
    assert_eq!(png_size(&shot), size);
    let small = ai.ask("screenshot", r#"{"max_px":550}"#);
    assert_eq!(png_size(&small), (550, 380));
    // no dialog open
    let none = ai.ask("screenshot", r#"{"target":"dialog"}"#);
    assert!(none.contains("not_found"), "{none}");
    // outside the pages
    let out = ai.ask("mouse", r#"{"action":"click","at":{"x":5000,"y":10}}"#);
    assert!(is_error(&out), "{out}");

    let state = ai.ask("ui_state", "{}");
    assert!(state.contains("\"mode\":\"View\""), "{state}");
    assert!(state.contains("\"selection\":[]"), "{state}");

    if !renderer_available() {
        eprintln!("no pdfium.dll (vendor/pdfium.dll): the page steps are skipped");
        return;
    }
    // a document with a rectangle, in Edit mode
    let made = ai.ask("new_document", r#"{"size":"A4","pages":1}"#);
    assert!(!is_error(&made), "{made}");
    ai.window.with(|ctl| ctl.shell.set_mode(Mode::Edit));
    let doc = ai.window.app.ctl.shell.current().map_or(0, |open| open.key);
    let added = ai.ask(
        "add_rectangle",
        &format!(
            r#"{{"doc":{doc},"page":1,"rect":{{"left_pt":100,"bottom_pt":500,"right_pt":300,"top_pt":700}},"fill":[1,0,0]}}"#
        ),
    );
    assert!(!is_error(&added), "{added}");
    let area = ai.ask("screenshot", r#"{"target":"page_area"}"#);
    assert!(!is_error(&area), "{area}");
    let (w, h) = png_size(&area);
    assert!(w < size.0 && h < size.1, "only the page area: {w} x {h}");

    // a click in the middle of the rectangle, in page points, selects it
    let clicked = ai.ask(
        "mouse",
        r#"{"action":"click","at":{"x":200,"y":600},"coords":"page_pt"}"#,
    );
    assert!(!is_error(&clicked), "{clicked}");
    let state = ai.ask("ui_state", "{}");
    assert!(state.contains("\"selection\":[0]"), "{state}");
    assert!(state.contains("\"mode\":\"Edit\""), "{state}");
    assert!(state.contains("\"page\":1"), "{state}");

    // the user's hand is on the mouse: busy; a second later the input goes in
    live::set_user_input(Some(Instant::now()));
    let busy = ai.ask("key", r#"{"keys":{"key":"z","ctrl":true}}"#);
    assert!(
        busy.contains("busy") && busy.contains("retryable"),
        "{busy}"
    );
    live::set_user_input(Instant::now().checked_sub(Duration::from_secs(2)));

    // Ctrl+Z takes the rectangle back
    let undone = ai.ask("key", r#"{"keys":{"key":"z","ctrl":true}}"#);
    assert!(!is_error(&undone), "{undone}");
    let objects = ai.ask("list_objects", &format!(r#"{{"doc":{doc},"page":1}}"#));
    assert!(objects.contains("\"objects\":[]"), "{objects}");

    // the find box has the keyboard, and `ui_state` says so
    ai.window.send(Message::Perform(Action::Find));
    let state = ai.ask("ui_state", "{}");
    assert!(state.contains("\"focused\":\"find_box\""), "{state}");
    let typed = ai.ask("type_text", r#"{"text":"Hel"}"#);
    assert!(!is_error(&typed), "{typed}");
    let typed = ai.ask("type_text", r#"{"text":"lo"}"#);
    assert!(!is_error(&typed), "{typed}");
    assert_eq!(ai.window.app.ctl.find_text, "Hello");

    // the page box: digits go to the end, a new line goes to that page
    ai.window.with(|ctl| {
        let _ = ctl.shell.new_sized(595.0, 842.0);
    });
    ai.window.send(Message::Perform(Action::GoToPage));
    let held = ai.window.app.snapshot.page_box.clone();
    let typed = ai.ask("type_text", r#"{"text":"9"}"#);
    assert!(!is_error(&typed), "{typed}");
    assert_eq!(ai.window.app.snapshot.page_box, format!("{held}9"));
    let entered = ai.ask("type_text", r#"{"text":"\n"}"#);
    assert!(!is_error(&entered), "{entered}");
    assert!(!ai.window.app.page_typing);

    // the property panel: the title of the document, typed and entered
    ai.window.with(|ctl| ctl.shell.set_mode(Mode::Edit));
    let title = ai
        .window
        .app
        .panels
        .line_named("Title")
        .expect("the title row");
    ai.window.send(Message::PropClicked(title));
    let typed = ai.ask("type_text", r#"{"text":"Report\n"}"#);
    assert!(!is_error(&typed), "{typed}");
    assert!(!ai.window.app.panels.editing());
    assert!(ai.window.app.panels.value_of("Title") == Some("Report"));
    let long = format!(r#"{{"text":"{}"}}"#, "a".repeat(1001));
    let refused = ai.ask("type_text", &long);
    assert!(refused.contains("invalid_argument"), "{refused}");

    // a write asks the user: while the question is open, virtual input may not answer it
    let asked = ai.ask(
        "save_as",
        &format!(r#"{{"doc":{doc},"path":"pdftouch-m6b-never-written.pdf"}}"#),
    );
    assert!(!is_error(&asked), "{asked}");
    assert!(
        matches!(ai.window.app.ctl.dialog, Some(Dialog::Approve(_))),
        "the window asks the user"
    );
    let dialog = ai.ask("screenshot", r#"{"target":"dialog"}"#);
    assert!(!is_error(&dialog), "{dialog}");
    let (w, h) = png_size(&dialog);
    assert!(w < size.0 && h < size.1, "only the dialog: {w} x {h}");
    for (tool, arguments) in [
        ("mouse", r#"{"action":"click","at":{"x":550,"y":380}}"#),
        ("key", r#"{"keys":{"key":"enter"}}"#),
        ("type_text", r#"{"text":"x"}"#),
    ] {
        let reply = ai.ask(tool, arguments);
        assert!(
            reply.contains("denied_by_user") && reply.contains("only the user"),
            "{reply}"
        );
    }
    let state = ai.ask("ui_state", "{}");
    assert!(state.contains("\"dialog\":\"Approve\""), "{state}");
    // the user says no; nothing is written
    ai.window.with(|ctl| {
        if let Some(Dialog::Approve(approval)) = ctl.dialog.take() {
            ctl.approval_answer = Some((approval.job, false));
        }
    });
    assert!(!std::path::Path::new("pdftouch-m6b-never-written.pdf").exists());
}
