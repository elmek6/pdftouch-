//! Live mode's named pipes (`docs/MCP.md`, M6a), the window's side: no window library here.
//!
//! Two pipes, one each way (`pdftouch_mcp::live::pipe_name`): a synchronous pipe handle does one
//! thing at a time, so a read waiting for the next request would hold up a reply. A thread of
//! its own waits for the bridge (`pdftouch-mcp --live`), reads request lines and hands each to
//! the window ([`PipeEvent::Line`]); a second thread writes the reply lines the window sends.
//! One bridge at a time; when it goes, the pipes are made again for the next one.
//!
//! **Who may connect.** The pipes are made with a security descriptor of their own
//! (`D:P(A;;GA;;;OW)(A;;GA;;;SY)`: the owner — the user who started the window — and the
//! system only; the default one would let every user read), refuse remote clients, and are the
//! first instance of their name (another program cannot have made them first).

use std::sync::mpsc::Sender;

/// What happens on the pipe, for the window.
pub enum PipeEvent {
    /// A bridge connected; replies go into this sender.
    Connected(Sender<String>),
    /// A request line.
    Line(String),
    /// The bridge went.
    Disconnected,
}

/// Start listening on a thread of its own. `on_event` is called on that thread. Returns
/// `false` when the pipes cannot be made (another PDF Touch+ window listens already).
#[cfg(windows)]
pub fn listen(on_event: impl Fn(PipeEvent) + Send + 'static) -> bool {
    let Some(first) = imp::Pipes::make() else {
        return false;
    };
    std::thread::spawn(move || imp::serve(first, &on_event));
    true
}

/// Not on Windows: there is no pipe.
#[cfg(not(windows))]
pub fn listen(_on_event: impl Fn(PipeEvent) + Send + 'static) -> bool {
    false
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::{FromRawHandle, RawHandle};
    use std::sync::mpsc;

    use pdftouch_mcp::live::{PipeWay, pipe_name};
    use windows_sys::Win32::Foundation::{
        ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    use super::PipeEvent;

    /// Only the owner (the user who started the window) and the system.
    const SDDL: &str = "D:P(A;;GA;;;OW)(A;;GA;;;SY)";
    const BUFFER: u32 = 64 * 1024;

    /// The two pipes, made and not yet connected.
    pub(super) struct Pipes {
        requests: File,
        replies: File,
    }

    impl Pipes {
        pub(super) fn make() -> Option<Pipes> {
            Some(Pipes {
                requests: make_one(PipeWay::ToWindow)?,
                replies: make_one(PipeWay::FromWindow)?,
            })
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn make_one(way: PipeWay) -> Option<File> {
        let name = wide(&pipe_name(way));
        let sddl = wide(SDDL);
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `sddl` is a NUL-terminated UTF-16 string that lives across the call, and
        // `descriptor` is a valid place for the out pointer.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if made == 0 || descriptor.is_null() {
            return None;
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let access = match way {
            PipeWay::ToWindow => PIPE_ACCESS_INBOUND,
            PipeWay::FromWindow => PIPE_ACCESS_OUTBOUND,
        };
        // SAFETY: `name` is NUL-terminated UTF-16; `attributes` and the descriptor it points to
        // live until after the call. The handle is checked before use.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                access | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                BUFFER,
                BUFFER,
                0,
                &attributes,
            )
        };
        // SAFETY: the descriptor was allocated by the conversion above and is not used again.
        unsafe {
            LocalFree(descriptor);
        }
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        // SAFETY: a fresh handle owned by nobody else; the File closes it.
        Some(unsafe { File::from_raw_handle(handle as RawHandle) })
    }

    /// Wait until the bridge opens the pipe.
    fn connect(pipe: &File) -> bool {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the handle is a live pipe handle owned by `pipe`; no overlapped I/O.
        let done = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) };
        // SAFETY: reads the calling thread's last error, nothing else.
        done != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED
    }

    /// One bridge after the other, for as long as the program runs.
    pub(super) fn serve(first: Pipes, on_event: &dyn Fn(PipeEvent)) {
        let mut pipes = Some(first);
        loop {
            let Some(Pipes { requests, replies }) = pipes.take().or_else(|| {
                // the pipes of the last bridge are being closed: try again shortly
                (0..50).find_map(|_| {
                    Pipes::make().or_else(|| {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        None
                    })
                })
            }) else {
                return;
            };
            if !connect(&requests) || !connect(&replies) {
                continue;
            }
            let (sender, lines) = mpsc::channel::<String>();
            on_event(PipeEvent::Connected(sender));
            let writer = std::thread::spawn(move || {
                let mut replies = replies;
                for line in lines {
                    if writeln!(replies, "{line}").is_err() || replies.flush().is_err() {
                        break;
                    }
                }
            });
            for line in BufReader::new(requests).lines() {
                let Ok(line) = line else { break };
                on_event(PipeEvent::Line(line));
            }
            on_event(PipeEvent::Disconnected);
            let _ = writer.join();
        }
    }
}
