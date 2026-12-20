//! The window's own HTTP gate (`docs/MCP.md`): an assistant that cannot start a program (one in a
//! browser) talks JSON-RPC to the open window over `127.0.0.1`. The gate itself is
//! `pdftouch_mcp::http`; here it is started and stopped for the window's switch (`AI Access`).
//! There is no token: the first time a caller comes (its `Origin` and `User-Agent`), the window
//! asks the person; the callers allowed are kept in a list. No window library here.
//!
//! A request becomes a [`GateEvent`] on the gate's thread; the window handles it on its own
//! thread (the documents are not `Send`) and the reply goes back through the sender that came
//! with [`GateEvent::Connected`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use pdftouch_mcp::http::{self, Allowed, Gate, GateEvent};

/// The port the gate listens on.
pub const PORT: u16 = 8765;

/// A running gate.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The port it listens on.
    pub port: u16,
}

impl Running {
    /// Stop listening; returns when the port is free again.
    pub fn stop(mut self) {
        self.shut();
    }

    fn shut(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // the thread may be waiting for the person's answer (up to two minutes): give it a
        // second, then let it end by itself so that closing the window is never held up
        if let Some(thread) = self.thread.take() {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while !thread.is_finished() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shut();
    }
}

/// Start the gate on [`PORT`]. `on_event` is called on the gate's thread. The error says, in
/// plain words, why it cannot (port taken).
pub fn start(
    allowed: Allowed,
    on_event: impl Fn(GateEvent) + Send + 'static,
) -> Result<Running, String> {
    start_on(PORT, allowed, on_event)
}

/// [`start`] with a port (tests; 0 takes a free one).
pub fn start_on(
    port: u16,
    allowed: Allowed,
    on_event: impl Fn(GateEvent) + Send + 'static,
) -> Result<Running, String> {
    let gate = Gate::bind(port, String::new(), Vec::new())
        .map_err(|error| {
            format!("cannot listen on 127.0.0.1:{port} (is another program using it?): {error}")
        })?
        .asking_the_person();
    let port = gate.port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = std::thread::spawn(move || http::serve_window(&gate, allowed, on_event, &flag));
    Ok(Running {
        stop,
        thread: Some(thread),
        port,
    })
}
