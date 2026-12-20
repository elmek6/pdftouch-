//! `pdftouch-mcp`: reads JSON-RPC lines from stdin, writes replies to stdout.
//!
//! Options: `--root <folder>` (repeatable; the only folders files may be opened from) and
//! `--redact` (document text is replaced by its SHA-256), `--allow-write` (the tools `save`,
//! `save_as` and `export_pages` may write files; without it they answer `denied_by_user`),
//! `--live` (a bridge to the open PDF Touch+ window: every line goes to the window, which
//! runs the tools on its own documents; see `pdftouch_mcp::live`), `--feedback <file>` (the Markdown file the `feedback` records are appended to; it is the
//! operator's own setting, so it is not tied to `--root` and needs no `--allow-write`; without
//! it the records live only in memory), `--http <port>` (M-7: answer JSON-RPC over HTTP on
//! 127.0.0.1 instead of stdin; with `--live` the requests go to the window, else to a server
//! of its own with the options above; a fresh token is written to `--token-file <file>`,
//! default `%LOCALAPPDATA%\PDFTouch\mcp-http-token.txt`, and every request needs it in
//! `X-Token`; `--allow-origin <origin>` (repeatable) lets a browser page of that origin call).

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};

use pdftouch_mcp::{Config, Server, handle_line_deferred, pump};

const USAGE: &str = "usage: pdftouch-mcp [--root <folder>]... [--redact] [--allow-write] [--feedback <file>] | --live; either with [--http <port> [--token-file <file>] [--allow-origin <origin>]...]";

/// The command line, read once.
struct Options {
    roots: Vec<PathBuf>,
    redact: bool,
    allow_write: bool,
    live: bool,
    feedback: Option<PathBuf>,
    http: Option<u16>,
    token_file: Option<PathBuf>,
    origins: Vec<String>,
}

fn options(args: impl Iterator<Item = OsString>) -> Result<Options, String> {
    let mut options = Options {
        roots: Vec::new(),
        redact: false,
        allow_write: false,
        live: false,
        feedback: None,
        http: None,
        token_file: None,
        origins: Vec::new(),
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy().into_owned();
        if text == "--redact" {
            options.redact = true;
        } else if text == "--live" {
            options.live = true;
        } else if text == "--allow-write" {
            options.allow_write = true;
        } else if text == "--root" {
            let folder = args
                .next()
                .ok_or_else(|| format!("--root needs a folder\n{USAGE}"))?;
            options.roots.push(PathBuf::from(folder));
        } else if let Some(folder) = text.strip_prefix("--root=") {
            options.roots.push(PathBuf::from(folder));
        } else if text == "--feedback" {
            let file = args
                .next()
                .ok_or_else(|| format!("--feedback needs a file\n{USAGE}"))?;
            options.feedback = Some(PathBuf::from(file));
        } else if let Some(file) = text.strip_prefix("--feedback=") {
            options.feedback = Some(PathBuf::from(file));
        } else if text == "--http" {
            let port = args
                .next()
                .and_then(|port| port.to_string_lossy().parse::<u16>().ok())
                .filter(|port| *port != 0)
                .ok_or_else(|| format!("--http needs a port (1-65535)\n{USAGE}"))?;
            options.http = Some(port);
        } else if text == "--token-file" {
            let file = args
                .next()
                .ok_or_else(|| format!("--token-file needs a file\n{USAGE}"))?;
            options.token_file = Some(PathBuf::from(file));
        } else if text == "--allow-origin" {
            let origin = args
                .next()
                .map(|origin| origin.to_string_lossy().into_owned())
                .filter(|origin| {
                    origin.starts_with("https://")
                        || origin.starts_with("http://")
                        || origin.starts_with("chrome-extension://")
                })
                .ok_or_else(|| {
                    format!("--allow-origin needs an origin such as https://claude.ai\n{USAGE}")
                })?;
            options.origins.push(origin);
        } else {
            return Err(format!("unknown option {text:?}\n{USAGE}"));
        }
    }
    Ok(options)
}

/// The HTTP gate: a fresh token in its file (the path, never the token, goes to stderr), then
/// requests until the program is stopped.
fn serve_http(
    port: u16,
    token_file: Option<PathBuf>,
    origins: Vec<String>,
    backend: &mut dyn pdftouch_mcp::http::Backend,
) -> ! {
    use pdftouch_mcp::http;
    let fail = |message: String| -> ! {
        eprintln!("pdftouch-mcp: {message}");
        std::process::exit(2);
    };
    let token = http::new_token().unwrap_or_else(|error| fail(error));
    let path = token_file.unwrap_or_else(http::default_token_path);
    if let Err(error) = http::write_token(&path, &token) {
        fail(format!(
            "cannot write the token file {}: {error}",
            path.display()
        ));
    }
    let gate = http::Gate::bind(port, token, origins)
        .unwrap_or_else(|error| fail(format!("cannot listen on 127.0.0.1:{port}: {error}")));
    eprintln!(
        "pdftouch-mcp: listening on http://127.0.0.1:{port}/mcp; token (header X-Token) in {}",
        path.display()
    );
    gate.run(backend);
    std::process::exit(0)
}

fn main() {
    let options = options(std::env::args_os().skip(1));
    if let Ok(found) = &options
        && let Some(port) = found.http
        && found.live
    {
        let mut window = pdftouch_mcp::live::WindowBackend::default();
        serve_http(
            port,
            found.token_file.clone(),
            found.origins.clone(),
            &mut window,
        );
    }
    if options.as_ref().is_ok_and(|options| options.live) {
        pdftouch_mcp::live::run_bridge();
        return;
    }
    let options_http = options
        .as_ref()
        .map(|found| (found.http, found.token_file.clone(), found.origins.clone()))
        .map_err(|_| ());
    let config = options.and_then(|options| {
        Config::new(&options.roots, options.redact).map(|config| {
            config
                .allowing_write(options.allow_write)
                .with_feedback(options.feedback)
        })
    });
    let config = match config {
        Ok(config) => config,
        Err(message) => {
            eprintln!("pdftouch-mcp: {message}");
            std::process::exit(2);
        }
    };
    let mut server = Server::with_config(config);
    if let Ok(found) = &options_http
        && let Some(port) = found.0
    {
        serve_http(port, found.1.clone(), found.2.clone(), &mut server);
    }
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
