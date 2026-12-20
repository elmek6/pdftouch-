//! Live mode (`docs/MCP.md`, M6): `pdftouch-mcp --live` is only a bridge. Every stdin line goes
//! to the open PDF Touch+ window through two named pipes (one each way, so that a read never
//! holds up a write), and every line the window sends goes to stdout. The window runs the
//! same [`crate::Server`] over its own open documents.
//!
//! When no window listens, the bridge answers by itself: `initialize`, `tools/list`, `ping`,
//! `help` and `status` as always, every other tool `unavailable` ("open PDF Touch+").

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{ErrorCode, Server, Tool, ToolError, handle_line, result_reply, tool_result};

/// Which way a pipe carries lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeWay {
    /// From the bridge to the window (requests).
    ToWindow,
    /// From the window to the bridge (replies).
    FromWindow,
}

/// The pipe's name: one per Windows user (a hash of the user's name, so the name itself is not
/// shown). The window protects the pipes so that only the same user can open them.
pub fn pipe_name(way: PipeWay) -> String {
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let digest = Sha256::digest(user.as_bytes());
    let short: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let end = match way {
        PipeWay::ToWindow => "in",
        PipeWay::FromWindow => "out",
    };
    format!(r"\\.\pipe\pdftouch-{short}-{end}")
}

/// Why the bridge has no connection to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoWindow {
    /// No window listens (it is not open).
    NotOpen,
    /// A window listens, but another bridge holds its pipe (one bridge at a time).
    Taken,
}

/// Windows error "all pipe instances are busy": the window is there, another bridge is on it.
const ERROR_PIPE_BUSY: i32 = 231;

/// Opens the pipe the requests go into; tells a missing window from a taken pipe.
fn open_to_window() -> Result<File, NoWindow> {
    OpenOptions::new()
        .write(true)
        .open(pipe_name(PipeWay::ToWindow))
        .map_err(|error| {
            if error.raw_os_error() == Some(ERROR_PIPE_BUSY) {
                NoWindow::Taken
            } else {
                NoWindow::NotOpen
            }
        })
}

/// The answer of the bridge itself while no window listens.
pub fn offline_reply(server: &mut Server, line: &str) -> Option<String> {
    offline_reply_why(server, line, NoWindow::NotOpen)
}

/// [`offline_reply`] with the reason: a taken pipe gets its own message.
pub fn offline_reply_why(server: &mut Server, line: &str, why: NoWindow) -> Option<String> {
    let value: Value = serde_json::from_str(line.trim().trim_start_matches('\u{feff}')).ok()?;
    let is_call = value.get("method").and_then(Value::as_str) == Some("tools/call");
    let name = value
        .pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let own = [Tool::Help.name(), Tool::Status.name()];
    if is_call && !own.contains(&name) {
        let id = value.get("id").cloned()?;
        let error = match why {
            NoWindow::NotOpen => ToolError::new(
                ErrorCode::Unavailable,
                "the PDF Touch+ window is not open",
                "open PDF Touch+ (the window), then call again",
            ),
            NoWindow::Taken => ToolError::new(
                ErrorCode::Unavailable,
                "the PDF Touch+ window is connected to another bridge (stdio --live or --http --live)",
                "close the other bridge (only one can use the window at a time), then call again",
            ),
        }
        .retryable();
        return Some(result_reply(id, tool_result(Err(error))));
    }
    handle_line(server, line)
}

/// A connection to the window: the pipe the requests go into, and whether the reading side
/// is still alive.
struct Link {
    to_window: File,
    alive: Arc<AtomicBool>,
    reader: std::thread::JoinHandle<()>,
}

fn connect(out: &Arc<Mutex<std::io::Stdout>>) -> Result<Link, NoWindow> {
    let to_window = open_to_window()?;
    let from_window = File::open(pipe_name(PipeWay::FromWindow)).map_err(|_| NoWindow::NotOpen)?;
    let alive = Arc::new(AtomicBool::new(true));
    let (flag, out) = (Arc::clone(&alive), Arc::clone(out));
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(from_window).lines() {
            let Ok(line) = line else { break };
            let Ok(mut out) = out.lock() else { break };
            if writeln!(out, "{line}").is_err() || out.flush().is_err() {
                break;
            }
        }
        flag.store(false, Ordering::SeqCst);
    });
    Ok(Link {
        to_window,
        alive,
        reader,
    })
}

/// The bridge: runs until stdin closes.
pub fn run_bridge() {
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let mut offline = Server::new();
    let mut link: Option<Link> = None;
    let mut why = NoWindow::NotOpen;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if link
            .as_ref()
            .is_none_or(|link| !link.alive.load(Ordering::SeqCst))
        {
            match connect(&out) {
                Ok(new) => link = Some(new),
                Err(reason) => {
                    link = None;
                    why = reason;
                }
            }
        }
        if let Some(open) = &mut link {
            if writeln!(open.to_window, "{line}").is_ok() && open.to_window.flush().is_ok() {
                continue;
            }
            link = None;
        }
        if let Some(reply) = offline_reply_why(&mut offline, &line, why) {
            let Ok(mut out) = out.lock() else { break };
            if writeln!(out, "{reply}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    // stdin is closed: the window answers what it was sent, sees the pipe close and closes its
    // side; the replies still on their way are written before the bridge ends
    if let Some(Link {
        to_window, reader, ..
    }) = link
    {
        drop(to_window);
        let _ = reader.join();
    }
}

/// How long the HTTP gate waits for the window's reply (a `wait` takes up to a minute, a
/// question to the user longer).
pub const WINDOW_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

/// A connection whose replies come back to the caller, matched by id (the HTTP gate).
struct ReplyLink {
    to_window: File,
    replies: std::sync::mpsc::Receiver<String>,
}

fn connect_for_replies() -> Result<ReplyLink, NoWindow> {
    let to_window = open_to_window()?;
    let from_window = File::open(pipe_name(PipeWay::FromWindow)).map_err(|_| NoWindow::NotOpen)?;
    let (send, replies) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(from_window).lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    Ok(ReplyLink { to_window, replies })
}

/// The window as the backend of the HTTP gate: each request goes down the pipe and its reply
/// (the line with the same id) comes back; while no window listens, the bridge's own answers.
#[derive(Default)]
pub struct WindowBackend {
    link: Option<ReplyLink>,
    offline: Server,
    why: Option<NoWindow>,
}

impl crate::http::Backend for WindowBackend {
    fn exchange(&mut self, line: &str) -> Option<String> {
        let Ok(value) = serde_json::from_str::<Value>(line.trim().trim_start_matches('\u{feff}'))
        else {
            return handle_line(&mut self.offline, line);
        };
        let id = value.get("id").cloned();
        if self.link.is_none() {
            match connect_for_replies() {
                Ok(new) => {
                    self.link = Some(new);
                    self.why = None;
                }
                Err(reason) => self.why = Some(reason),
            }
        }
        if let Some(link) = &mut self.link {
            if writeln!(link.to_window, "{line}").is_ok() && link.to_window.flush().is_ok() {
                let id = id?;
                let deadline = std::time::Instant::now() + WINDOW_REPLY_WAIT;
                loop {
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    match link.replies.recv_timeout(left) {
                        Ok(reply) => {
                            let same = serde_json::from_str::<Value>(&reply)
                                .ok()
                                .and_then(|reply| reply.get("id").cloned())
                                == Some(id.clone());
                            if same {
                                return Some(reply);
                            }
                            // a late reply to an earlier request that timed out: dropped
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            let error = ToolError::new(
                                ErrorCode::Busy,
                                "the PDF Touch+ window did not answer in time",
                                "call status, then try again",
                            )
                            .retryable();
                            return Some(result_reply(id, tool_result(Err(error))));
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }
            self.link = None;
        }
        offline_reply_why(
            &mut self.offline,
            line,
            self.why.unwrap_or(NoWindow::NotOpen),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taken_pipe_has_its_own_message() {
        let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_objects","arguments":{}}}"#;
        let mut server = Server::new();
        let taken = offline_reply_why(&mut server, call, NoWindow::Taken).unwrap_or_default();
        assert!(taken.contains("another bridge"), "{taken}");
        let closed = offline_reply(&mut server, call).unwrap_or_default();
        assert!(closed.contains("not open"), "{closed}");
    }
}
