//! Live mode (step I6): the assistant's bridge (`pdftouch-mcp --live`) talks to the window
//! through the named pipe of `pdftouch_ui::pipe`, as in the Slint window. The pipe's thread
//! queues its events and wakes the window through a subscription; the events are handled on
//! the window's thread, by `pdftouch_ui::live`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use iced::futures::channel::mpsc as wake;
use iced::futures::{SinkExt, Stream, StreamExt};
use pdftouch_mcp::{ErrorCode, ToolError, ToolOutput, WindowCall};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::live::Live;
use pdftouch_ui::pipe::{self, PipeEvent};

/// The receiving end of the wake-ups, taken once by the subscription's stream.
static WAKES: OnceLock<Mutex<Option<wake::UnboundedReceiver<()>>>> = OnceLock::new();

/// The window's side of live mode.
pub struct Bridge {
    live: Live,
    /// The pipe's events, queued by its thread.
    events: Option<Receiver<PipeEvent>>,
    /// Where the replies to the connected assistant go.
    replies: Option<Sender<String>>,
}

impl Bridge {
    /// Start listening on the pipe (nothing happens when another window listens already).
    pub fn start() -> Self {
        let (events_in, events) = mpsc::channel();
        let (wake_in, wakes) = wake::unbounded();
        let listening = pipe::listen(move |event| {
            if events_in.send(event).is_ok() {
                let _ = wake_in.unbounded_send(());
            }
        });
        if listening {
            let _ = WAKES.set(Mutex::new(Some(wakes)));
        }
        Self {
            live: Live::new(),
            events: listening.then_some(events),
            replies: None,
        }
    }

    /// Handle what the pipe has queued. Returns whether anything came.
    pub fn take_events(&mut self, ctl: &mut Controller) -> bool {
        let queued: Vec<PipeEvent> = self
            .events
            .as_ref()
            .map(|events| events.try_iter().collect())
            .unwrap_or_default();
        let any = !queued.is_empty();
        for event in queued {
            match event {
                PipeEvent::Connected(sender) => {
                    self.replies = Some(sender);
                    ctl.ai_connected = true;
                }
                PipeEvent::Line(line) => {
                    let mut replies = self.live.handle(ctl, &line);
                    for request in self.live.take_window_work() {
                        let outcome = window_call(ctl, &request.call);
                        replies.push(request.reply(outcome));
                    }
                    self.send(replies);
                }
                PipeEvent::Disconnected => {
                    self.replies = None;
                    ctl.ai_connected = false;
                }
            }
        }
        any
    }

    /// Whether the server has work for the ticks (a job, a parked `wait`, a question).
    pub fn has_work(&self, ctl: &Controller) -> bool {
        self.live.has_work(ctl)
    }

    /// Move the server's jobs a step. Returns whether the window must be written again.
    pub fn pump(&mut self, ctl: &mut Controller) -> bool {
        if !self.live.has_work(ctl) {
            return false;
        }
        let answered = ctl.approval_answer.is_some();
        let replies = self.live.pump(ctl);
        let any = answered || !replies.is_empty();
        self.send(replies);
        any
    }

    fn send(&mut self, replies: Vec<String>) {
        if let Some(sender) = &self.replies {
            for reply in replies {
                if sender.send(reply).is_err() {
                    self.replies = None;
                    break;
                }
            }
        }
    }
}

/// A call only the window answers.
fn window_call(ctl: &Controller, call: &WindowCall) -> Result<ToolOutput, ToolError> {
    match call {
        // TODO(I7): the focused text box and the minimized state of the iced window
        WindowCall::UiState => Ok(pdftouch_ui::live::ui_state(ctl, None, false).output()),
        // TODO(I7): pictures and virtual input of the iced window (the Slint window has them)
        _ => Err(ToolError::new(
            ErrorCode::Unavailable,
            "the iced window cannot do this yet",
            "use the Slint window for screenshot, mouse, key and type_text",
        )),
    }
}

/// One wake-up for each event the pipe queued.
pub fn wakes() -> impl Stream<Item = ()> {
    iced::stream::channel(16, async |mut output| {
        let taken = WAKES
            .get()
            .and_then(|slot| slot.lock().ok().and_then(|mut held| held.take()));
        let Some(mut wakes) = taken else {
            return;
        };
        while wakes.next().await.is_some() {
            if output.send(()).await.is_err() {
                break;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdftouch_mcp::{ScreenshotArgs, ShotTarget};
    use pdftouch_ui::store::Store;

    #[test]
    fn ui_state_is_answered_and_pictures_are_refused() {
        let ctl = Controller::new(Store::in_memory());
        assert!(window_call(&ctl, &WindowCall::UiState).is_ok());
        let shot = WindowCall::Screenshot(ScreenshotArgs {
            target: ShotTarget::Window,
            max_px: None,
        });
        let refused = window_call(&ctl, &shot).err().map(|error| error.code);
        assert_eq!(refused, Some(ErrorCode::Unavailable));
    }

    #[test]
    fn a_bridge_without_a_pipe_has_no_events() {
        let mut bridge = Bridge {
            live: Live::new(),
            events: None,
            replies: None,
        };
        let mut ctl = Controller::new(Store::in_memory());
        assert!(!bridge.take_events(&mut ctl));
        assert!(!bridge.pump(&mut ctl));
    }

    #[test]
    fn connect_and_disconnect_mark_the_title() {
        let (events_in, events) = mpsc::channel();
        let mut bridge = Bridge {
            live: Live::new(),
            events: Some(events),
            replies: None,
        };
        let mut ctl = Controller::new(Store::in_memory());
        let (replies, _answers) = mpsc::channel();
        assert!(events_in.send(PipeEvent::Connected(replies)).is_ok());
        assert!(bridge.take_events(&mut ctl));
        assert!(ctl.ai_connected);
        assert!(ctl.window_title().ends_with(" - AI connected"));
        assert!(events_in.send(PipeEvent::Disconnected).is_ok());
        assert!(bridge.take_events(&mut ctl));
        assert!(!ctl.ai_connected);
        assert!(!ctl.window_title().ends_with(" - AI connected"));
    }
}
