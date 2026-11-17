//! `pdftouch-mcp`: reads JSON-RPC lines from stdin, writes replies to stdout.
//!
//! Options: `--root <folder>` (repeatable; the only folders files may be opened from) and
//! `--redact` (document text is replaced by its SHA-256), `--allow-write` (the tools `save`,
//! `save_as` and `export_pages` may write files; without it they answer `denied_by_user`).

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};

use pdftouch_mcp::{Config, Server, handle_line_deferred, pump};

const USAGE: &str = "usage: pdftouch-mcp [--root <folder>]... [--redact] [--allow-write]";

/// The command line, read once.
fn options(args: impl Iterator<Item = OsString>) -> Result<(Vec<PathBuf>, bool, bool), String> {
    let mut roots = Vec::new();
    let mut redact = false;
    let mut allow_write = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if text == "--redact" {
            redact = true;
        } else if text == "--allow-write" {
            allow_write = true;
        } else if text == "--root" {
            let folder = args
                .next()
                .ok_or_else(|| format!("--root needs a folder\n{USAGE}"))?;
            roots.push(PathBuf::from(folder));
        } else if let Some(folder) = text.strip_prefix("--root=") {
            roots.push(PathBuf::from(folder));
        } else {
            return Err(format!("unknown option {text:?}\n{USAGE}"));
        }
    }
    Ok((roots, redact, allow_write))
}

fn main() {
    let config = options(std::env::args_os().skip(1)).and_then(|(roots, redact, allow_write)| {
        Config::new(&roots, redact).map(|config| config.allowing_write(allow_write))
    });
    let config = match config {
        Ok(config) => config,
        Err(message) => {
            eprintln!("pdftouch-mcp: {message}");
            std::process::exit(2);
        }
    };
    let mut server = Server::with_config(config);
    // stdin is read on a thread of its own that passes only lines; the documents stay on this
    // thread (they are not Send), and jobs move on whenever no line is waiting
    let (lines, incoming) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            // a line that is not UTF-8 cannot be read; stop on a closed or broken stdin
            let Ok(line) = line else { break };
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    loop {
        let line = if server.has_work() {
            match incoming.try_recv() {
                Ok(line) => Some(line),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            match incoming.recv() {
                Ok(line) => Some(line),
                Err(_) => break,
            }
        };
        let mut replies = Vec::new();
        if let Some(line) = line {
            replies.extend(handle_line_deferred(&mut server, &line));
        }
        replies.extend(pump(&mut server));
        for reply in replies {
            if writeln!(out, "{reply}").is_err() || out.flush().is_err() {
                return;
            }
        }
    }
}
