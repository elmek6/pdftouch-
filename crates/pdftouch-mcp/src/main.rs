//! `pdftouch-mcp`: reads JSON-RPC lines from stdin, writes replies to stdout.
//!
//! Options: `--root <folder>` (repeatable; the only folders files may be opened from) and
//! `--redact` (document text is replaced by its SHA-256).

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use pdftouch_mcp::{Config, Server, handle_line};

const USAGE: &str = "usage: pdftouch-mcp [--root <folder>]... [--redact]";

/// The command line, read once.
fn options(args: impl Iterator<Item = OsString>) -> Result<(Vec<PathBuf>, bool), String> {
    let mut roots = Vec::new();
    let mut redact = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if text == "--redact" {
            redact = true;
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
    Ok((roots, redact))
}

fn main() {
    let config = options(std::env::args_os().skip(1))
        .and_then(|(roots, redact)| Config::new(&roots, redact));
    let config = match config {
        Ok(config) => config,
        Err(message) => {
            eprintln!("pdftouch-mcp: {message}");
            std::process::exit(2);
        }
    };
    let mut server = Server::with_config(config);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        // A line that is not UTF-8 cannot be read; stop on a closed or broken stdin.
        let Ok(line) = line else { break };
        if let Some(reply) = handle_line(&mut server, &line)
            && (writeln!(out, "{reply}").is_err() || out.flush().is_err())
        {
            break;
        }
    }
}
