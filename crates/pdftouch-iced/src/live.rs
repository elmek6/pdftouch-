//! Live mode: an assistant talks to the window through the HTTP gate of `pdftouch_ui::httpgate`
//! while the `AI Access` switch is on (status bar, View menu). The gate's thread queues its
//! events and wakes the window through a subscription; the events are handled on the window's
//! thread, by `pdftouch_ui::live`.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use iced::futures::channel::mpsc as wake;
use iced::futures::{SinkExt, Stream, StreamExt};
use pdftouch_mcp::ShotTarget;
use pdftouch_mcp::http::GateEvent;
use pdftouch_mcp::{
    ActionRequest, At, Coords, ErrorCode, FocusedField, KeyName, MouseAction, MouseArgs, ToolError,
    ToolOutput, WindowCall,
};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::controller::Dialog;
use pdftouch_ui::dialogform::Event;
use pdftouch_ui::gesture::PageFrame;
use pdftouch_ui::httpgate;
use pdftouch_ui::live::Live;
use pdftouch_ui::view;

use iced::advanced::widget::operation::{Operation, Outcome};
use iced::keyboard;

use crate::Message;
use crate::dialog::DialogMessage;
use crate::page_view::{PageEvent, PageMessage};

/// The receiving end of the wake-ups, taken once by the subscription's stream.
static WAKES: OnceLock<Mutex<Option<wake::UnboundedReceiver<()>>>> = OnceLock::new();

/// When the person last used the mouse or keyboard on the window (real events only: the
/// virtual ones are played as messages and never pass through iced's event stream).
static LAST_USER_INPUT: Mutex<Option<Instant>> = Mutex::new(None);

/// Note that the person just used the window.
pub fn note_user_input() {
    if let Ok(mut last) = LAST_USER_INPUT.lock() {
        *last = Some(Instant::now());
    }
}

/// Set the clock of the one-second rule, for the window tests.
#[cfg(test)]
pub fn set_user_input(at: Option<Instant>) {
    if let Ok(mut last) = LAST_USER_INPUT.lock() {
        *last = at;
    }
}

fn last_user_input() -> Option<Instant> {
    LAST_USER_INPUT.lock().ok().and_then(|last| *last)
}

/// What only the running window knows when a call is handled.
pub struct Facts<'a> {
    /// The window is minimized.
    pub minimized: bool,
    /// The text box that has the keyboard.
    pub focused: Option<FocusedField>,
    /// What that box holds.
    pub held: &'a str,
    /// The page under a window point (pixels), with the point in that page's view pixels;
    /// `Some(page)` answers for that page wherever the point is (the end of a drag).
    pub locate: &'a dyn Fn(f64, f64, Option<usize>) -> Option<(usize, view::Point)>,
}

/// The window's side of live mode.
pub struct Bridge {
    live: Live,
    /// The gate's events, queued by its thread.
    events: Receiver<GateEvent>,
    /// Where the gate's thread puts them (cloned for each start of the gate).
    events_in: Sender<GateEvent>,
    /// Wakes the window when an event is queued.
    wake_in: wake::UnboundedSender<()>,
    /// The gate while it listens.
    gate: Option<httpgate::Running>,
    /// Where the replies to the connected assistant go.
    replies: Option<Sender<String>>,
    /// The callers the person has allowed, as the gate's thread reads them.
    allowed: pdftouch_mcp::http::Allowed,
    /// Callers waiting for the person's answer: the dialog's number, who, where the answer goes.
    asks: Vec<Ask>,
    /// The number the next question gets.
    next_ask: u64,
    /// The first sync has run: a gate started after it was the person's click.
    synced: bool,
}

/// A caller the person is asked about.
struct Ask {
    job: u64,
    agent: pdftouch_mcp::http::Agent,
    answer: Sender<bool>,
}

/// The questions about callers are numbered from here, so that they never meet the number of
/// a job of the server (whose answers go the other way).
pub(crate) const ASK_BASE: u64 = 1 << 62;

impl Bridge {
    /// A bridge whose gate is off; [`Self::sync_gate`] starts it when the switch is on.
    pub fn start() -> Self {
        let (events_in, events) = mpsc::channel();
        let (wake_in, wakes) = wake::unbounded();
        let _ = WAKES.set(Mutex::new(Some(wakes)));
        Self {
            live: Live::new(),
            events,
            events_in,
            wake_in,
            gate: None,
            replies: None,
            allowed: Default::default(),
            asks: Vec::new(),
            next_ask: ASK_BASE,
            synced: false,
        }
    }

    /// Queue an event as the gate's thread does, for the window tests.
    #[cfg(test)]
    pub fn queue(&self, event: GateEvent) {
        let _ = self.events_in.send(event);
    }

    /// Keep the gate's list of allowed callers the same as the stored one.
    fn share_allowed(&self, ctl: &Controller) {
        if let Ok(mut shared) = self.allowed.lock()
            && (shared.len() != ctl.ai_allowed.len()
                || ctl.ai_allowed.iter().any(|key| !shared.contains(key)))
        {
            *shared = ctl.ai_allowed.iter().cloned().collect();
        }
    }

    /// Hand the person's answer about a caller to the gate, and show the next question.
    fn settle_asks(&mut self, ctl: &mut Controller) {
        if let Some((job, allow)) = ctl.approval_answer
            && job >= ASK_BASE
        {
            ctl.approval_answer = None;
            if let Some(at) = self.asks.iter().position(|ask| ask.job == job) {
                let ask = self.asks.remove(at);
                if allow {
                    ctl.allow_ai(&ask.agent.key());
                }
                let _ = ask.answer.send(allow);
            }
        }
        if ctl.dialog.is_none()
            && let Some(ask) = self.asks.first()
        {
            ctl.dialog = Some(Dialog::Approve(pdftouch_mcp::Approval {
                job: ask.job,
                question: format!(
                    "An assistant wants to use your open documents.\n\nFrom: {}\nProgram: {}\n\nAllow it? PDF Touch+ remembers the ones you allow (View > Forget AI Permissions).",
                    ask.agent
                        .origin
                        .as_deref()
                        .unwrap_or("a program on this computer"),
                    if ask.agent.user_agent.is_empty() {
                        "(unknown)"
                    } else {
                        &ask.agent.user_agent
                    }
                ),
            }));
        }
    }

    /// Make the gate match the `AI Access` switch: start or stop it, and say in
    /// `ctl.ai_gate` what happened (a gate that cannot start switches the setting off).
    pub fn sync_gate(&mut self, ctl: &mut Controller) {
        self.share_allowed(ctl);
        let clicked = std::mem::replace(&mut self.synced, true);
        if ctl.ai_access == self.gate.is_some() {
            return;
        }
        if !ctl.ai_access {
            if let Some(gate) = self.gate.take() {
                gate.stop();
            }
            self.replies = None;
            ctl.ai_connected = false;
            ctl.ai_gate.clear();
            for ask in self.asks.drain(..) {
                let _ = ask.answer.send(false);
            }
            return;
        }
        let events_in = self.events_in.clone();
        let wake_in = self.wake_in.clone();
        let started = httpgate::start(std::sync::Arc::clone(&self.allowed), move |event| {
            if events_in.send(event).is_ok() {
                let _ = wake_in.unbounded_send(());
            }
        });
        match started {
            Ok(gate) => {
                ctl.ai_gate = format!(
                    "Address: http://127.0.0.1:{}/mcp. The first time an assistant calls, you are asked.",
                    gate.port
                );
                // The user pressed the switch to hand the address to an assistant: copy it.
                if clicked {
                    let _ = pdftouch_ui::sysclip::put_plain_text(&format!(
                        "Assistants may ask to connect. Click to stop.\n{}",
                        ctl.ai_gate
                    ));
                }
                self.gate = Some(gate);
            }
            Err(message) => {
                ctl.ai_access = false;
                ctl.ai_gate = message;
                ctl.set_flag_ai_access(false);
            }
        }
    }

    /// Handle what the pipe has queued. Returns whether anything came, and the calls only the
    /// window can carry out (pictures, virtual input): answer each with [`Self::answer`].
    pub fn take_events(&mut self, ctl: &mut Controller) -> (bool, Vec<ActionRequest>) {
        let queued: Vec<GateEvent> = self.events.try_iter().collect();
        let any = !queued.is_empty();
        self.settle_asks(ctl);
        let mut work = Vec::new();
        for event in queued {
            match event {
                GateEvent::Ask(agent, answer) => {
                    self.next_ask += 1;
                    self.asks.push(Ask {
                        job: self.next_ask,
                        agent,
                        answer,
                    });
                    self.settle_asks(ctl);
                }
                GateEvent::Connected(sender) => {
                    self.replies = Some(sender);
                    ctl.ai_connected = true;
                }
                GateEvent::Line(line) => {
                    let replies = self.live.handle(ctl, &line);
                    self.send(replies);
                    work.extend(self.live.take_window_work());
                }
                GateEvent::Disconnected => {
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
        self.live.has_work(ctl) || !self.asks.is_empty()
    }

    /// Move the server's jobs a step. Returns whether the window must be written again.
    pub fn pump(&mut self, ctl: &mut Controller) -> bool {
        self.settle_asks(ctl);
        if !self.live.has_work(ctl) {
            return !self.asks.is_empty();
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
    /// Take a picture of the window (iced's own drawing, never the screen), then keep the
    /// part this target names.
    Picture(ShotTarget),
    /// Play these messages, as if the person had done it, then answer with nothing.
    Play(Vec<Message>),
}

/// What a call only the window answers asks of it.
pub fn window_work(ctl: &mut Controller, call: &WindowCall, facts: &Facts) -> Work {
    let minimized = facts.minimized;
    let gate = |ctl: &Controller| {
        pdftouch_ui::live::input_gate(ctl, minimized, last_user_input(), Instant::now())
    };
    let played = match call {
        WindowCall::UiState => {
            return Work::Done(Ok(pdftouch_ui::live::ui_state(
                ctl,
                facts.focused,
                minimized,
            )
            .output()));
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
            if args.target == ShotTarget::Dialog && ctl.dialog.is_none() {
                return Work::Done(Err(ToolError::new(
                    ErrorCode::NotFound,
                    "no dialog is open",
                    "ui_state() tells what is open",
                )));
            }
            return Work::Picture(args.target);
        }
        WindowCall::Mouse(args) => gate(ctl).and_then(|()| mouse(ctl, args, facts)),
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
            .map(|()| match facts.focused {
                Some(FocusedField::FindBox) => typed_into_box(
                    facts.held,
                    &args.text,
                    Message::FindText,
                    &Message::FindSubmit,
                ),
                Some(FocusedField::PageBox) => typed_into_box(
                    facts.held,
                    &args.text,
                    Message::PageBox,
                    &Message::PageSubmit,
                ),
                Some(FocusedField::PropertyEdit) => typed_into_box(
                    facts.held,
                    &args.text,
                    Message::PropText,
                    &Message::PropFinished,
                ),
                _ => typed(&args.text),
            }),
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

/// Text typed into a box of the window (find, page, property) goes to the end of what it holds;
/// a new line is the box's Enter.
fn typed_into_box(
    held: &str,
    text: &str,
    change: fn(String) -> Message,
    enter: &Message,
) -> Vec<Message> {
    let mut held = held.to_owned();
    let mut out = Vec::new();
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push(enter.clone());
        }
        if !line.is_empty() {
            held.push_str(line);
            out.push(change(held.clone()));
        }
    }
    out
}

/// The virtual mouse on the pages: points in page points (PDF space, y up) on the current
/// page, or in window pixels on any page. iced cannot play a mouse event on the menus and bars.
fn mouse(ctl: &mut Controller, args: &MouseArgs, facts: &Facts) -> Result<Vec<Message>, ToolError> {
    const STEPS: u16 = 8;
    let no_page = || {
        ToolError::new(
            ErrorCode::Unavailable,
            "no page is shown",
            "open a document first",
        )
    };
    // where the point is: a page and a place in its view pixels
    let (page, from, end) = match args.coords {
        Coords::PagePt => {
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
            (page, to_view(args.at), args.to.map(to_view))
        }
        Coords::WindowPx => {
            let (page, from) = (facts.locate)(args.at.x, args.at.y, None).ok_or_else(|| {
                ToolError::new(
                    ErrorCode::InvalidArgument,
                    "that window point is not on a page: the iced window takes window pixels on pages only",
                    "give a point on a page, or use run_action for the menus and bars",
                )
            })?;
            let end = args
                .to
                .and_then(|to| (facts.locate)(to.x, to.y, Some(page)))
                .map(|(_, point)| point);
            (page, from, end)
        }
    };
    let message = |event: PageEvent, at: view::Point| {
        let window = match args.coords {
            Coords::WindowPx => (args.at.x as f32, args.at.y as f32),
            Coords::PagePt => (at.x as f32, at.y as f32),
        };
        Message::Page(PageMessage {
            page,
            event,
            at,
            window,
        })
    };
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
            let Some(end) = end else {
                return Err(ToolError::new(
                    ErrorCode::InvalidArgument,
                    "drag needs to",
                    "give to: {x, y}",
                ));
            };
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

/// The picture iced took of the window, as the tool's answer: the whole window, or the part
/// of it in `part` (logical pixels; what `target` names).
pub fn picture_of(
    shot: &iced::window::Screenshot,
    max_px: Option<u32>,
    target: ShotTarget,
    part: Option<iced::Rectangle>,
) -> Result<ToolOutput, ToolError> {
    let cropped;
    let shot = match (target, part) {
        (ShotTarget::Window, _) => shot,
        (_, Some(part)) => {
            cropped = crop(shot, part)?;
            &cropped
        }
        (_, None) => {
            return Err(ToolError::new(
                ErrorCode::Unavailable,
                "that part of the window has no place now",
                "take target window instead",
            ));
        }
    };
    let width = usize::try_from(shot.size.width).unwrap_or(0);
    let height = usize::try_from(shot.size.height).unwrap_or(0);
    pdftouch_mcp::picture(width, height, &shot.rgba, max_px, target)
}

/// The part of a picture, `part` being in logical pixels.
fn crop(
    shot: &iced::window::Screenshot,
    part: iced::Rectangle,
) -> Result<iced::window::Screenshot, ToolError> {
    let scale = if shot.scale_factor.is_finite() && shot.scale_factor > 0.0 {
        shot.scale_factor
    } else {
        1.0
    };
    let edge = |value: f32, most: u32| -> u32 {
        let px = (value * scale).round();
        if px.is_finite() && px > 0.0 {
            (px as u32).min(most)
        } else {
            0
        }
    };
    let (x0, y0) = (
        edge(part.x, shot.size.width),
        edge(part.y, shot.size.height),
    );
    let x1 = edge(part.x + part.width, shot.size.width);
    let y1 = edge(part.y + part.height, shot.size.height);
    let unusable = |what: &str| {
        ToolError::new(
            ErrorCode::Unavailable,
            format!("that part of the window {what}"),
            "take target window instead",
        )
    };
    if x1 <= x0 || y1 <= y0 {
        return Err(unusable("has no size now"));
    }
    shot.crop(iced::Rectangle {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
    .map_err(|_| unusable("could not be cut out"))
}

/// Finds a container's place in the window by its id.
struct FindBounds {
    id: iced::widget::Id,
    found: Option<iced::Rectangle>,
}

impl Operation<Option<iced::Rectangle>> for FindBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<iced::Rectangle>>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if id == Some(&self.id) {
            self.found = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<Option<iced::Rectangle>> {
        Outcome::Some(self.found)
    }
}

/// Where the container with this id is in the window (logical pixels), once the window is laid
/// out; `None` when there is no such container.
pub fn bounds_of(id: iced::widget::Id) -> iced::Task<Option<iced::Rectangle>> {
    iced::advanced::widget::operate(FindBounds { id, found: None })
}

/// Looks for the text box that has the keyboard. One operation that always answers: iced's
/// `is_focused` says nothing at all for a box that is not on screen, and a call that is never
/// answered holds the whole gate (it serves one request at a time).
#[derive(Default)]
struct FindFocus {
    found: Option<FocusedField>,
}

impl Operation<Option<FocusedField>> for FindFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Option<FocusedField>>)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        id: Option<&iced::widget::Id>,
        _bounds: iced::Rectangle,
        state: &mut dyn iced::advanced::widget::operation::Focusable,
    ) {
        let Some(id) = id else { return };
        if !state.is_focused() {
            return;
        }
        let known = [
            (crate::FIND_ID, FocusedField::FindBox),
            (crate::PAGE_BOX_ID, FocusedField::PageBox),
            (crate::PROP_EDIT_ID, FocusedField::PropertyEdit),
        ];
        for (name, field) in known {
            if *id == name {
                self.found = Some(field);
            }
        }
    }

    fn finish(&self) -> Outcome<Option<FocusedField>> {
        Outcome::Some(self.found)
    }
}

/// The text box that has the keyboard (`None`: none has).
pub fn focus_probe() -> iced::Task<Option<FocusedField>> {
    iced::advanced::widget::operate(FindFocus::default())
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
        let nowhere = |_: f64, _: f64, _: Option<usize>| None;
        let window = Facts {
            minimized: false,
            focused: None,
            held: "",
            locate: &nowhere,
        };
        let hidden = Facts {
            minimized: true,
            ..window
        };
        assert!(matches!(
            window_work(&mut ctl, &WindowCall::UiState, &window),
            Work::Done(Ok(_))
        ));
        let shot = |target| {
            WindowCall::Screenshot(ScreenshotArgs {
                target,
                max_px: None,
            })
        };
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Window), &window),
            Work::Picture(ShotTarget::Window)
        ));
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Window), &hidden),
            Work::Done(Err(_))
        ));
        assert!(matches!(
            window_work(&mut ctl, &shot(ShotTarget::Dialog), &window),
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
        let Work::Play(played) = window_work(&mut ctl, &key, &window) else {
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
    fn a_bridge_with_the_gate_off_has_no_events() {
        let mut bridge = Bridge::start();
        let mut ctl = Controller::new(Store::in_memory());
        assert!(!bridge.take_events(&mut ctl).0);
        assert!(!bridge.pump(&mut ctl));
    }

    #[test]
    fn connect_and_disconnect_mark_the_title() {
        let mut bridge = Bridge::start();
        let events_in = bridge.events_in.clone();
        let mut ctl = Controller::new(Store::in_memory());
        let (replies, _answers) = mpsc::channel();
        assert!(events_in.send(GateEvent::Connected(replies)).is_ok());
        assert!(bridge.take_events(&mut ctl).0);
        assert!(ctl.ai_connected);
        assert!(ctl.window_title().ends_with(" - AI connected"));
        assert!(events_in.send(GateEvent::Disconnected).is_ok());
        assert!(bridge.take_events(&mut ctl).0);
        assert!(!ctl.ai_connected);
        assert!(!ctl.window_title().ends_with(" - AI connected"));
    }

    #[test]
    fn the_focus_search_answers_even_with_no_box_on_screen() {
        assert!(matches!(FindFocus::default().finish(), Outcome::Some(None)));
    }
}
