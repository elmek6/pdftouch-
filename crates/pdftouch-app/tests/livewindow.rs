//! Live mode in a window drawn without a screen (`docs/MCP.md`, M6b): `screenshot`, the virtual
//! mouse and keyboard, `ui_state`, the refusal while the user is asked, and the one-second rule.
//! One test: Slint takes one platform per process.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::PlatformError;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};

use pdftouch_app::action::Action;
use pdftouch_app::controller::Dialog;
use pdftouch_app::shell::Mode;
use pdftouch_app::slintapp::Headless;
use pdftouch_mcp::renderer_available;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn call(id: u64, tool: &str, arguments: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
    )
}

fn ask(headless: &Headless, id: u64, tool: &str, arguments: &str) -> String {
    let replies = headless.mcp(&call(id, tool, arguments));
    assert_eq!(replies.len(), 1, "one reply to {tool}: {replies:?}");
    replies.into_iter().next().unwrap_or_default()
}

fn is_error(reply: &str) -> bool {
    reply.contains("\"isError\":true")
}

/// The decoded PNG of a screenshot reply: width and height from its header.
fn png_size(reply: &str) -> (u32, u32) {
    let at = reply.find("\"data\":\"").expect("a picture") + 8;
    let data = &reply[at..];
    let data = &data[..data.find('"').expect("the end of the picture")];
    let bytes = decode64(data);
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "a PNG signature");
    let width = u32::from_be_bytes(bytes[16..20].try_into().expect("width"));
    let height = u32::from_be_bytes(bytes[20..24].try_into().expect("height"));
    (width, height)
}

fn decode64(text: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            _ => 63,
        }
    };
    let mut out = Vec::new();
    for chunk in text.as_bytes().chunks(4) {
        let real: Vec<u8> = chunk.iter().copied().filter(|c| *c != b'=').collect();
        let mut n = 0u32;
        for (i, c) in real.iter().enumerate() {
            n |= value(*c) << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..real.len()]);
    }
    out
}

#[test]
fn the_assistant_sees_and_uses_the_window() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(Rc::clone(&window))))
        .expect("the platform is set once");
    let size = (1100u32, 760u32);
    let headless = Headless::new((size.0 as f32, size.1 as f32)).expect("the window is made");
    window.set_size(slint::PhysicalSize::new(size.0, size.1));
    headless.slint_window().show().expect("the window shows");

    // the whole window, and a smaller copy
    let shot = ask(&headless, 1, "screenshot", "{}");
    assert!(!is_error(&shot), "{shot}");
    assert_eq!(png_size(&shot), size);
    let small = ask(&headless, 2, "screenshot", r#"{"max_px":550}"#);
    assert_eq!(png_size(&small), (550, 380));
    // no dialog open
    let none = ask(&headless, 3, "screenshot", r#"{"target":"dialog"}"#);
    assert!(none.contains("not_found"), "{none}");
    // outside the window
    let out = ask(
        &headless,
        4,
        "mouse",
        r#"{"action":"click","at":{"x":5000,"y":10}}"#,
    );
    assert!(out.contains("invalid_argument"), "{out}");

    let state = ask(&headless, 5, "ui_state", "{}");
    assert!(state.contains("\"mode\":\"View\""), "{state}");
    assert!(state.contains("\"selection\":[]"), "{state}");

    if !renderer_available() {
        eprintln!("pdfium.dll yok, sayfa adimlari atlandi (vendor/pdfium.dll)");
        return;
    }
    // a document with a rectangle, in Edit mode
    let made = ask(&headless, 10, "new_document", r#"{"size":"A4","pages":1}"#);
    assert!(!is_error(&made), "{made}");
    headless.with_controller(|ctl| ctl.shell.set_mode(Mode::Edit));
    let doc = {
        let mut key = 0;
        headless.with_controller(|ctl| key = ctl.shell.current().map_or(0, |open| open.key));
        key
    };
    let added = ask(
        &headless,
        11,
        "add_rectangle",
        &format!(
            r#"{{"doc":{doc},"page":1,"rect":{{"left_pt":100,"bottom_pt":500,"right_pt":300,"top_pt":700}},"fill":[1,0,0]}}"#
        ),
    );
    assert!(!is_error(&added), "{added}");
    let area = ask(&headless, 12, "screenshot", r#"{"target":"page_area"}"#);
    assert!(!is_error(&area), "{area}");

    // a click in the middle of the rectangle, in page points, selects it
    let clicked = ask(
        &headless,
        13,
        "mouse",
        r#"{"action":"click","at":{"x":200,"y":600},"coords":"page_pt"}"#,
    );
    assert!(!is_error(&clicked), "{clicked}");
    let state = ask(&headless, 14, "ui_state", "{}");
    assert!(state.contains("\"selection\":[0]"), "{state}");
    assert!(state.contains("\"mode\":\"Edit\""), "{state}");
    assert!(state.contains("\"page\":1"), "{state}");

    // the user's hand is on the mouse: busy; a second later the input goes in
    headless.note_user_input(Instant::now());
    let busy = ask(&headless, 15, "key", r#"{"keys":{"key":"z","ctrl":true}}"#);
    assert!(
        busy.contains("busy") && busy.contains("retryable"),
        "{busy}"
    );
    headless.note_user_input(Instant::now() - Duration::from_secs(2));

    // Ctrl+Z takes the rectangle back
    let undone = ask(&headless, 16, "key", r#"{"keys":{"key":"z","ctrl":true}}"#);
    assert!(!is_error(&undone), "{undone}");
    let objects = ask(
        &headless,
        17,
        "list_objects",
        &format!(r#"{{"doc":{doc},"page":1}}"#),
    );
    assert!(objects.contains("\"objects\":[]"), "{objects}");

    // typing goes into the focused box: the find box
    headless.with_controller(|ctl| ctl.perform(Action::Find));
    let state = ask(&headless, 18, "ui_state", "{}");
    assert!(state.contains("\"focused\":\"find_box\""), "{state}");
    let typed = ask(&headless, 19, "type_text", r#"{"text":"Hello"}"#);
    assert!(!is_error(&typed), "{typed}");
    assert_eq!(headless.find_box_text(), "Hello");
    let long = format!(r#"{{"text":"{}"}}"#, "a".repeat(1001));
    let refused = ask(&headless, 20, "type_text", &long);
    assert!(refused.contains("invalid_argument"), "{refused}");

    // a write asks the user: while the question is open, virtual input may not answer it
    let asked = ask(
        &headless,
        21,
        "save_as",
        &format!(r#"{{"doc":{doc},"path":"pdftouch-m6b-never-written.pdf"}}"#),
    );
    assert!(!is_error(&asked), "{asked}");
    let mut asking = false;
    headless.with_controller(|ctl| asking = matches!(ctl.dialog, Some(Dialog::Approve(_))));
    assert!(asking, "the window asks the user");
    let dialog = ask(&headless, 22, "screenshot", r#"{"target":"dialog"}"#);
    assert!(!is_error(&dialog), "{dialog}");
    let (w, h) = png_size(&dialog);
    assert!(w < size.0 && h < size.1, "only the dialog: {w} x {h}");
    for (id, tool, args) in [
        (23, "mouse", r#"{"action":"click","at":{"x":550,"y":380}}"#),
        (24, "key", r#"{"keys":{"key":"enter"}}"#),
        (25, "type_text", r#"{"text":"x"}"#),
    ] {
        let reply = ask(&headless, id, tool, args);
        assert!(
            reply.contains("denied_by_user") && reply.contains("only the user"),
            "{reply}"
        );
    }
    let state = ask(&headless, 26, "ui_state", "{}");
    assert!(state.contains("\"dialog\":\"Approve\""), "{state}");
    // the user says no; nothing is written
    headless.with_controller(|ctl| {
        if let Some(Dialog::Approve(approval)) = ctl.dialog.take() {
            ctl.approval_answer = Some((approval.job, false));
        }
    });
}
