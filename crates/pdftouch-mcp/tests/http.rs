//! M-7: the HTTP gate over real TCP on 127.0.0.1, with a server of its own behind it (no
//! window). Token, Origin and Host checks, preflight, size and time limits, and that the gate
//! goes on after every bad request.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::Duration;

use pdftouch_mcp::Server;
use pdftouch_mcp::http::{Gate, MAX_BODY_BYTES, new_token, write_token};

const ORIGIN: &str = "https://claude.ai";

/// A gate on a free port, answering `count` connections on a thread of its own; its port and
/// token.
fn gate(count: usize, timeout: Duration) -> (u16, String) {
    let token = new_token().expect("a token");
    let (send, port) = mpsc::channel();
    let kept = token.clone();
    std::thread::spawn(move || {
        let gate = Gate::bind(0, kept, vec![ORIGIN.to_owned()])
            .expect("the gate listens")
            .with_read_timeout(timeout);
        send.send(gate.port()).expect("the port is sent");
        let mut server = Server::new();
        for _ in 0..count {
            let _ = gate.serve_one(&mut server);
        }
    });
    (port.recv().expect("a port"), token)
}

/// Sends raw bytes and reads the whole answer: (status, head, body).
fn raw(port: u16, request: &[u8]) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("a connection");
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .expect("a timeout");
    // a refused request may be answered before all of it is sent
    let _ = stream.write_all(request);
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let text = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    (status, head.to_owned(), body.to_owned())
}

fn post(port: u16, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
    let mut request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    raw(port, request.as_bytes())
}

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;

#[test]
fn the_right_token_gets_an_answer_and_a_wrong_one_403() {
    let (port, token) = gate(4, Duration::from_secs(5));
    let (status, head, body) = post(port, &[("X-Token", &token)], INIT);
    assert_eq!(status, 200, "{head}");
    assert!(body.contains("pdftouch-mcp"), "{body}");
    assert!(
        !head.contains("Access-Control-Allow-Origin"),
        "no Origin, no CORS: {head}"
    );
    let last = if token.ends_with('0') { '1' } else { '0' };
    let wrong = format!("{}{last}", &token[..63]);
    assert_eq!(post(port, &[("X-Token", &wrong)], INIT).0, 403);
    assert_eq!(post(port, &[], INIT).0, 403);
    // a notification has no reply
    let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(post(port, &[("X-Token", &token)], note).0, 202);
}

#[test]
fn origin_and_host_are_checked_and_cors_never_says_star() {
    let (port, token) = gate(5, Duration::from_secs(5));
    let (status, head, _) = post(port, &[("X-Token", &token), ("Origin", ORIGIN)], INIT);
    assert_eq!(status, 200, "{head}");
    assert!(
        head.contains(&format!("Access-Control-Allow-Origin: {ORIGIN}")),
        "{head}"
    );
    assert!(!head.contains("Access-Control-Allow-Origin: *"));
    let evil = post(
        port,
        &[("X-Token", &token), ("Origin", "https://evil.example")],
        INIT,
    );
    assert_eq!(evil.0, 403);
    assert!(!evil.1.contains("Access-Control-Allow-Origin"));
    // DNS rebinding: another name for 127.0.0.1
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: evil.example:{port}\r\nX-Token: {token}\r\nContent-Length: {}\r\n\r\n{INIT}",
        INIT.len()
    );
    assert_eq!(raw(port, request.as_bytes()).0, 403);
    // preflight: allowed origin 204 with the headers, others 403
    let preflight = |origin: &str| {
        format!(
            "OPTIONS /mcp HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: {origin}\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: x-token, content-type\r\nAccess-Control-Request-Private-Network: true\r\n\r\n"
        )
    };
    let (status, head, _) = raw(port, preflight(ORIGIN).as_bytes());
    assert_eq!(status, 204, "{head}");
    assert!(head.to_ascii_lowercase().contains("x-token"), "{head}");
    assert!(head.contains("Access-Control-Allow-Private-Network: true"));
    assert_eq!(
        raw(port, preflight("https://evil.example").as_bytes()).0,
        403
    );
}

#[test]
fn limits_and_bad_requests_do_not_stop_the_gate() {
    let (port, token) = gate(7, Duration::from_millis(400));
    // a body over the limit is refused from its Content-Length alone
    let big = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Token: {token}\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY_BYTES + 1
    );
    assert_eq!(raw(port, big.as_bytes()).0, 413);
    // half a request: the gate stops waiting
    let mut stalled = TcpStream::connect(("127.0.0.1", port)).expect("a connection");
    stalled
        .write_all(b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1")
        .expect("half a request");
    stalled
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    let mut answer = Vec::new();
    let _ = stalled.read_to_end(&mut answer);
    assert!(String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 408"));
    // garbage, no length, wrong method and path
    assert_eq!(raw(port, b"\x00\x01garbage\r\n\r\n").0, 400);
    let nolength =
        format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Token: {token}\r\n\r\n");
    assert_eq!(raw(port, nolength.as_bytes()).0, 411);
    let get = format!("GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    assert_eq!(raw(port, get.as_bytes()).0, 405);
    let elsewhere = format!(
        "POST /other HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Token: {token}\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    assert_eq!(raw(port, elsewhere.as_bytes()).0, 404);
    // and it still answers
    assert_eq!(post(port, &[("X-Token", &token)], INIT).0, 200);
}

#[test]
fn the_token_file_holds_only_the_token() {
    let folder = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp-http-token");
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("deeper").join("token.txt");
    let token = new_token().expect("a token");
    write_token(&path, &token).expect("written");
    assert_eq!(std::fs::read_to_string(&path).expect("read"), token);
}
