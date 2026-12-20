//! The window's HTTP gate over real TCP: a caller that is not on the list is asked about, an
//! allowed one reaches the window, a denied one is refused, and the port is free after the stop.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, mpsc};

use pdftouch_mcp::http::{Allowed, GateEvent};
use pdftouch_ui::httpgate;

fn post(port: u16, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://example.test\r\nUser-Agent: test-agent\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read");
    answer
}

/// A window that answers the question with `allow` and every line with the same id.
fn window(
    allow: bool,
) -> (
    Allowed,
    impl Fn(GateEvent) + Send + 'static,
    mpsc::Receiver<String>,
) {
    let (events, seen) = mpsc::channel::<GateEvent>();
    let (asked, asked_about) = mpsc::channel::<String>();
    let events = Mutex::new(events);
    let allowed: Allowed = Arc::default();
    let on_event = move |event| {
        let _ = events.lock().expect("lock").send(event);
    };
    std::thread::spawn(move || {
        let mut replies = None;
        while let Ok(event) = seen.recv() {
            match event {
                GateEvent::Ask(agent, answer) => {
                    let _ = asked.send(agent.key());
                    let _ = answer.send(allow);
                }
                GateEvent::Connected(sender) => replies = Some(sender),
                GateEvent::Line(_) => {
                    if let Some(sender) = &replies {
                        let _ = sender.send(r#"{"jsonrpc":"2.0","id":7,"result":{}}"#.to_owned());
                    }
                }
                GateEvent::Disconnected => {}
            }
        }
    });
    (allowed, on_event, asked_about)
}

#[test]
fn an_unknown_caller_is_asked_once_and_then_remembered() {
    let (allowed, on_event, asked) = window(true);
    let gate = httpgate::start_on(0, Arc::clone(&allowed), on_event).expect("the gate starts");
    let ping = r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
    let answer = post(gate.port, ping);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains(r#""id":7"#), "{answer}");
    let key = asked.recv().expect("asked about the caller");
    assert_eq!(key, "https://example.test | test-agent");
    assert!(allowed.lock().expect("lock").contains(&key));
    // the second request is not asked about again
    let answer = post(gate.port, ping);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(asked.try_recv().is_err());
    let port = gate.port;
    gate.stop();
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", port)).is_ok(),
        "the port is free after the stop"
    );
}

#[test]
fn a_denied_caller_is_refused_and_not_asked_again_at_once() {
    let (allowed, on_event, asked) = window(false);
    let gate = httpgate::start_on(0, allowed, on_event).expect("the gate starts");
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    assert!(post(gate.port, ping).starts_with("HTTP/1.1 403"));
    assert!(asked.recv().is_ok());
    assert!(post(gate.port, ping).starts_with("HTTP/1.1 403"));
    assert!(asked.try_recv().is_err(), "a denial holds for a while");
    gate.stop();
}

#[test]
fn a_wrong_host_is_refused_without_asking() {
    let (allowed, on_event, asked) = window(true);
    let gate = httpgate::start_on(0, allowed, on_event).expect("the gate starts");
    let mut stream = TcpStream::connect(("127.0.0.1", gate.port)).expect("connect");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: evil.example:{}\r\nContent-Length: {}\r\n\r\n{body}",
        gate.port,
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read");
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(asked.try_recv().is_err());
    gate.stop();
}

#[test]
fn a_taken_port_gives_a_plain_error() {
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = taken.local_addr().expect("addr").port();
    let message = httpgate::start_on(port, Arc::default(), |_| {})
        .err()
        .expect("an error");
    assert!(message.contains("cannot listen"), "{message}");
}
