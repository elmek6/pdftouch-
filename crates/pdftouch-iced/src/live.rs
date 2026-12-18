//! Live mode (step I6): the assistant's bridge (`pdftouch-mcp --live`) talks to the window
//! through the named pipe of `pdftouch_ui::pipe`, as in the Slint window. The pipe's thread
//! queues its events and wakes the window through a subscription; the events are handled on
//! the window's thread, by `pdftouch_ui::live`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use iced::futures::channel::mpsc as wake;
use iced::futures::{SinkExt, Stream, StreamExt};
use pdftouch_mcp::ShotTarget;
use pdftouch_mcp::{
    ActionRequest, At, Coords, ErrorCode, KeyName, MouseAction, MouseArgs, ToolError, ToolOutput,
    WindowCall,
};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::dialogform::Event;
use pdftouch_ui::gesture::PageFrame;
use pdftouch_ui::live::Live;
use pdftouch_ui::pipe::{self, PipeEvent};
use pdftouch_ui::view;

use iced::keyboard;

use crate::Message;
use crate::dialog::DialogMessage;
use crate::page_view::{PageEvent, PageMessage};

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

    /// Handle what the pipe has queued. Returns whether anything came, and the calls only the
    /// window can carry out (pictures, virtual input): answer each with [`Self::answer`].
    pub fn take_events(&mut self, ctl: &mut Controller) -> (bool, Vec<ActionRequest>) {
        let queued: Vec<PipeEvent> = self
            .events
            .as_ref()
            .map(|events| events.try_iter().collect())
            .unwrap_or_default();
        let any = !queued.is_empty();
        let mut work = Vec::new();
        for event in queued {
            match event {
                PipeEvent::Connected(sender) => {
                    self.replies = Some(sender);
                    ctl.ai_connected = true;
                }
                PipeEvent::Line(line) => {
                    let replies = self.live.handle(ctl, &line);
                    self.send(replies);
                    work.extend(self.live.take_window_work());
                }
                PipeEvent::Disconnected => {
                    self.replies = None;
                    ctl.ai_connected = false;
                }
            }
        }
        (any, work)
    }

    /// Send the answer to a call of the window.
    pub fn answer(&mut self, request: &ActionRequest, outcome: Result<ToolOutput, ToolError>) {
        self.send(vec![request.reply(outcome)]);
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

/// What the window does for a call: an answer now, a picture to take, or messages to play.
pub enum Work {
    /// The answer is ready.
    Done(Result<ToolOutput, ToolError>),
    /// Take a picture of the window (iced's own drawing, never the screen).
    Picture,
    /// Play these messages, as if the person had done it, then answer with nothing.
    Play(Vec<Message>),
}

/// What a call only the window answers asks of it. `minimized` comes from the window.
pub fn window_work(ctl: &mut Controller, call: &WindowCall, minimized: bool) -> Work {
    let gate =
        |ctl: &Controller| pdftouch_ui::live::input_gate(ctl, minimized, None, Instant::now());
    // TODO(I8): the user-quiet gap (`last_user_input`): iced's update does not tell real
    // presses from played ones yet
    let played = match call {
        WindowCall::UiState => {
            // TODO(I8): the focused text box (iced keeps widget focus to itself)
            return Work::Done(Ok(
                pdftouch_ui::live::ui_state(ctl, None, minimized).output()
            ));
        }
        WindowCall::RunAction(_) => Err(ToolError::new(
            ErrorCode::Internal,
            "run_action reached the window's queue",
            "try again",
        )),
        WindowCall::Screenshot(args) => {
            if minimized {
                return Work::Done(Err(pdftouch_ui::live::minimized_error()));
            }
            if args.target != ShotTarget::Window {
                // TODO(I8): crop to the page area or the dialog (iced does not give the
                // widgets' places)
                return Work::Done(Err(ToolError::new(
                    ErrorCode::Unavailable,
                    "the iced window takes pictures of the whole window only",
                    "take target window instead",
                )));
            }
            return Work::Picture;
        }
        WindowCall::Mouse(args) => gate(ctl).and_then(|()| mouse(ctl, args)),
        WindowCall::Key(args) => gate(ctl).map(|()| {
            let chord = args.keys;
            let mut modifiers = keyboard::Modifiers::empty();
            modifiers.set(keyboard::Modifiers::CTRL, chord.ctrl);
            modifiers.set(keyboard::Modifiers::SHIFT, chord.shift);
            modifiers.set(keyboard::Modifiers::ALT, chord.alt);
            key_of(chord.key)
                .and_then(|key| crate::key_message(key.as_ref(), modifiers))
                .into_iter()
                .collect()
        }),
        WindowCall::TypeText(args) => gate(ctl)
            .and_then(|()| pdftouch_ui::live::check_text(&args.text))
            .map(|()| typed(&args.text)),
    };
    match played {
        Ok(messages) => Work::Play(messages),
        Err(error) => Work::Done(Err(error)),
    }
}

/// The key iced reports for a key of the virtual keyboard.
fn key_of(key: KeyName) -> Option<keyboard::Key> {
    use keyboard::key::Named;
    if let Some(letter) = key.printed() {
        return Some(keyboard::Key::Character(letter.to_string().into()));
    }
    let named = match key {
        KeyName::Enter => Named::Enter,
        KeyName::Escape => Named::Escape,
        KeyName::Tab => Named::Tab,
        KeyName::Backspace => Named::Backspace,
        KeyName::Delete => Named::Delete,
        KeyName::Home => Named::Home,
        KeyName::End => Named::End,
        KeyName::PageUp => Named::PageUp,
        KeyName::PageDown => Named::PageDown,
        KeyName::Left => Named::ArrowLeft,
        KeyName::Right => Named::ArrowRight,
        KeyName::Up => Named::ArrowUp,
        KeyName::Down => Named::ArrowDown,
        KeyName::F1 => Named::F1,
        KeyName::F2 => Named::F2,
        KeyName::F3 => Named::F3,
        KeyName::F4 => Named::F4,
        KeyName::F5 => Named::F5,
        KeyName::F6 => Named::F6,
        KeyName::F7 => Named::F7,
        KeyName::F8 => Named::F8,
        KeyName::F9 => Named::F9,
        KeyName::F10 => Named::F10,
        KeyName::F11 => Named::F11,
        _ => return None,
    };
    Some(keyboard::Key::Named(named))
}

/// Typed text goes to the dialog's box that has the keyboard; Enter (a new line) is OK.
fn typed(text: &str) -> Vec<Message> {
    let mut out = Vec::new();
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push(Message::Dialog(DialogMessage::Form(Event::Ok)));
        }
        if !line.is_empty() {
            out.push(Message::Dialog(DialogMessage::Type(line.to_owned())));
        }
    }
    out
}

/// The virtual mouse on the current page, in its points (PDF space, y up).
fn mouse(ctl: &mut Controller, args: &MouseArgs) -> Result<Vec<Message>, ToolError> {
    const STEPS: u16 = 8;
    if args.coords == Coords::WindowPx {
        // TODO(I8): window pixels (iced does not give the page's place in the window)
        return Err(ToolError::new(
            ErrorCode::Unavailable,
            "the iced window takes the mouse in page points only",
            "give coords: page_pt",
        ));
    }
    let no_page = || {
        ToolError::new(
            ErrorCode::Unavailable,
            "no page is shown",
            "open a document first",
        )
    };
    let page = ctl
        .shell
        .current()
        .map(|open| open.page)
        .ok_or_else(no_page)?;
    let frame = PageFrame::of(&mut ctl.shell).ok_or_else(no_page)?;
    let to_view = |at: At| {
        let (x, y) = frame.view.apply(at.x, at.y);
        view::Point { x, y }
    };
    let message = |event: PageEvent, at: view::Point| {
        Message::Page(PageMessage {
            page,
            event,
            at,
            window: (at.x as f32, at.y as f32),
        })
    };
    let from = to_view(args.at);
    // a click on the page closes an open menu first, as a real one does
    let mut out = vec![Message::CloseMenu, message(PageEvent::Hover, from)];
    match args.action {
        MouseAction::Move => {}
        MouseAction::Click => out.extend([
            message(PageEvent::Press, from),
            message(PageEvent::Release, from),
        ]),
        MouseAction::Double => out.extend([
            message(PageEvent::Press, from),
            message(PageEvent::Release, from),
            message(PageEvent::Double, from),
            message(PageEvent::Release, from),
        ]),
        MouseAction::Right => out.push(message(PageEvent::Secondary, from)),
        MouseAction::Drag => {
            let Some(to) = args.to else {
                return Err(ToolError::new(
                    ErrorCode::InvalidArgument,
                    "drag needs to",
                    "give to: {x, y}",
                ));
            };
            let end = to_view(to);
            out.push(message(PageEvent::Press, from));
            for step in 1..=STEPS {
                let part = f64::from(step) / f64::from(STEPS);
                let point = view::Point {
                    x: from.x + (end.x - from.x) * part,
                    y: from.y + (end.y - from.y) * part,
                };
                out.push(message(PageEvent::Hover, point));
            }
            out.push(message(PageEvent::Release, end));
        }
    }
    Ok(out)
}

/// The picture iced took of the window, as the tool's answer.
pub fn picture_of(
    shot: &iced::window::Screenshot,
    max_px: Option<u32>,
) -> Result<ToolOutput, ToolError> {
    let width = usize::try_from(shot.size.width).unwrap_or(0);
    let height = usize::try_from(shot.size.height).unwrap_or(0);
    pdftouch_mcp::picture(width, height, &shot.rgba, max_px, ShotTarget::Window)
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
    use pdftouch_mcp::ScreenshotArgs;
    use pdftouch_ui::store::Store;

    #[test]
    fn calls_become_answers_pictures_or_played_messages() {
        let mut ctl = Controller::new(Store::in_memory());
        assert!(matches!(
            window_work(&mut ctl, &WindowCall::UiState, false),
            Work::Done(Ok(_))
        ));
        let shot = |target| {
            WindowCall::Screenshot(ScreenshotArgs {
                target,
                max_px: None,
            })
        };
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Window), false),
            Work::Picture
        ));
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Window), true),
            Work::Done(Err(_))
        ));
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Dialog), false),
            Work::Done(Err(_))
        ));
        let key = WindowCall::Key(pdftouch_mcp::KeyArgs {
            keys: pdftouch_mcp::KeyChord {
                key: KeyName::Z,
                ctrl: true,
                shift: false,
                alt: false,
            },
        });
        let Work::Play(played) = window_work(&mut ctl, &key, false) else {
            panic!("a key is played");
        };
        assert!(matches!(played.as_slice(), [Message::Key(_)]));
    }

    #[test]
    fn typed_lines_end_with_ok() {
        let played = typed("ab\ncd");
        assert_eq!(played.len(), 3);
        assert!(matches!(
            played.get(1),
            Some(Message::Dialog(DialogMessage::Form(Event::Ok)))
        ));
    }

    #[test]
    fn a_bridge_without_a_pipe_has_no_events() {
        let mut bridge = Bridge {
            live: Live::new(),
            events: None,
            replies: None,
        };
        let mut ctl = Controller::new(Store::in_memory());
        assert!(!bridge.take_events(&mut ctl).0);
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
        assert!(bridge.take_events(&mut ctl).0);
        assert!(ctl.ai_connected);
        assert!(ctl.window_title().ends_with(" - AI connected"));
        assert!(events_in.send(PipeEvent::Disconnected).is_ok());
        assert!(bridge.take_events(&mut ctl).0);
        assert!(!ctl.ai_connected);
        assert!(!ctl.window_title().ends_with(" - AI connected"));
    }
}
