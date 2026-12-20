//! The HTTP gate (M-7, `pdftouch-mcp --http <port>`): JSON-RPC over plain HTTP for a client
//! that cannot start a process or open a pipe, such as an assistant inside a browser.
//!
//! One request, one answer, one at a time, and only on `127.0.0.1`. Every request must carry
//! the token (`X-Token`) that was written to the token file at start; the `Host` header must
//! name this port on the loopback address (against DNS rebinding); a request that comes with an
//! `Origin` is answered only when that origin is on the list given with `--allow-origin`, and
//! then with that origin alone in `Access-Control-Allow-Origin` (never `*`). Headers, body and
//! reading time are capped. The token is never written to a log.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{Server, handle_line, pump};

/// The most header bytes a request may have.
pub const MAX_HEADER_BYTES: usize = 16 * 1024;
/// The most body bytes a request may have (an `add_image` of 8 MB in base64 fits).
pub const MAX_BODY_BYTES: usize = 12 * 1024 * 1024;
/// How long reading one request may take, from its first byte to its last.
pub const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// Who is calling, as far as the headers say (no name is sent with a request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// The page or extension the request comes from (`Origin`); none for a program.
    pub origin: Option<String>,
    /// The `User-Agent` header (empty when there is none).
    pub user_agent: String,
}

impl Agent {
    /// The text the list of allowed agents keeps.
    pub fn key(&self) -> String {
        format!(
            "{} | {}",
            self.origin.as_deref().unwrap_or("program"),
            self.user_agent
        )
    }
}

/// What answers the JSON-RPC lines: the window (live mode) or a server of its own.
pub trait Backend {
    /// Whether this caller may use the backend (the window asks the person the first time).
    fn authorize(&mut self, _agent: &Agent) -> bool {
        true
    }

    /// The reply to one line, or `None` for a notification.
    fn exchange(&mut self, line: &str) -> Option<String>;

    /// Called while no connection waits (every moment of [`Gate::run_until`]).
    fn idle(&mut self) {}
}

impl Backend for Server {
    fn exchange(&mut self, line: &str) -> Option<String> {
        let reply = handle_line(self, line);
        // a job moves on a step with every request (wait runs it to the end)
        let _ = pump(self);
        reply
    }
}

/// A fresh token: 32 random bytes from the operating system, as 64 hex digits.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("no random numbers: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Where the token is written when `--token-file` is not given:
/// `%LOCALAPPDATA%\PDFTouch\mcp-http-token.txt`.
pub fn default_token_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("PDFTouch").join("mcp-http-token.txt")
}

/// Writes the token (and nothing else) to its file, making the folder when needed.
pub fn write_token(path: &Path, token: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, token)
}

/// Equal without telling, by its time, how much of a guess was right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The listening gate.
pub struct Gate {
    listener: TcpListener,
    port: u16,
    /// The token every request must carry; none when the window asks the person instead.
    token: Option<String>,
    /// Any origin may call (the backend decides who is let in).
    any_origin: bool,
    origins: Vec<String>,
    read_timeout: Duration,
}

/// A request as far as the gate reads it.
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Why a request is not answered by the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    BadRequest,
    Forbidden,
    NotFound,
    MethodNotAllowed,
    Timeout,
    LengthRequired,
    TooLarge,
    HeadersTooLarge,
}

impl Refusal {
    fn status(self) -> (u16, &'static str) {
        match self {
            Self::BadRequest => (400, "Bad Request"),
            Self::Forbidden => (403, "Forbidden"),
            Self::NotFound => (404, "Not Found"),
            Self::MethodNotAllowed => (405, "Method Not Allowed"),
            Self::Timeout => (408, "Request Timeout"),
            Self::LengthRequired => (411, "Length Required"),
            Self::TooLarge => (413, "Content Too Large"),
            Self::HeadersTooLarge => (431, "Request Header Fields Too Large"),
        }
    }
}

impl Gate {
    /// Listens on `127.0.0.1:port` (0: a free port, see [`Gate::port`]).
    pub fn bind(port: u16, token: String, origins: Vec<String>) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        Ok(Self {
            listener,
            port,
            token: Some(token),
            any_origin: false,
            origins: origins
                .into_iter()
                .map(|origin| origin.trim_end_matches('/').to_ascii_lowercase())
                .collect(),
            read_timeout: READ_TIMEOUT,
        })
    }

    /// The gate of the window: no token and any origin; [`Backend::authorize`] decides, by asking
    /// the person the first time a caller comes. The `Host` check stays (DNS rebinding).
    #[must_use]
    pub fn asking_the_person(mut self) -> Self {
        self.token = None;
        self.any_origin = true;
        self
    }

    /// The same gate with another reading time limit (tests).
    #[must_use]
    pub fn with_read_timeout(mut self, limit: Duration) -> Self {
        self.read_timeout = limit;
        self
    }

    /// Whether an origin (lower case, no trailing slash) is on the list. `chrome-extension://*`
    /// admits every browser extension (its id is not known beforehand); the token still decides.
    fn origin_allowed(&self, origin: &str) -> bool {
        self.any_origin
            || self.origins.iter().any(|allowed| allowed == origin)
            || (origin.starts_with("chrome-extension://")
                && self
                    .origins
                    .iter()
                    .any(|allowed| allowed == "chrome-extension://*"))
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Answers connections until the listener fails.
    pub fn run(&self, backend: &mut dyn Backend) {
        loop {
            if self.serve_one(backend).is_err() {
                // a client that went away is not the gate's failure; go on
                continue;
            }
        }
    }

    /// Answers connections until `stop` is set (the window's switch). The listener is polled,
    /// so the switch takes effect within a moment and the port is free again when this returns.
    pub fn run_until(&self, backend: &mut dyn Backend, stop: &std::sync::atomic::AtomicBool) {
        use std::sync::atomic::Ordering;
        if self.listener.set_nonblocking(true).is_err() {
            return;
        }
        while !stop.load(Ordering::SeqCst) {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    // an accepted socket may inherit the listener's non-blocking mode
                    if stream.set_nonblocking(false).is_ok() {
                        let _ = self.serve_stream(stream, backend);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    backend.idle();
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// Accepts one connection and answers its one request.
    pub fn serve_one(&self, backend: &mut dyn Backend) -> io::Result<()> {
        let (stream, _) = self.listener.accept()?;
        self.serve_stream(stream, backend)
    }

    fn serve_stream(&self, mut stream: TcpStream, backend: &mut dyn Backend) -> io::Result<()> {
        let started = Instant::now();
        stream.set_read_timeout(Some(self.read_timeout))?;
        stream.set_write_timeout(Some(self.read_timeout))?;
        let request = match self.read_request(&mut stream, started) {
            Ok(request) => request,
            Err(refusal) => return refuse(&mut stream, refusal, None),
        };
        self.answer(&mut stream, &request, backend)
    }

    fn answer(
        &self,
        stream: &mut TcpStream,
        request: &Request,
        backend: &mut dyn Backend,
    ) -> io::Result<()> {
        // DNS rebinding: a page of another name that resolves to 127.0.0.1 sends its own Host
        let host = request
            .header("host")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let hosts = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !hosts.contains(&host) {
            return refuse(stream, Refusal::Forbidden, None);
        }
        let origin = match request.header("origin") {
            None => None,
            Some(origin) => {
                let origin = origin.trim_end_matches('/').to_ascii_lowercase();
                if !self.origin_allowed(&origin) {
                    return refuse(stream, Refusal::Forbidden, None);
                }
                Some(origin)
            }
        };
        if request.method == "OPTIONS" {
            let mut headers = vec![
                ("Access-Control-Allow-Methods", "POST, OPTIONS".to_owned()),
                (
                    "Access-Control-Allow-Headers",
                    "content-type, x-token, mcp-protocol-version, mcp-session-id".to_owned(),
                ),
                ("Access-Control-Max-Age", "600".to_owned()),
            ];
            if request.header("access-control-request-private-network") == Some("true") {
                headers.push(("Access-Control-Allow-Private-Network", "true".to_owned()));
            }
            return respond(
                stream,
                (204, "No Content"),
                origin.as_deref(),
                &headers,
                b"",
            );
        }
        if request.method != "POST" {
            return refuse(stream, Refusal::MethodNotAllowed, origin.as_deref());
        }
        if !matches!(request.path.as_str(), "/" | "/mcp") {
            return refuse(stream, Refusal::NotFound, origin.as_deref());
        }
        if let Some(wanted) = &self.token {
            let token = request.header("x-token").unwrap_or_default();
            if !same(token.as_bytes(), wanted.as_bytes()) {
                return refuse(stream, Refusal::Forbidden, origin.as_deref());
            }
        }
        let agent = Agent {
            origin: origin.clone(),
            user_agent: request
                .header("user-agent")
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect(),
        };
        if !backend.authorize(&agent) {
            return refuse(stream, Refusal::Forbidden, origin.as_deref());
        }
        let Ok(line) = std::str::from_utf8(&request.body) else {
            return refuse(stream, Refusal::BadRequest, origin.as_deref());
        };
        // one JSON-RPC message per line on the other side
        let line = line.replace(['\r', '\n'], " ");
        match backend.exchange(&line) {
            Some(reply) => respond(
                stream,
                (200, "OK"),
                origin.as_deref(),
                &[("Content-Type", "application/json".to_owned())],
                reply.as_bytes(),
            ),
            None => respond(stream, (202, "Accepted"), origin.as_deref(), &[], b""),
        }
    }

    fn read_request(&self, stream: &mut TcpStream, started: Instant) -> Result<Request, Refusal> {
        let mut data: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 8192];
        let head_end = loop {
            if let Some(end) = find(&data, b"\r\n\r\n") {
                break end;
            }
            if data.len() > MAX_HEADER_BYTES {
                return Err(Refusal::HeadersTooLarge);
            }
            let read = self.read_some(stream, &mut chunk, started)?;
            data.extend_from_slice(chunk.get(..read).unwrap_or_default());
        };
        if head_end > MAX_HEADER_BYTES {
            return Err(Refusal::HeadersTooLarge);
        }
        let head = std::str::from_utf8(data.get(..head_end).unwrap_or_default())
            .map_err(|_| Refusal::BadRequest)?;
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (Some(method), Some(target), Some(version)) =
            (first.next(), first.next(), first.next())
        else {
            return Err(Refusal::BadRequest);
        };
        if !version.starts_with("HTTP/1.") || first.next().is_some() {
            return Err(Refusal::BadRequest);
        }
        let mut headers = Vec::new();
        for line in lines {
            let (name, value) = line.split_once(':').ok_or(Refusal::BadRequest)?;
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
        }
        let path = target.split('?').next().unwrap_or_default().to_owned();
        let mut request = Request {
            method: method.to_owned(),
            path,
            headers,
            body: Vec::new(),
        };
        if request.header("transfer-encoding").is_some() {
            return Err(Refusal::LengthRequired);
        }
        let length = match request.header("content-length") {
            Some(text) => text.parse::<usize>().map_err(|_| Refusal::BadRequest)?,
            None if request.method == "POST" => return Err(Refusal::LengthRequired),
            None => 0,
        };
        if length > MAX_BODY_BYTES {
            return Err(Refusal::TooLarge);
        }
        let mut body = data.split_off(head_end.saturating_add(4).min(data.len()));
        while body.len() < length {
            let read = self.read_some(stream, &mut chunk, started)?;
            body.extend_from_slice(chunk.get(..read).unwrap_or_default());
        }
        body.truncate(length);
        request.body = body;
        Ok(request)
    }

    /// Reads some bytes; a stall, a closed connection or a request that takes too long ends it.
    fn read_some(
        &self,
        stream: &mut TcpStream,
        chunk: &mut [u8],
        started: Instant,
    ) -> Result<usize, Refusal> {
        if started.elapsed() > self.read_timeout {
            return Err(Refusal::Timeout);
        }
        match stream.read(chunk) {
            Ok(0) => Err(Refusal::BadRequest),
            Ok(read) => Ok(read),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Err(Refusal::Timeout)
            }
            Err(_) => Err(Refusal::BadRequest),
        }
    }
}

fn find(data: &[u8], needle: &[u8]) -> Option<usize> {
    data.windows(needle.len())
        .position(|window| window == needle)
}

fn refuse(stream: &mut TcpStream, refusal: Refusal, origin: Option<&str>) -> io::Result<()> {
    let status = refusal.status();
    let body = format!("{{\"error\":\"{}\"}}", status.1);
    let mut headers = vec![("Content-Type", "application/json".to_owned())];
    if refusal == Refusal::MethodNotAllowed {
        headers.push(("Allow", "POST, OPTIONS".to_owned()));
    }
    respond(stream, status, origin, &headers, body.as_bytes())
}

fn respond(
    stream: &mut TcpStream,
    (code, reason): (u16, &str),
    origin: Option<&str>,
    headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        body.len()
    );
    if let Some(origin) = origin {
        head.push_str(&format!(
            "Access-Control-Allow-Origin: {origin}\r\nVary: Origin\r\n"
        ));
    }
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// What the window hears from the HTTP gate.
pub enum GateEvent {
    /// A caller that is not on the list of allowed ones: ask the person, then answer `true`
    /// (allow, and remember) or `false` (deny) into the sender.
    Ask(Agent, std::sync::mpsc::Sender<bool>),
    /// An assistant started talking; replies go into this sender.
    Connected(std::sync::mpsc::Sender<String>),
    /// A request line.
    Line(String),
    /// The assistant has been quiet for [`IDLE_AFTER`].
    Disconnected,
}

/// How long without a request until the assistant counts as gone.
pub const IDLE_AFTER: Duration = Duration::from_secs(30);

/// How long the gate waits for the window's reply (a `wait` takes up to a minute, a question to
/// the user longer).
pub const REPLY_WAIT: Duration = Duration::from_secs(300);

/// The window as the backend of the gate, in the window's own process: a request goes to the
/// window as an event, and the reply with the same id comes back through a channel.
/// The keys ([`Agent::key`]) of the callers the person has allowed.
pub type Allowed = std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>;

/// How long a denial holds before the person is asked again.
pub const DENIAL_HOLDS: Duration = Duration::from_secs(300);
/// How long the person has to answer.
pub const ASK_WAIT: Duration = Duration::from_secs(120);

struct EventBackend {
    allowed: Allowed,
    denied: std::collections::HashMap<String, Instant>,
    on_event: Box<dyn Fn(GateEvent) + Send>,
    sender: std::sync::mpsc::Sender<String>,
    replies: std::sync::mpsc::Receiver<String>,
    last: Option<Instant>,
}

impl Backend for EventBackend {
    fn authorize(&mut self, agent: &Agent) -> bool {
        let key = agent.key();
        if self
            .allowed
            .lock()
            .is_ok_and(|allowed| allowed.contains(&key))
        {
            return true;
        }
        if self
            .denied
            .get(&key)
            .is_some_and(|when| when.elapsed() < DENIAL_HOLDS)
        {
            return false;
        }
        let (answer, answered) = std::sync::mpsc::channel();
        (self.on_event)(GateEvent::Ask(agent.clone(), answer));
        if answered.recv_timeout(ASK_WAIT).unwrap_or(false) {
            if let Ok(mut allowed) = self.allowed.lock() {
                allowed.insert(key);
            }
            true
        } else {
            self.denied.insert(key, Instant::now());
            false
        }
    }

    fn idle(&mut self) {
        if self.last.is_some_and(|last| last.elapsed() > IDLE_AFTER) {
            self.last = None;
            (self.on_event)(GateEvent::Disconnected);
        }
    }

    fn exchange(&mut self, line: &str) -> Option<String> {
        use serde_json::Value;
        let value: Value = serde_json::from_str(line.trim().trim_start_matches('\u{feff}')).ok()?;
        let id = value.get("id").cloned();
        if self.last.is_none() {
            (self.on_event)(GateEvent::Connected(self.sender.clone()));
        }
        self.last = Some(Instant::now());
        // replies to earlier requests that nobody waits for any more are not for this one
        while self.replies.try_recv().is_ok() {}
        (self.on_event)(GateEvent::Line(line.to_owned()));
        let id = id?;
        let deadline = Instant::now() + REPLY_WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.replies.recv_timeout(left) {
                Ok(reply) => {
                    let same = serde_json::from_str::<Value>(&reply)
                        .ok()
                        .and_then(|reply| reply.get("id").cloned())
                        == Some(id.clone());
                    if same {
                        return Some(reply);
                    }
                }
                Err(_) => {
                    let error = crate::ToolError::new(
                        crate::ErrorCode::Busy,
                        "the PDF Touch+ window did not answer in time",
                        "call status, then try again",
                    )
                    .retryable();
                    return Some(crate::result_reply(id, crate::tool_result(Err(error))));
                }
            }
        }
    }
}

/// Runs the gate for the window until `stop` is set: every request becomes a [`GateEvent`].
pub fn serve_window(
    gate: &Gate,
    allowed: Allowed,
    on_event: impl Fn(GateEvent) + Send + 'static,
    stop: &std::sync::atomic::AtomicBool,
) {
    let (sender, replies) = std::sync::mpsc::channel();
    let mut backend = EventBackend {
        allowed,
        denied: std::collections::HashMap::new(),
        on_event: Box::new(on_event),
        sender,
        replies,
        last: None,
    };
    gate.run_until(&mut backend, stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_64_hex_digits_and_differ() {
        let a = new_token().expect("a token");
        let b = new_token().expect("a token");
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn same_compares_whole_values() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"ab"));
        assert!(!same(b"", b"a"));
    }
}
