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

/// What answers the JSON-RPC lines: the window (live mode) or a server of its own.
pub trait Backend {
    /// The reply to one line, or `None` for a notification.
    fn exchange(&mut self, line: &str) -> Option<String>;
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
    token: String,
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
            token,
            origins: origins
                .into_iter()
                .map(|origin| origin.trim_end_matches('/').to_ascii_lowercase())
                .collect(),
            read_timeout: READ_TIMEOUT,
        })
    }

    /// The same gate with another reading time limit (tests).
    #[must_use]
    pub fn with_read_timeout(mut self, limit: Duration) -> Self {
        self.read_timeout = limit;
        self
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

    /// Accepts one connection and answers its one request.
    pub fn serve_one(&self, backend: &mut dyn Backend) -> io::Result<()> {
        let (mut stream, _) = self.listener.accept()?;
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
                if !self.origins.contains(&origin) {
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
        let token = request.header("x-token").unwrap_or_default();
        if !same(token.as_bytes(), self.token.as_bytes()) {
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
