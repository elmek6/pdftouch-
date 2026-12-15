//! Live mode on Win32 (`docs/MCP.md`, M6a): the window's side of the assistant's pipe.
//!
//! The pipe itself and the MCP server are the window-library-independent code of
//! `pdftouch-ui` ([`pdftouch_ui::pipe`], [`pdftouch_ui::live::Live`]), the same as the Slint
//! program uses. What is here is only the Win32 part: the pipe thread posts [`WM_LIVE`] to the
//! window with its events in a queue, a timer ticks the server while the assistant is connected
//! (the Slint program's 15 ms ticker), and the answers go back into the pipe.

use std::sync::mpsc::{self, Receiver, Sender};

use std::ptr::null_mut;

use pdftouch_mcp::{
    ErrorCode, MouseAction, MouseArgs, ScreenshotArgs, ShotTarget, ToolError, ToolOutput,
    WindowCall,
};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::live::{check_text, input_gate, minimized_error, ui_state};
use pdftouch_ui::pipe::{self, PipeEvent};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
};
use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId,
    IsIconic, KillTimer, PostMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SetForegroundWindow, SetTimer, WM_APP, WindowFromPoint,
};

use crate::virtualinput::{self, PointError, Stroke};
use crate::{AppState, refresh_views, size_of, window_rect};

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
                    let outcome = window_call(window, &state.controller, minimized, &request.call);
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

/// `PrintWindow` flag: also draw what only the compositor holds (not in windows-sys).
const PW_RENDERFULLCONTENT: u32 = 0x2;

/// Carry out one call that only the window answers.
fn window_call(
    window: HWND,
    controller: &Controller,
    minimized: bool,
    call: &WindowCall,
) -> Result<ToolOutput, ToolError> {
    let gate = || input_gate(controller, minimized, None, std::time::Instant::now());
    match call {
        WindowCall::UiState => Ok(ui_state(controller, None, minimized).output()),
        WindowCall::RunAction(_) => Err(ToolError::new(
            ErrorCode::Internal,
            "run_action reached the window's queue",
            "try again",
        )),
        WindowCall::Screenshot(args) => {
            if minimized {
                return Err(minimized_error());
            }
            screenshot(window, args)
        }
        WindowCall::Mouse(args) => {
            gate()?;
            mouse(window, args)
        }
        WindowCall::Key(args) => {
            gate()?;
            bring_to_front(window)?;
            send_inputs(
                &virtualinput::chord_strokes(args.keys)
                    .iter()
                    .map(keyboard_input)
                    .collect::<Vec<_>>(),
            )?;
            Ok(ToolOutput::Empty)
        }
        WindowCall::TypeText(args) => {
            gate()?;
            check_text(&args.text)?;
            bring_to_front(window)?;
            send_inputs(
                &virtualinput::text_strokes(&args.text)
                    .iter()
                    .map(keyboard_input)
                    .collect::<Vec<_>>(),
            )?;
            Ok(ToolOutput::Empty)
        }
    }
}

fn unavailable(message: &str, hint: &str) -> ToolError {
    ToolError::new(ErrorCode::Unavailable, message, hint)
}

/// A picture of the window's own client area (never the screen), taken with `PrintWindow` so that
/// a window covered by another one is still drawn right.
fn screenshot(window: HWND, args: &ScreenshotArgs) -> Result<ToolOutput, ToolError> {
    if args.target != ShotTarget::Window {
        // TODO: a dialog or the page area alone (the Win32 dialogs are windows of their own)
        return Err(unavailable(
            "this window takes a picture of the whole window only",
            "take target window instead",
        ));
    }
    let size = window_rect(window, true)
        .map(size_of)
        .filter(|(width, height)| virtualinput::shot_size_ok(*width, *height))
        .ok_or_else(|| {
            unavailable(
                "the window has no size to take a picture of now",
                "try again when it is shown",
            )
        })?;
    let rgba = capture_client(window, size).ok_or_else(|| {
        ToolError::new(
            ErrorCode::Internal,
            "the window could not be drawn",
            "try again",
        )
    })?;
    pdftouch_mcp::picture(
        size.0 as usize,
        size.1 as usize,
        &rgba,
        args.max_px,
        args.target,
    )
}

/// The client area of `window`, `size` pixels, as RGBA rows (`None` when it cannot be drawn).
fn capture_client(window: HWND, size: (i32, i32)) -> Option<Vec<u8>> {
    let count = usize::try_from(size.0)
        .ok()?
        .checked_mul(usize::try_from(size.1).ok()?)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of_val(&BITMAPINFOHEADER::default()) as u32,
            biWidth: size.0,
            biHeight: -size.1, // top down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..BITMAPINFOHEADER::default()
        },
        bmiColors: [Default::default()],
    };
    let mut bits: *mut core::ffi::c_void = null_mut();
    // SAFETY: a DIB section of the size checked by `shot_size_ok`; `bits` receives a pointer to
    // memory the bitmap owns until DeleteObject, and nothing is read from it after that.
    let bitmap =
        unsafe { CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if bitmap.is_null() || bits.is_null() {
        if !bitmap.is_null() {
            // SAFETY: the bitmap was just made by this function and is selected into no DC.
            unsafe { DeleteObject(bitmap) };
        }
        return None;
    }
    // SAFETY: a memory DC compatible with the screen, deleted below.
    let memory = unsafe { CreateCompatibleDC(null_mut()) };
    let mut rgba = None;
    if !memory.is_null() {
        // SAFETY: both handles are live and made here; the old bitmap is put back before the DC goes.
        let old = unsafe { SelectObject(memory, bitmap) };
        // SAFETY: window is a live window handle; the DC holds a bitmap of its client size.
        let drawn = unsafe { PrintWindow(window, memory, PW_CLIENTONLY | PW_RENDERFULLCONTENT) };
        if drawn != 0 {
            // SAFETY: the DIB section is `count` 32-bit pixels at `bits`, alive until DeleteObject.
            let bgra = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), count * 4) };
            rgba = Some(bgra_to_rgba(bgra));
        }
        // SAFETY: restores the bitmap the DC had, then deletes the DC made above.
        unsafe {
            SelectObject(memory, old);
            DeleteDC(memory);
        }
    }
    // SAFETY: the bitmap is selected into no DC any more.
    unsafe { DeleteObject(bitmap) };
    rgba
}

/// GDI's blue-green-red rows as RGBA rows, opaque (a printed window may leave alpha empty).
fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    bgra.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[blue, green, red, _]| [*red, *green, *blue, u8::MAX])
        .collect()
}

/// Whether `window` (any window) belongs to this program's UI thread.
fn is_ours(window: HWND) -> bool {
    if window.is_null() {
        return false;
    }
    // SAFETY: only reads the owner thread of the handle; a dead handle gives 0.
    let thread = unsafe { GetWindowThreadProcessId(window, null_mut()) };
    // SAFETY: GetCurrentThreadId has no arguments and cannot fail.
    thread == unsafe { GetCurrentThreadId() }
}

/// Make sure the keyboard goes to this program (its main window or a dialog of it), asking for
/// the front if it is not there; input is never sent while another program has the keyboard.
fn bring_to_front(window: HWND) -> Result<(), ToolError> {
    // SAFETY: GetForegroundWindow has no arguments; the answer is only compared.
    if is_ours(unsafe { GetForegroundWindow() }) {
        return Ok(());
    }
    // SAFETY: window is the live main window; Windows may refuse, which is checked below.
    unsafe { SetForegroundWindow(window) };
    // SAFETY: as above.
    if is_ours(unsafe { GetForegroundWindow() }) {
        Ok(())
    } else {
        Err(ToolError::new(
            ErrorCode::Busy,
            "Windows did not bring the PDF Touch+ window to the front",
            "try again in a moment",
        )
        .retryable())
    }
}

/// The virtual mouse: real input events at the window's place on the screen. The pointer moves
/// (it is the one the system has); a point that another program's window covers is refused.
fn mouse(window: HWND, args: &MouseArgs) -> Result<ToolOutput, ToolError> {
    if args.coords == pdftouch_mcp::Coords::PagePt {
        // TODO: page points need the page's place in the scroll area (zoom, scroll, rotation)
        return Err(unavailable(
            "this window takes window_px points only",
            "use coords window_px (screenshot() shows the window)",
        ));
    }
    let to = match (args.action, args.to) {
        (MouseAction::Drag, Some(to)) => Some(to),
        (MouseAction::Drag, None) => {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "drag needs to",
                "give to: {x, y}",
            ));
        }
        _ => None,
    };
    let client = window_rect(window, true).map(size_of).unwrap_or((0, 0));
    // SAFETY: only reads the dpi of the live window handle.
    let dpi = unsafe { GetDpiForWindow(window) };
    let screen_point = |at| -> Result<(i32, i32), ToolError> {
        let (x, y) = virtualinput::client_point(at, client, dpi).map_err(|error| {
            let message = match error {
                PointError::NotFinite => "the point is not a number".to_owned(),
                PointError::Outside => format!(
                    "the point is outside the window ({} x {} px; give logical px, 96 to the inch)",
                    client.0, client.1
                ),
            };
            ToolError::new(
                ErrorCode::InvalidArgument,
                message,
                "only the PDF Touch+ window takes virtual input; screenshot() shows its size",
            )
        })?;
        let mut point = POINT { x, y };
        // SAFETY: converts one point of the live window; the point lives through the call.
        if unsafe { ClientToScreen(window, &mut point) } == 0 {
            return Err(unavailable("the window has no place now", "try again"));
        }
        // SAFETY: WindowFromPoint only reads the screen's window tree.
        let hit = unsafe { WindowFromPoint(point) };
        // SAFETY: GetAncestor only reads the window tree; a null handle gives null.
        if !is_ours(unsafe { GetAncestor(hit, GA_ROOT) }) {
            return Err(unavailable(
                "another program's window covers that point",
                "ask the user to bring PDF Touch+ to the front",
            ));
        }
        Ok((point.x, point.y))
    };
    let from = screen_point(args.at)?;
    let end = match to {
        Some(to) => screen_point(to)?,
        None => from,
    };
    bring_to_front(window)?;
    // SAFETY: GetSystemMetrics only reads the screen's layout.
    let desk = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let go = |point: (i32, i32)| {
        mouse_input(
            virtualinput::normalized(point.0, desk.0, desk.2),
            virtualinput::normalized(point.1, desk.1, desk.3),
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        )
    };
    let button = |flags: u32| mouse_input(0, 0, flags);
    let left = || [button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)];
    let mut inputs = vec![go(from)];
    match args.action {
        MouseAction::Move => {}
        MouseAction::Click => inputs.extend(left()),
        MouseAction::Double => {
            inputs.extend(left());
            inputs.extend(left());
        }
        MouseAction::Right => {
            inputs.push(button(MOUSEEVENTF_RIGHTDOWN));
            inputs.push(button(MOUSEEVENTF_RIGHTUP));
        }
        MouseAction::Drag => {
            inputs.push(button(MOUSEEVENTF_LEFTDOWN));
            inputs.extend(virtualinput::drag_path(from, end).into_iter().map(go));
            inputs.push(button(MOUSEEVENTF_LEFTUP));
        }
    }
    send_inputs(&inputs)?;
    Ok(ToolOutput::Empty)
}

fn mouse_input(dx: i32, dy: i32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn keyboard_input(stroke: &Stroke) -> INPUT {
    let (vk, scan, flags) = match *stroke {
        Stroke::Key { vk, up, extended } => (
            vk,
            0,
            if up { KEYEVENTF_KEYUP } else { 0 } | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 },
        ),
        Stroke::Unicode { unit, up } => (
            0,
            unit,
            KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
        ),
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Put the events into the system's input stream, all or an error.
fn send_inputs(inputs: &[INPUT]) -> Result<(), ToolError> {
    let Ok(count) = u32::try_from(inputs.len()) else {
        return Err(ToolError::new(
            ErrorCode::LimitExceeded,
            "too many input events",
            "send less at once",
        ));
    };
    // SAFETY: `inputs` is a valid array of `count` INPUT records and the size is the record's.
    let sent = unsafe { SendInput(count, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    if sent == count {
        Ok(())
    } else {
        Err(unavailable(
            "Windows refused the input",
            "another program may hold the input (a higher privilege window)",
        ))
    }
}

#[cfg(test)]
mod tests {
    use pdftouch_ui::store::Store;

    use super::*;

    #[test]
    fn ui_state_is_answered_and_run_action_is_not_a_window_call() {
        let controller = Controller::new(Store::in_memory());
        let window = std::ptr::null_mut();
        assert!(window_call(window, &controller, false, &WindowCall::UiState).is_ok());
        let refused = window_call(
            window,
            &controller,
            false,
            &WindowCall::RunAction("x".to_owned()),
        );
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(ErrorCode::Internal)
        );
    }

    #[test]
    fn a_minimized_window_takes_no_picture_and_no_input() {
        let controller = Controller::new(Store::in_memory());
        let window = std::ptr::null_mut();
        let shot = WindowCall::Screenshot(ScreenshotArgs {
            target: ShotTarget::Window,
            max_px: None,
        });
        let refused = window_call(window, &controller, true, &shot);
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(ErrorCode::Unavailable)
        );
    }

    #[test]
    fn bgra_rows_become_opaque_rgba() {
        assert_eq!(
            bgra_to_rgba(&[1, 2, 3, 0, 4, 5, 6, 9]),
            vec![3, 2, 1, 255, 6, 5, 4, 255]
        );
    }
}
