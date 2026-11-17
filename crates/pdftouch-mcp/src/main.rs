//! `pdftouch-mcp`: reads JSON-RPC lines from stdin, writes replies to stdout.

use std::io::{BufRead, Write};

use pdftouch_mcp::{Server, handle_line};

fn main() {
    let mut server = Server::new();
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
