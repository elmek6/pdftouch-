//! Live mode on Win32 (`docs/MCP.md`, M6a): the window's side of the assistant's pipe.
//!
//! The pipe itself and the MCP server are the window-library-independent code of
//! `pdftouch-ui` ([`pdftouch_ui::pipe`], [`pdftouch_ui::live::Live`]), the same as the Slint
//! program uses. What is here is only the Win32 part: the pipe thread posts [`WM_LIVE`] to the
//! window with its events in a queue, a timer ticks the server while the assistant is connected
//! (the Slint program's 15 ms ticker), and the answers go back into the pipe.

use std::sync::mpsc::{self, Receiver, Sender};

use pdftouch_mcp::{ErrorCode, ToolError, ToolOutput, WindowCall};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::live::ui_state;
use pdftouch_ui::pipe::{self, PipeEvent};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, KillTimer, PostMessageW, SetTimer, WM_APP,
};

use crate::{AppState, refresh_views};

/// The message the pipe thread posts to the window: its events are waiting in the queue.
pub const WM_LIVE: u32 = WM_APP + 1;
/// The timer that moves the server's jobs a step while the assistant is connected.
pub const LIVE_TIMER: usize = 0x4C56;
/// The timer's period: the same as the Slint program's ticker.
pub const LIVE_TICK_MS: u32 = 15;

/// Start listening for the assistant. Returns the queue of its events, or `None` when the pipes
/// cannot be made (another window listens already).
pub fn start(window: HWND) -> Option<Receiver<PipeEvent>> {
    let (sender, events): (Sender<PipeEvent>, Receiver<PipeEvent>) = mpsc::channel();
    let target = window as isize;
    let listening = pipe::listen(move |event| {
        if sender.send(event).is_ok() {
            // SAFETY: PostMessageW accepts any window handle; a window that has gone just
            // refuses the message.
            unsafe { PostMessageW(target as HWND, WM_LIVE, 0, 0) };
        }
    });
    listening.then_some(events)
}

/// Handle the pipe's events on the window's thread, then show what they changed (a question to
/// the user is a dialog).
pub fn drain(window: HWND, state: &mut AppState) {
    let Some(events) = state.live_events.take() else {
        return;
    };
    let mut changed = false;
    while let Ok(event) = events.try_recv() {
        changed = true;
        match event {
            PipeEvent::Connected(sender) => {
                state.replies = Some(sender);
                state.controller.ai_connected = true;
                // SAFETY: SetTimer on the live window; the timer is killed on disconnection.
                unsafe { SetTimer(window, LIVE_TIMER, LIVE_TICK_MS, None) };
            }
            PipeEvent::Line(line) => {
                let mut replies = state.live.handle(&mut state.controller, &line);
                let minimized = is_minimized(window);
                for request in state.live.take_window_work() {
                    let outcome = window_call(&state.controller, minimized, &request.call);
                    replies.push(request.reply(outcome));
                }
                send(state, replies);
            }
            PipeEvent::Disconnected => {
                state.replies = None;
                state.controller.ai_connected = false;
                // SAFETY: kills the timer this window set on connection; a missing timer is no error.
                unsafe { KillTimer(window, LIVE_TIMER) };
            }
        }
    }
    state.live_events = Some(events);
    if changed {
        refresh_views(window, state, None);
    }
}

/// One step of the server's jobs (a parked `wait`, an answer to a question). Called by the timer.
pub fn tick(window: HWND, state: &mut AppState) {
    if !state.live.has_work(&state.controller) {
        return;
    }
    let answered = state.controller.approval_answer.is_some();
    let replies = state.live.pump(&mut state.controller);
    let any = answered || !replies.is_empty();
    send(state, replies);
    if any {
        refresh_views(window, state, None);
    }
}

/// Send reply lines to the connected assistant; a broken pipe forgets the assistant.
fn send(state: &mut AppState, replies: Vec<String>) {
    let Some(sender) = state.replies.take() else {
        return;
    };
    let alive = replies.into_iter().all(|reply| sender.send(reply).is_ok());
    if alive {
        state.replies = Some(sender);
    }
}

/// Whether the window is minimized (it takes no pictures or input then).
fn is_minimized(window: HWND) -> bool {
    // SAFETY: IsIconic only reads the state of the window handle it is given.
    unsafe { IsIconic(window) != 0 }
}

/// Carry out one call that only the window answers. Only `ui_state` is written for this window
/// so far; pictures and virtual input are answered with an error.
fn window_call(
    controller: &Controller,
    minimized: bool,
    call: &WindowCall,
) -> Result<ToolOutput, ToolError> {
    match call {
        WindowCall::UiState => Ok(ui_state(controller, None, minimized).output()),
        WindowCall::RunAction(_) => Err(ToolError::new(
            ErrorCode::Internal,
            "run_action reached the window's queue",
            "try again",
        )),
        _ => Err(ToolError::new(
            ErrorCode::Unavailable,
            "this window does not take pictures or virtual input yet",
            "use the tools instead",
        )),
    }
}

#[cfg(test)]
mod tests {
    use pdftouch_ui::store::Store;

    use super::*;

    #[test]
    fn ui_state_is_answered_and_the_pictures_and_input_are_refused_for_now() {
        let controller = Controller::new(Store::in_memory());
        assert!(window_call(&controller, false, &WindowCall::UiState).is_ok());
        let refused = window_call(&controller, false, &WindowCall::RunAction("x".to_owned()));
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(ErrorCode::Internal)
        );
    }
}
