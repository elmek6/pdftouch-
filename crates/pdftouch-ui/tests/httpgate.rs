//! The window's HTTP gate over real TCP: a request reaches the window as an event, the window's
//! reply comes back, the token is checked, and the port is free again after the stop.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;

use pdftouch_mcp::http::GateEvent;
use pdftouch_ui::httpgate;

fn post(port: u16, token: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read");
    answer
}

fn token_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "pdftouch-gate-test-{}-{name}.txt",
        std::process::id()
    ))
}

#[test]
fn a_request_reaches_the_window_and_the_reply_comes_back() {
    let path = token_file("reply");
    let (events, seen) = mpsc::channel::<GateEvent>();
    let events = std::sync::Mutex::new(events);
    let gate = httpgate::start_on(0, path.clone(), move |event| {
        let _ = events.lock().expect("lock").send(event);
    })
    .expect("the gate starts");
    let token = std::fs::read_to_string(&path).expect("token");
    assert_eq!(token.len(), 64);

    // the "window": answers every line with the same id
    let window = std::thread::spawn(move || {
        let mut replies = None;
        while let Ok(event) = seen.recv() {
            match event {
                GateEvent::Connected(sender) => replies = Some(sender),
                GateEvent::Line(line) => {
                    assert!(line.contains("\"ping\""));
                    let sender = replies.as_ref().expect("connected first");
                    sender
                        .send(r#"{"jsonrpc":"2.0","id":7,"result":{}}"#.to_owned())
                        .expect("reply");
                    return;
                }
                GateEvent::Disconnected => {}
            }
        }
    });
    let answer = post(
        gate.port,
        &token,
        r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#,
    );
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains(r#""id":7"#), "{answer}");
    window.join().expect("window thread");

    let port = gate.port;
    gate.stop();
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", port)).is_ok(),
        "the port is free after the stop"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_wrong_token_is_refused_and_never_reaches_the_window() {
    let path = token_file("token");
    let (events, seen) = mpsc::channel::<GateEvent>();
    let events = std::sync::Mutex::new(events);
    let gate = httpgate::start_on(0, path.clone(), move |event| {
        let _ = events.lock().expect("lock").send(event);
    })
    .expect("the gate starts");
    let answer = post(
        gate.port,
        "not-the-token",
        r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
    );
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(seen.try_recv().is_err(), "no event for a refused request");
    gate.stop();
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_taken_port_gives_a_plain_error() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = taken.local_addr().expect("addr").port();
    let result = httpgate::start_on(port, token_file("taken"), |_| {});
    let message = result.err().expect("an error");
    assert!(message.contains("cannot listen"), "{message}");
}
