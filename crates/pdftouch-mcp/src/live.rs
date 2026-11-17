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

/// The answer of the bridge itself while no window listens.
pub fn offline_reply(server: &mut Server, line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line.trim().trim_start_matches('\u{feff}')).ok()?;
    let is_call = value.get("method").and_then(Value::as_str) == Some("tools/call");
    let name = value
        .pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let own = [Tool::Help.name(), Tool::Status.name()];
    if is_call && !own.contains(&name) {
        let id = value.get("id").cloned()?;
        let error = ToolError::new(
            ErrorCode::Unavailable,
            "the PDF Touch+ window is not open",
            "open PDF Touch+ (the window), then call again",
        )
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

fn connect(out: &Arc<Mutex<std::io::Stdout>>) -> Option<Link> {
    let to_window = OpenOptions::new()
        .write(true)
        .open(pipe_name(PipeWay::ToWindow))
        .ok()?;
    let from_window = File::open(pipe_name(PipeWay::FromWindow)).ok()?;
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
    Some(Link {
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
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if link
            .as_ref()
            .is_none_or(|link| !link.alive.load(Ordering::SeqCst))
        {
            link = connect(&out);
        }
        if let Some(open) = &mut link {
            if writeln!(open.to_window, "{line}").is_ok() && open.to_window.flush().is_ok() {
                continue;
            }
            link = None;
        }
        if let Some(reply) = offline_reply(&mut offline, &line) {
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
