//! The window's own HTTP gate (`docs/MCP.md`): an assistant that cannot start a program (one in a
//! browser) talks JSON-RPC to the open window over `127.0.0.1`. The gate itself is
//! `pdftouch_mcp::http`; here it is started and stopped for the window's switch (`AI Access`),
//! with a fresh token in a file each time it starts. No window library here.
//!
//! A request becomes a [`GateEvent`] on the gate's thread; the window handles it on its own
//! thread (the documents are not `Send`) and the reply goes back through the sender that came
//! with [`GateEvent::Connected`].

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use pdftouch_mcp::http::{self, Gate, GateEvent};

/// The port the gate listens on.
pub const PORT: u16 = 8765;

/// Origins of pages and extensions that may call the gate (the token still decides).
pub const ORIGINS: [&str; 2] = ["https://claude.ai", "chrome-extension://*"];

/// A running gate.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The port it listens on.
    pub port: u16,
    /// The file with the token (header `X-Token`).
    pub token_path: PathBuf,
}

impl Running {
    /// Stop listening; returns when the port is free again.
    pub fn stop(mut self) {
        self.shut();
    }

    fn shut(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shut();
    }
}

/// Start the gate on [`PORT`] with a fresh token. `on_event` is called on the gate's thread.
/// The error says, in plain words, why it cannot (port taken, token file not writable).
pub fn start(on_event: impl Fn(GateEvent) + Send + 'static) -> Result<Running, String> {
    start_on(PORT, http::default_token_path(), on_event)
}

/// [`start`] with a port and a token file (tests).
pub fn start_on(
    port: u16,
    token_path: PathBuf,
    on_event: impl Fn(GateEvent) + Send + 'static,
) -> Result<Running, String> {
    let token = http::new_token()?;
    http::write_token(&token_path, &token)
        .map_err(|error| format!("cannot write the token file: {error}"))?;
    let origins = ORIGINS.iter().map(|origin| (*origin).to_owned()).collect();
    let gate = Gate::bind(port, token, origins).map_err(|error| {
        format!("cannot listen on 127.0.0.1:{port} (is another program using it?): {error}")
    })?;
    let port = gate.port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = std::thread::spawn(move || http::serve_window(&gate, on_event, &flag));
    Ok(Running {
        stop,
        thread: Some(thread),
        port,
        token_path,
    })
}
