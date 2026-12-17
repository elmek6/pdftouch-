//! The Slint half of the program: the window of `ui/main.slint` over [`Controller`].
//!
//! This is the only module that knows the window library. It
//! fills the window's models from what the controller says (menu lines, toolbars, the page, the
//! status bar), turns the window's callbacks into commands, and carries out the [`Effect`]s the
//! commands leave for it. The window's own state is kept nowhere else: after every callback
//! [`sync`] writes it all again.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, Rgb8Pixel, Rgba8Pixel,
    SharedPixelBuffer, SharedString, VecModel,
};

use pdftouch_mcp::{
    At, Coords, ErrorCode, FocusedField, KeyName, MouseAction, MouseArgs, ShotTarget, ToolError,
    ToolOutput, WindowCall,
};
use pdftouch_pdfium::FindOptions;

use crate::slintmenu;
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{Answer, Controller, Dialog, Effect, WINDOW_TITLE, ZOOM_STEPS};
use pdftouch_ui::dialogform::{
    self, Event as FormEvent, Form, Kind as FormKind, PRESETS, Previews,
};
use pdftouch_ui::gesture::{Cursor, Gesture, PageFrame, Pointer};
use pdftouch_ui::icons::{self, IconSize};
use pdftouch_ui::keymap;
use pdftouch_ui::marks::{self, MarkKind};
use pdftouch_ui::menu::{EDIT_BAR, Entry, STANDARD_BAR, VIEW_BAR};
use pdftouch_ui::panelstate::{self, Choice, Line, LineKind, PER_FRAME, PropertyState, StripState};
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::render::library_error;
use pdftouch_ui::shell::{Edit, Mode, Prop, Tool};
use pdftouch_ui::store::Store;
use pdftouch_ui::strip::Strip;
use pdftouch_ui::tabs;
use pdftouch_ui::theme::{Palette, Rgb};
use pdftouch_ui::thumbs;
use pdftouch_ui::view::{self, Fit, Modifiers, Point, ResizeCursor};

// the code Slint writes from `ui/main.slint` is not ours: the no-panic check of `Derle.bat` is
// for the code written by hand
#[allow(
    missing_docs,
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::print_stdout,
    clippy::dbg_macro,
    unused,
    dead_code
)]
mod ui {
    slint::include_modules!();
}

use ui::{
    Colors, FieldFrame, FieldKind, FieldMark, FormField, ListItem, MainWindow, MenuSlot, MenuTitle,
    PageCursor, PageEvent, PageSlot, PropKind, PropLine, TabItem, ThumbSlot, ToolItem, ToolKind,
    UnsavedAnswer,
};

/// The room round the page in the page area, in pixels (see `ui/main.slint`).
const PAGE_MARGIN: f64 = 24.0;
/// What the page area keeps for its scroll bar.
const SCROLL_BAR: f64 = 16.0;

/// The space between two pages of the strip, in pixels.
const PAGE_GAP: f64 = 12.0;

/// What a page picture was drawn for: the document, the page's version, the page, the zoom and
/// the screen's scale (the fourth invariant's key).
type PageKey = (u64, pdftouch_doc::PageVersion, usize, u64, u32);

/// What the page sizes were read for: the document, its epoch and its page count.
type SizesKey = (u64, u64, usize);

/// What a row of the strip says, to write only the rows that changed.
type RowSig = (usize, [u64; 3], bool, Option<PageKey>);

/// How the pages lie one under the other, and what that was made from.
struct Laid {
    /// The document, its epoch, its page count and whether the pages follow each other.
    shape: (u64, u64, usize, bool),
    /// The zoom, as bits.
    zoom: u64,
    /// The first page of the strip: 0, or the current page when only that one shows.
    first: usize,
    /// Where each page lies.
    strip: Strip,
}

/// What the window keeps between callbacks.
struct State {
    ctl: Controller,
    /// Live mode: the MCP server inside the window.
    live: pdftouch_ui::live::Live,
    /// Live mode: where the replies to the connected assistant go.
    replies: Option<std::sync::mpsc::Sender<String>>,
    /// The command of each slot of the menu bar.
    slots: Vec<Action>,
    /// The commands of the two toolbar rows, in the order of their buttons.
    tools: [Vec<Action>; 2],
    /// The icons made so far, for the colours of the look they were made in.
    icons: HashMap<(Action, IconSize), Option<Image>>,
    /// The pictures of the pages near the view and what each was drawn for.
    images: HashMap<usize, (PageKey, Image)>,
    /// The selected objects drawn alone, for the ghost of a drag, and what that was drawn for.
    ghost: Option<((PageKey, Vec<usize>), Image)>,
    /// The size of each page in points, and what that was read for.
    sizes: Option<(SizesKey, Vec<(f64, f64)>)>,
    /// How the pages lie, as of the last time they were written.
    laid: Option<Laid>,
    /// The rows of the strip as the window has them.
    rows: Rc<VecModel<PageSlot>>,
    /// What each of those rows was written from.
    row_sigs: Vec<RowSig>,
    /// The page the view and the shell last agreed on; when the shell is on another one a
    /// command went there, and the view scrolls to it.
    seen_page: Option<usize>,
    /// A Fit command waiting for the page area's size.
    fit: Option<Fit>,
    /// What the pointer is doing with the page.
    pointer: Pointer,
    /// The pointer shape the page asks for.
    cursor: Option<Cursor>,
    /// The keys held at the pointer's last event, for the overlay of a drag.
    modifiers: Modifiers,
    /// The document and page the pointer was last working on; another one cancels its gesture.
    pointer_page: Option<(u64, usize)>,
    /// Where the pointer is on the page, in points, for the status bar.
    coord: String,
    /// What the menu models were last written from, so that they are written again only when
    /// that changed (a model written on every pointer move makes a menu flicker).
    menu_sig: Option<Vec<(String, bool)>>,
    /// The thumbnails drawn so far.
    thumbs: StripState<Image>,
    /// The cells of the thumbnail strip as the window has them, and what each was written from.
    thumb_rows: Rc<VecModel<ThumbSlot>>,
    thumb_sigs: Vec<ThumbSig>,
    /// Whether thumbnails in view are still to be drawn (a few a tick, so scrolling stays smooth).
    thumbs_owed: bool,
    /// The property list's editing state, and the lines the window has.
    props: PropertyState,
    prop_lines: Vec<Line>,
    /// What the open drop-down of the property list offers, and for which property.
    choice: Option<(Prop, Vec<Choice>)>,
    /// The pictures a form shows, and the form the window has.
    previews: Previews,
    form: Option<Form>,
    form_rows: Rc<VecModel<FormField>>,
    form_side: Rc<VecModel<FormField>>,
    /// The next write of the form makes its fields again (a field that was typed in keeps what was
    /// typed, so the boxes are made again only when the state changed under them).
    form_remake: bool,
    /// Live mode: when the user last used the mouse or the keyboard on the window (virtual
    /// input waits a moment after it).
    last_user_input: Option<Instant>,
}

/// What a cell of the thumbnail strip says: the page, whether it is the current one, whether it
/// is drawn and at what size.
type ThumbSig = (usize, bool, bool, (usize, usize));

/// Open the window and run until it is closed. `files` are opened first ("Open with" and a file
/// dragged on the program's icon hand them over as arguments).
pub fn run(files: Vec<PathBuf>) -> Result<(), slint::PlatformError> {
    pdftouch_ui::filedialog::install(&crate::filedialog::Native);
    let mut ctl = Controller::new(Store::open());
    ctl.open_files(files);
    let saved = ctl
        .shell
        .store()
        .window()
        .unwrap_or(pdftouch_ui::store::WindowState::FIRST);
    let (window, state) = build(ctl)?;
    {
        // a size stored on a larger screen, or while maximized, is cut to the work area; a
        // window that nearly fills it starts in its corner rather than hanging off the screen
        // (the first window too: left to Windows it opened partly below the taskbar)
        let area = crate::appicon::work_area();
        let saved = match area {
            Some((_, _, width, height)) => saved.fit_into((width, height)),
            None => saved,
        };
        if let Some((left, top, width, height)) = area
            && (saved.width > 0.9 * width || saved.height > 0.9 * height)
        {
            window
                .window()
                .set_position(slint::LogicalPosition::new(left, top));
        }
        window
            .window()
            .set_size(slint::LogicalSize::new(saved.width, saved.height));
        window.window().set_maximized(saved.maximized);
    }
    drop_target(&window, &state);
    if let Some(rgba) = crate::appicon::title_rgba() {
        let side = crate::appicon::TITLE_SIZE as u32;
        let buffer =
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, side, side);
        window.set_app_icon(slint::Image::from_rgba8(buffer));
    }
    if let Ok(mut state) = state.try_borrow_mut() {
        sync(&window, &mut state);
    }
    // a print job under way prints one sheet a tick, so that its window can be answered;
    // thumbnails still owed are drawn a few a tick
    let ticker = slint::Timer::default();
    {
        let (weak, state) = (window.as_weak(), Rc::clone(&state));
        ticker.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(15),
            move || {
                let (Some(window), Ok(mut state)) = (weak.upgrade(), state.try_borrow_mut()) else {
                    return;
                };
                if state.live.has_work(&state.ctl) {
                    let state = &mut *state;
                    let answered = state.ctl.approval_answer.is_some();
                    let replies = state.live.pump(&mut state.ctl);
                    let any = answered || !replies.is_empty();
                    send(state, replies);
                    if any {
                        sync(&window, state);
                    }
                }
                if state.ctl.printing.is_some() {
                    state.ctl.step_print();
                    sync(&window, &mut state);
                } else if state.thumbs_owed {
                    thumbnails(&window, &mut state);
                }
            },
        );
    }
    // live mode: the assistant's bridge (`pdftouch-mcp --live`) talks to the window through a
    // named pipe; each event is carried onto the event loop
    LIVE.with(|live| *live.borrow_mut() = Some((window.as_weak(), Rc::clone(&state))));
    pdftouch_ui::pipe::listen(|event| {
        let _ = slint::invoke_from_event_loop(move || on_pipe(event));
    });
    let ran = window.run();
    drop(ticker);
    LIVE.with(|live| *live.borrow_mut() = None);
    ran
}

/// The window and its state, as the pipe's events find them.
type LiveWindow = (slint::Weak<MainWindow>, Rc<RefCell<State>>);

thread_local! {
    /// The window and its state, for the pipe's events (they arrive on the event loop's thread).
    static LIVE: RefCell<Option<LiveWindow>> = const { RefCell::new(None) };
}

/// One event of the live-mode pipe, on the event loop.
fn on_pipe(event: pdftouch_ui::pipe::PipeEvent) {
    use pdftouch_ui::pipe::PipeEvent;
    let Some((weak, shared)) = LIVE.with(|live| live.borrow().clone()) else {
        return;
    };
    let Some(window) = weak.upgrade() else {
        return;
    };
    if let PipeEvent::Line(line) = &event {
        let replies = answer_line(&window, &shared, line);
        if let Ok(mut state) = shared.try_borrow_mut() {
            send(&mut state, replies);
        }
        return;
    }
    let Ok(mut state) = shared.try_borrow_mut() else {
        return;
    };
    let state = &mut *state;
    match event {
        PipeEvent::Connected(sender) => {
            state.replies = Some(sender);
            state.ctl.ai_connected = true;
        }
        PipeEvent::Line(_) => {}
        PipeEvent::Disconnected => {
            state.replies = None;
            state.ctl.ai_connected = false;
        }
    }
    sync(&window, state);
}

/// Send reply lines to the connected assistant.
fn send(state: &mut State, replies: Vec<String>) {
    if let Some(sender) = &state.replies {
        for reply in replies {
            if sender.send(reply).is_err() {
                state.replies = None;
                break;
            }
        }
    }
}

/// The window with its models and callbacks wired to `ctl`, before anything is written to it.
fn build(ctl: Controller) -> Result<(MainWindow, Rc<RefCell<State>>), slint::PlatformError> {
    let window = MainWindow::new()?;
    let state = Rc::new(RefCell::new(State {
        ctl,
        live: pdftouch_ui::live::Live::new(),
        replies: None,
        slots: slintmenu::slots(),
        tools: [Vec::new(), Vec::new()],
        icons: HashMap::new(),
        images: HashMap::new(),
        ghost: None,
        sizes: None,
        laid: None,
        rows: Rc::new(VecModel::default()),
        row_sigs: Vec::new(),
        seen_page: None,
        fit: None,
        pointer: Pointer::new(),
        cursor: None,
        modifiers: Modifiers::default(),
        pointer_page: None,
        coord: String::new(),
        menu_sig: None,
        thumbs: StripState::new(),
        thumb_rows: Rc::new(VecModel::default()),
        thumb_sigs: Vec::new(),
        thumbs_owed: false,
        props: PropertyState::new(),
        prop_lines: Vec::new(),
        choice: None,
        previews: Previews::new(),
        form: None,
        form_rows: Rc::new(VecModel::default()),
        form_side: Rc::new(VecModel::default()),
        form_remake: false,
        last_user_input: None,
    }));
    if let Ok(state) = state.try_borrow() {
        window.set_pages(ModelRc::from(Rc::clone(&state.rows)));
        window.set_thumb_slots(ModelRc::from(Rc::clone(&state.thumb_rows)));
        window.set_form_fields(ModelRc::from(Rc::clone(&state.form_rows)));
        window.set_form_side(ModelRc::from(Rc::clone(&state.form_side)));
        let presets: Vec<slint::Color> = PRESETS
            .iter()
            .map(|rgb| slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]))
            .collect();
        window.set_form_presets(ModelRc::new(VecModel::from(presets)));
    }
    wire(&window, &state);
    Ok((window, state))
}

/// A window that is drawn without a screen, for the pictures that `tests/screens.rs` takes of it
/// (the Python version's screenshots are the reference for the look). The caller installs a
/// Slint platform with a software window first.
pub struct Headless {
    window: MainWindow,
    state: Rc<RefCell<State>>,
}

impl Headless {
    /// A window over a controller that remembers nothing between runs.
    pub fn new(size: (f32, f32)) -> Result<Self, slint::PlatformError> {
        let (window, state) = build(Controller::new(Store::in_memory()))?;
        window
            .window()
            .set_size(slint::LogicalSize::new(size.0, size.1));
        let headless = Self { window, state };
        headless.sync();
        Ok(headless)
    }

    /// The window's Slint handle (to size it, to draw it).
    pub fn slint_window(&self) -> &slint::Window {
        self.window.window()
    }

    /// Work on the controller (open a file, run a command), then write the window again.
    pub fn with_controller(&self, work: impl FnOnce(&mut Controller)) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            work(&mut state.ctl);
        }
        self.sync();
    }

    /// Open the menu of the bar at `index` (File is 0), below the point `(x, y)` of the window.
    pub fn open_menu(&self, index: i32, x: f32, y: f32) {
        self.window
            .invoke_open_menu(index, slint::LogicalPosition::new(x, y));
    }

    /// Live mode: one line from the assistant, answered as the window answers the pipe
    /// (virtual input goes to this window).
    pub fn mcp(&self, line: &str) -> Vec<String> {
        answer_line(&self.window, &self.state, line)
    }

    /// Live mode: pretend the user used the mouse or keyboard at `at` (the clock of the
    /// one-second rule, for tests).
    pub fn note_user_input(&self, at: Instant) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.last_user_input = Some(at);
        }
    }

    /// What the find box holds (typed into it, not yet searched).
    pub fn find_box_text(&self) -> String {
        self.window.get_find_text().to_string()
    }

    /// Write the window from the controller, as after every callback.
    pub fn sync(&self) {
        if let Ok(mut state) = self.state.try_borrow_mut() {
            sync(&self.window, &mut state);
        }
    }
}

/// Files dropped on the window open as they do from the command line. Slint reports no file
/// drops of its own, so the window library's event is read; every other event goes on to Slint.
fn drop_target(window: &MainWindow, state: &Rc<RefCell<State>>) {
    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
    let (state, weak) = (Rc::clone(state), window.as_weak());
    window.window().on_winit_window_event(move |_, event| {
        if matches!(
            event,
            WindowEvent::CursorMoved { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::KeyboardInput { .. }
        ) && let Ok(mut state) = state.try_borrow_mut()
        {
            state.last_user_input = Some(Instant::now());
        }
        if let WindowEvent::DroppedFile(path) = event
            && let (Some(window), Ok(mut state)) = (weak.upgrade(), state.try_borrow_mut())
        {
            state.ctl.drop_files(vec![path.clone()]);
            sync(&window, &mut state);
        }
        EventResult::Propagate
    });
}

/// Hand every callback of the window to the controller.
fn wire(window: &MainWindow, state: &Rc<RefCell<State>>) {
    let slot = |window: &MainWindow| {
        let (state, weak) = (Rc::clone(state), window.as_weak());
        move |slot: i32| {
            let (Some(window), Ok(mut state)) = (weak.upgrade(), state.try_borrow_mut()) else {
                return;
            };
            let action = usize::try_from(slot)
                .ok()
                .and_then(|slot| state.slots.get(slot).copied());
            if let Some(action) = action {
                state.ctl.perform(action);
            }
            sync(&window, &mut state);
        }
    };
    window.on_command(slot(window));

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_open_recent(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.perform(Action::OpenRecent(index));
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_switch_document(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.shell.switch_to(index);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_tool(move |row, index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let action = usize::try_from(row)
            .ok()
            .zip(usize::try_from(index).ok())
            .and_then(|(row, index)| state.tools.get(row)?.get(index).copied());
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_find_submit(move |backwards| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.find_text = window.get_find_text().to_string();
        state.ctl.find_options = find_options(&window);
        state.ctl.submit_find(backwards);
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_find_step(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.find_text = window.get_find_text().to_string();
        state.ctl.find_options = find_options(&window);
        let action = [Action::FindPrevious, Action::FindNext]
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .copied();
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_find_closed(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.shell.find_clear();
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_submit(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.page_box = window.get_page_box().to_string();
        state.ctl.submit_page_box();
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_step(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let action = [
            Action::FirstPage,
            Action::PreviousPage,
            Action::NextPage,
            Action::LastPage,
        ]
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .copied();
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_zoom_picked(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Some(percent) = usize::try_from(index)
            .ok()
            .and_then(|index| ZOOM_STEPS.get(index).copied())
        {
            state.ctl.zoom_percent(percent);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_fit_picked(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Some(fit) = usize::try_from(index)
            .ok()
            .and_then(|index| Fit::ALL.get(index))
        {
            state.fit = Some(*fit);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_zoom_submit(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let text = window.get_zoom_box();
        if let Some(fit) = state.ctl.submit_zoom_box(&text) {
            state.fit = Some(fit);
        }
        // Enter leaves the box, so that it shows the zoom again
        window.invoke_focus_keys();
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_tab_picked(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.shell.switch_to(index);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_tab_nav(move |delta| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if delta != 0 {
            state.ctl.shell.cycle(delta > 0);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_tab_closed(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.close_tab(index);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_layout_changed(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_event(move |page, event, x, y, shift, ctrl, alt| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return false;
        };
        let at = Point::new(f64::from(x), f64::from(y));
        let modifiers = Modifiers { shift, ctrl, alt };
        state.modifiers = modifiers;
        let (changed, menu) =
            pointer_event(&mut state, usize::try_from(page).ok(), event, at, modifiers);
        window.set_coord_label(state.coord.as_str().into());
        if changed {
            sync(&window, &mut state);
        } else {
            overlay(&window, &mut state);
        }
        menu
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_scrolled(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        follow_scroll(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_zoom(move |delta| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        // a notch of the wheel is 120 pixels; each notch zooms by a tenth
        let notches = (f64::from(delta) / 120.0).clamp(-4.0, 4.0);
        Pointer::zoom_by(&mut state.ctl.shell, 1.1_f64.powf(notches));
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_thumb_picked(move |page| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(page) = usize::try_from(page) {
            state.ctl.shell.go_page(page);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_thumbs_scrolled(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        thumbnails(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_prop_clicked(move |line| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return false;
        };
        prop_clicked(&window, &mut state, line)
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_prop_double(move |line| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        prop_double(&window, &mut state, line);
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_prop_chosen(move |at| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let chosen = state.choice.take().and_then(|(prop, choices)| {
            let choice = choices.into_iter().nth(usize::try_from(at).ok()?)?;
            Some((prop, choice.value))
        });
        if let Some(chosen) = chosen {
            panelstate::apply(&mut state.ctl.shell, vec![chosen]);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_prop_finished(move |commit| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        finish_prop_edit(&window, &mut state, !commit);
    });

    let form_event = |window: &MainWindow| {
        let (state, weak) = (Rc::clone(state), window.as_weak());
        move |event: &dyn Fn(&Form) -> Option<FormEvent>| {
            let (Some(window), Ok(mut state)) = (weak.upgrade(), state.try_borrow_mut()) else {
                return;
            };
            let event = state.form.as_ref().and_then(event);
            if let Some(event) = event {
                state.form_remake = event.remakes();
                dialogform::handle(&mut state.ctl, event);
            }
            sync(&window, &mut state);
        }
    };
    let field_of = |form: &Form, index: i32| {
        usize::try_from(index)
            .ok()
            .and_then(|index| form.field_at(index))
            .map(|field| field.id)
    };
    let on_form = form_event(window);
    window.on_form_text(move |index, text| {
        on_form(&|form| Some(FormEvent::Text(field_of(form, index)?, text.to_string())));
    });
    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_form_stepped(move |index, delta, current| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return current;
        };
        let stepped = state.form.as_ref().and_then(|form| {
            let field = form.field_at(usize::try_from(index).ok()?)?;
            Some((field.id, field.spin?.stepped(current.as_str(), delta)))
        });
        let Some((id, text)) = stepped else {
            return current;
        };
        state.form_remake = FormEvent::Text(id, text.clone()).remakes();
        dialogform::handle(&mut state.ctl, FormEvent::Text(id, text.clone()));
        sync(&window, &mut state);
        text.into()
    });
    let on_form = form_event(window);
    window.on_form_selected(move |index, at| {
        let at = usize::try_from(at).ok();
        on_form(&|form| Some(FormEvent::Select(field_of(form, index)?, at?)));
    });
    let on_form = form_event(window);
    window.on_form_toggled(move |index, on| {
        on_form(&|form| Some(FormEvent::Check(field_of(form, index)?, on)));
    });
    let on_form = form_event(window);
    window.on_form_color(move |index, color| {
        let rgb = [color.red(), color.green(), color.blue()];
        on_form(&|form| Some(FormEvent::Color(field_of(form, index)?, rgb)));
    });
    let on_form = form_event(window);
    window.on_form_pressed(move |index| {
        on_form(&|form| Some(FormEvent::Press(field_of(form, index)?)));
    });
    let on_form = form_event(window);
    window.on_form_dragged(move |index, dx, dy| {
        on_form(&|form| Some(FormEvent::Drag(field_of(form, index)?, dx, dy)));
    });
    let on_form = form_event(window);
    window.on_form_accepted(move || {
        on_form(&|form| form.ok_enabled.then_some(FormEvent::Ok));
    });
    let on_form = form_event(window);
    window.on_form_cancelled(move || {
        on_form(&|_| Some(FormEvent::Cancel));
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_unsaved_answered(move |answer| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Some(Dialog::Unsaved(target)) = state.ctl.dialog.take() {
            let answer = match answer {
                UnsavedAnswer::Save => Answer::Save,
                UnsavedAnswer::Discard => Answer::Discard,
                UnsavedAnswer::Cancel => Answer::Cancel,
            };
            state.ctl.answer_unsaved(target, answer);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_key(move |text, ctrl, shift, alt, typing| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return false;
        };
        if text == "\u{1b}" && state.props.editing.is_some() {
            finish_prop_edit(&window, &mut state, true);
            return true;
        }
        if alt
            && !ctrl
            && let Some(menu) = text
                .chars()
                .next()
                .filter(|_| text.chars().count() == 1)
                .and_then(slintmenu::menu_for_mnemonic)
        {
            window.set_menu_request(i32::try_from(menu).unwrap_or(-1));
            return true;
        }
        if let Some(step) = arrow(&text)
            && !ctrl
            && !alt
        {
            // the arrow keys nudge the selection; with nothing selected they scroll the page
            let nudged = PageFrame::of(&mut state.ctl.shell).is_some_and(|frame| {
                let moves = !frame.selection.is_empty() && frame.facts.editable && !typing;
                Pointer::nudge(&mut state.ctl.shell, &frame, step, shift, typing);
                moves
            });
            if nudged {
                sync(&window, &mut state);
            }
            return nudged;
        }
        let Some(press) = keymap::pressed(&text, ctrl, shift, alt) else {
            return false;
        };
        let handled = keymap::actions_for(press).into_iter().find(|action| {
            // a text box keeps the clipboard keys and the selection keys for itself
            let clipboard = matches!(action, Action::Cut | Action::Copy | Action::Paste);
            !(typing && clipboard) && state.ctl.shortcut_wanted(*action, typing)
        });
        let Some(action) = handled else {
            return false;
        };
        state.ctl.perform(action);
        sync(&window, &mut state);
        true
    });

    let weak = window.as_weak();
    window.on_minimize(move || {
        if let Some(window) = weak.upgrade() {
            window.window().set_minimized(true);
        }
    });
    let (state_c, weak2) = (Rc::clone(state), window.as_weak());
    window.on_continuous_toggled(move || {
        let (Some(window), Ok(mut state)) = (weak2.upgrade(), state_c.try_borrow_mut()) else {
            return;
        };
        state.ctl.perform(Action::ContinuousScrolling);
        sync(&window, &mut state);
    });
    let weak = window.as_weak();
    window.on_system_menu(move || {
        if let Some(window) = weak.upgrade() {
            crate::appicon::show_system_menu(window.window());
        }
    });
    let weak = window.as_weak();
    window.on_toggle_maximize(move || {
        if let Some(window) = weak.upgrade() {
            let now = !window.window().is_maximized();
            window.window().set_maximized(now);
        }
    });
    let weak = window.as_weak();
    window.on_close_window(move || {
        if let Some(window) = weak.upgrade() {
            // the same road as the system's close: unsaved documents are asked about
            window
                .window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        }
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.window().on_close_requested(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return CloseRequestResponse::HideWindow;
        };
        keep_window(&window, &mut state);
        let stay = state.ctl.close_requested();
        sync(&window, &mut state);
        if stay {
            CloseRequestResponse::KeepWindowShown
        } else {
            CloseRequestResponse::HideWindow
        }
    });
}

/// The direction an arrow key's text is, as -1, 0 or 1 on each axis.
/// The three boxes beside the search field.
fn find_options(window: &MainWindow) -> FindOptions {
    FindOptions {
        regex: window.get_find_regex(),
        match_case: window.get_find_case(),
        whole_word: window.get_find_word(),
    }
}

fn arrow(text: &str) -> Option<(f64, f64)> {
    match text {
        "\u{F702}" => Some((-1.0, 0.0)),
        "\u{F703}" => Some((1.0, 0.0)),
        "\u{F700}" => Some((0.0, -1.0)),
        "\u{F701}" => Some((0.0, 1.0)),
        _ => None,
    }
}

/// What the pointer did on the page. Gives whether the commands it carried out may have
/// changed anything beyond the marks over the page (then the whole window is written again),
/// and whether the right-click menu is to open.
fn pointer_event(
    state: &mut State,
    page: Option<usize>,
    event: PageEvent,
    at: Point,
    modifiers: Modifiers,
) -> (bool, bool) {
    let State {
        ctl,
        pointer,
        cursor,
        seen_page,
        pointer_page,
        coord,
        ..
    } = state;
    let shell = &mut ctl.shell;
    // a page that is not the current one only takes the pointer when nothing is going on: a
    // click on it makes it the current one, and the click goes on there
    if let (Some(page), Some(current)) = (page, shell.current().map(|open| open.page))
        && page != current
    {
        let starts = matches!(
            event,
            PageEvent::Press | PageEvent::Secondary | PageEvent::Double
        );
        if !starts || pointer.gesture != Gesture::Idle {
            if pointer.gesture == Gesture::Idle {
                pointer.leave();
                *cursor = None;
            }
            return (false, false);
        }
        shell.go_page(page);
        pointer.cancel();
        pointer.leave();
        *seen_page = Some(page);
        *pointer_page = shell
            .current()
            .map(|open| (open.document.id().0, open.page));
    }
    let Some(frame) = PageFrame::of(shell) else {
        return (false, false);
    };
    let editable = frame.facts.editable;
    let selecting = frame.tool == Tool::Select;
    if !editable {
        pointer.cancel();
    }
    match event {
        PageEvent::Leave => {
            pointer.leave();
            coord.clear();
            (false, false)
        }
        PageEvent::Hover => {
            *coord = view::to_page(frame.view, at)
                .map_or_else(String::new, |(x, y)| format!("x: {x:.1}   y: {y:.1} pt"));
            let shape = if pointer.gesture == Gesture::Idle {
                let active = pointer.hover_wanted(&frame);
                pointer.hover_at(&frame, at, active)
            } else {
                pointer.drag_to(at)
            };
            *cursor = match (editable, selecting) {
                (false, _) => None,
                (true, false) => Some(Cursor::Crosshair),
                (true, true) => shape,
            };
            (false, false)
        }
        PageEvent::Press if editable => {
            if selecting {
                pointer.press(shell, &frame, at, modifiers);
            } else {
                pointer.draw_start(&frame, at);
            }
            (true, false)
        }
        PageEvent::Release if editable => {
            if selecting {
                pointer.release(shell, &frame, modifiers);
            } else {
                let drawn = matches!(pointer.gesture, Gesture::Draw { to: Some(_), .. });
                pointer.release(shell, &frame, Modifiers::default());
                if !drawn {
                    Pointer::tool_click(shell, &frame, at);
                }
            }
            (true, false)
        }
        PageEvent::Secondary if editable && selecting => {
            Pointer::secondary_click(shell, &frame, at);
            (true, true)
        }
        PageEvent::Double if editable && selecting => {
            Pointer::double_click(shell, &frame);
            (true, false)
        }
        _ => (false, false),
    }
}

/// Write the window's size down, for the next run.
fn keep_window(window: &MainWindow, state: &mut State) {
    let size = window
        .window()
        .size()
        .to_logical(window.window().scale_factor());
    state
        .ctl
        .keep_window((size.width, size.height), window.window().is_maximized());
}

/// What the commands asked of the window itself.
fn carry_out(window: &MainWindow, state: &mut State) {
    for effect in state.ctl.take_effects() {
        match effect {
            Effect::Fit(fit) => state.fit = Some(fit),
            Effect::CancelPointer => state.pointer.cancel(),
            Effect::ToggleFullScreen => {
                let full = window.window().is_fullscreen();
                window.window().set_fullscreen(!full);
            }
            Effect::CloseWindow => {
                let _ = window.hide();
            }
            Effect::ThemeChanged => {
                state.icons.clear();
                state.menu_sig = None;
            }
        }
    }
}

/// Write the whole window again from what the controller says now.
fn sync(window: &MainWindow, state: &mut State) {
    carry_out(window, state);
    state.ctl.open_wanted_dialogs();
    dialogs(window, state);
    if let Some(title) = state.ctl.new_title() {
        // the drawn title bar names the program already
        let rest = title
            .strip_prefix(WINDOW_TITLE)
            .unwrap_or(&title)
            .trim_start();
        window.set_caption_rest(rest.into());
        window.set_window_title(title.into());
    }
    colors(window, state);
    menu_bar(window, state);
    tab_strip(window, state);
    toolbars(window, state);
    // the zoom fits the room left once the tabs, bars and panels have their say
    panels_shown(window, state);
    fit_page(window, state);
    status_bar(window, state);
    page(window, state);
    overlay(window, state);
    side_panels(window, state);
    carry_out(window, state);
}

/// A Fit command waits for the size of the page area, which is in the window.
fn fit_page(window: &MainWindow, state: &mut State) {
    // a document shows its whole page when first shown, as in the Python version (also
    // the ones opened together behind it); before the page area has a size this waits for
    // the first layout
    if window.get_area_width() > 0.0
        && let Some(open) = state.ctl.shell.current_mut()
        && !std::mem::replace(&mut open.fitted, true)
        && state.fit.is_none()
    {
        state.fit = Some(Fit::OPENING);
    }
    let Some(fit) = state.fit.take() else { return };
    let Some(facts) = state.ctl.shell.facts() else {
        return;
    };
    let room = (
        f64::from(window.get_area_width()) - 2.0 * PAGE_MARGIN - SCROLL_BAR,
        f64::from(window.get_area_height()) - 2.0 * PAGE_MARGIN,
    );
    if let Some(zoom) = view::zoom_fitting(facts.size, room, fit == Fit::Width) {
        state.ctl.shell.set_zoom(zoom);
        state.ctl.fitted = Some((fit, state.ctl.shell.zoom()));
    }
}

/// The question or message that is waiting, if any. Windows this interface has no form for yet
/// say so and are dropped, so that no command leaves the window waiting for nothing.
fn dialogs(window: &MainWindow, state: &mut State) {
    window.set_unsaved_open(false);
    if write_form(window, state) {
        return;
    }
    match &state.ctl.dialog {
        None => {}
        Some(Dialog::Unsaved(target)) => {
            window.set_unsaved_text(state.ctl.unsaved_question(*target).into());
            window.set_unsaved_open(true);
        }
        Some(_) => {
            state.ctl.dialog = None;
            state
                .ctl
                .shell
                .say("This window is not in the Slint interface yet.");
        }
    }
}

/// Write the form of the window that is waiting, if it is a form. `false` when it is not.
fn write_form(window: &MainWindow, state: &mut State) -> bool {
    let State {
        ctl,
        previews,
        form,
        form_rows,
        form_side,
        form_remake,
        ..
    } = state;
    let Some(now) = dialogform::form_of(ctl, previews) else {
        window.set_form_open(false);
        if form.take().is_some() {
            window.invoke_focus_keys();
        }
        return false;
    };
    // the boxes are written in place unless they are to be made again, or the form is another
    // one (other fields, other kinds)
    let remake = std::mem::take(form_remake);
    let same_shape = |old: &[dialogform::Field], new: &[dialogform::Field]| {
        old.len() == new.len()
            && old
                .iter()
                .zip(new)
                .all(|(a, b)| a.id == b.id && a.kind == b.kind)
    };
    let old = form.as_ref().filter(|_| !remake);
    write_rows(
        form_rows,
        old.map(|old| old.fields.as_slice()),
        &now.fields,
        &same_shape,
    );
    write_rows(
        form_side,
        old.map(|old| old.side.as_slice()),
        &now.side,
        &same_shape,
    );
    window.set_form_title(now.title.clone().into());
    window.set_form_ok(now.ok.clone().into());
    window.set_form_ok_enabled(now.ok_enabled);
    window.set_form_close(now.close);
    window.set_form_cancel(dialogform::cancel_text(ctl).into());
    window.set_form_width(now.width);
    let (fields_max, side_max) = now.column_widths();
    window.set_form_fields_max(fields_max);
    window.set_form_side_max(side_max);
    window.set_form_has_focus_field(now.fields.iter().any(|field| field.focus));
    window.set_form_open(true);
    *form = Some(now);
    true
}

/// Write the rows of one column of a form: only the ones that changed when the fields are the
/// same ones as before, all of them otherwise.
fn write_rows(
    model: &VecModel<FormField>,
    old: Option<&[dialogform::Field]>,
    new: &[dialogform::Field],
    same_shape: &dyn Fn(&[dialogform::Field], &[dialogform::Field]) -> bool,
) {
    match old.filter(|old| same_shape(old, new)) {
        Some(old) => {
            for (index, field) in new.iter().enumerate() {
                if old.get(index) != Some(field) {
                    model.set_row_data(index, form_field(field));
                }
            }
        }
        None => model.set_vec(new.iter().map(form_field).collect::<Vec<_>>()),
    }
}

fn form_field(field: &dialogform::Field) -> FormField {
    let picture = field
        .picture
        .as_ref()
        .and_then(|picture| picture.raster.as_ref());
    let image = picture
        .map(|raster| {
            Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                &raster.rgb,
                u32::try_from(raster.width).unwrap_or(1),
                u32::try_from(raster.height).unwrap_or(1),
            ))
        })
        .unwrap_or_default();
    let options: Vec<SharedString> = field.options.iter().map(SharedString::from).collect();
    FormField {
        kind: match field.kind {
            FormKind::Note => FieldKind::Note,
            FormKind::Error => FieldKind::Error,
            FormKind::Group => FieldKind::Group,
            FormKind::Rule => FieldKind::Rule,
            FormKind::Text => FieldKind::Text,
            FormKind::Password => FieldKind::Password,
            FormKind::Multiline => FieldKind::Multiline,
            FormKind::Choice => FieldKind::Choice,
            FormKind::Radio => FieldKind::Radio,
            FormKind::Check => FieldKind::Check,
            FormKind::Color => FieldKind::Color,
            FormKind::Button => FieldKind::Button,
            FormKind::Picture => FieldKind::Picture,
            FormKind::Steps => FieldKind::Steps,
            FormKind::Progress => FieldKind::Progress,
            FormKind::Pair => FieldKind::Pair,
        },
        label: field.label.clone().into(),
        text: field.text.clone().into(),
        hint: field.hint.clone().into(),
        suffix: field.suffix.clone().into(),
        options: ModelRc::new(VecModel::from(options)),
        selected: i32::try_from(field.selected).unwrap_or(-1),
        checked: field.checked,
        color: slint::Color::from_rgb_u8(field.color[0], field.color[1], field.color[2]),
        enabled: field.enabled,
        focus: field.focus,
        narrow: field.narrow,
        spin: field.spin.is_some(),
        beside: field.beside,
        has_pick: field.pick.is_some(),
        picked: field.pick == Some(true),
        image,
        missing: field.kind == FormKind::Picture && picture.is_none(),
        flags: ModelRc::new(VecModel::from(field.flags.clone())),
        drag: field.drag,
        info: field.info,
        marks: ModelRc::new(VecModel::from(
            field
                .marks
                .iter()
                .map(|mark| FieldMark {
                    x: mark.at.0,
                    y: mark.at.1,
                    text: mark.text.clone().into(),
                })
                .collect::<Vec<_>>(),
        )),
        frame: match field.frame {
            dialogform::Frame::None => FieldFrame::None,
            dialogform::Frame::Top => FieldFrame::Top,
            dialogform::Frame::Middle => FieldFrame::Middle,
            dialogform::Frame::Bottom => FieldFrame::Bottom,
            dialogform::Frame::Whole => FieldFrame::Whole,
        },
        fraction: field.fraction,
    }
}

fn color(rgb: Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(rgb.r, rgb.g, rgb.b)
}

/// The colours of the look.
fn colors(window: &MainWindow, state: &State) {
    let (palette, kind): (Palette, _) = (state.ctl.theme.colors, state.ctl.theme.kind);
    let colors = window.global::<Colors>();
    colors.set_dark(kind == pdftouch_ui::theme::ThemeKind::Dark);
    colors.set_window(color(palette.window));
    colors.set_page_area(color(palette.page_area));
    colors.set_menu(color(palette.menu));
    colors.set_input(color(palette.input));
    colors.set_separator(color(palette.separator));
    colors.set_bar_line(color(palette.bar_line));
    colors.set_button(color(palette.button));
    colors.set_button_edge(color(palette.button_edge));
    colors.set_selected(color(palette.selected));
    colors.set_hover(color(palette.hover));
    colors.set_hover_edge(color(palette.hover_edge));
    colors.set_pressed(color(palette.pressed));
    colors.set_text(color(palette.text));
    colors.set_text_weak(color(palette.text_weak));
    colors.set_text_disabled(color(palette.text_disabled));
    colors.set_accent(color(palette.accent));
    colors.set_error(color(palette.error));
    let scheme = if kind == pdftouch_ui::theme::ThemeKind::Dark {
        slint::language::ColorScheme::Dark
    } else {
        slint::language::ColorScheme::Light
    };
    window.global::<ui::Palette>().set_color_scheme(scheme);
}

/// A command's icon at a size, made for the colours of the look and kept.
fn icon(state: &mut State, action: Action, size: IconSize) -> Image {
    let lift = state.ctl.theme.colors.icon_lift;
    state
        .icons
        .entry((action, size))
        .or_insert_with(|| {
            let pixels = icons::load(action.icon()?, size)?.lifted(lift);
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                &pixels.rgba,
                u32::try_from(pixels.width).ok()?,
                u32::try_from(pixels.height).ok()?,
            );
            Some(Image::from_rgba8(buffer))
        })
        .clone()
        .unwrap_or_default()
}

/// The text of a menu line: the name, a tick for a switch that is on, the keys after a tab
/// (which Windows sets in a column of its own).
/// A name for a native menu line: Windows reads `&` there as the mark of a hot key, so a real one
/// is doubled.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

fn menu_title(state: &State, action: Action) -> String {
    let mut title = match state.ctl.checked(action) {
        Some(true) => format!("✔ {}", menu_text(&action.label())),
        Some(false) => format!("    {}", menu_text(&action.label())),
        None => menu_text(&action.label()),
    };
    if let Some(chord) = action.shortcuts().first() {
        title.push('\t');
        title.push_str(&chord.label());
    }
    title
}

fn list_item(title: impl Into<SharedString>, enabled: bool) -> ListItem {
    ListItem {
        title: title.into(),
        enabled,
    }
}

/// The lines of the menu bar: every slot, the recent files and the open documents.
fn menu_bar(window: &MainWindow, state: &mut State) {
    let slots = state.slots.clone();
    let titles: Vec<(String, bool)> = slots
        .iter()
        .map(|action| (menu_title(state, *action), state.ctl.enabled(*action)))
        .collect();
    let recent = state.ctl.shell.recent();
    let mut signature = titles.clone();
    signature.extend(recent.iter().map(|path| (path.display().to_string(), true)));
    signature.extend(
        state
            .ctl
            .shell
            .labels()
            .into_iter()
            .map(|label| (label, true)),
    );
    // the Window menu ticks the current document
    signature.push((format!("{:?}", state.ctl.shell.current_index()), true));
    if state.menu_sig.as_ref() == Some(&signature) {
        return;
    }
    state.menu_sig = Some(signature);
    let items: Vec<MenuSlot> = slots
        .into_iter()
        .zip(titles)
        .map(|(action, (title, enabled))| MenuSlot {
            title: title.into(),
            enabled,
            icon: icon(state, action, IconSize::Menu),
        })
        .collect();
    window.set_items(ModelRc::new(VecModel::from(items)));
    window.set_menu_titles(ModelRc::new(VecModel::from(
        pdftouch_ui::menu::Menu::ALL
            .into_iter()
            .map(|menu| {
                let [before, mark, after] = crate::slintmenu::title_parts(menu);
                MenuTitle {
                    before: before.into(),
                    mark: mark.into(),
                    after: after.into(),
                }
            })
            .collect::<Vec<_>>(),
    )));

    let recent: Vec<ListItem> = if recent.is_empty() {
        vec![list_item("(empty)", false)]
    } else {
        recent
            .iter()
            .enumerate()
            .map(|(slot, path)| {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                list_item(menu_text(&format!("{} {name}", slot + 1)), true)
            })
            .collect()
    };
    window.set_recent(ModelRc::new(VecModel::from(recent)));

    let current = state.ctl.shell.current_index();
    let documents: Vec<ListItem> = if state.ctl.shell.docs().is_empty() {
        vec![list_item("(no document)", false)]
    } else {
        state
            .ctl
            .shell
            .labels()
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let mark = if current == Some(index) {
                    "✔ "
                } else {
                    "    "
                };
                list_item(menu_text(&format!("{mark}{} {name}", index + 1)), true)
            })
            .collect()
    };
    window.set_documents(ModelRc::new(VecModel::from(documents)));
}

/// The strip of open documents: a row of tabs or a list, as Settings says.
fn tab_strip(window: &MainWindow, state: &mut State) {
    let current = state.ctl.shell.current_index();
    let pdf_icon = icon(state, Action::ImportPages, IconSize::Menu);
    let picture_icon = icon(state, Action::AddImageFile, IconSize::Menu);
    let tabs: Vec<TabItem> = state
        .ctl
        .shell
        .docs()
        .iter()
        .enumerate()
        .map(|(index, open)| {
            let name = open.name();
            let tip = match open.document.path() {
                Some(path) => path.display().to_string(),
                None => name.clone(),
            };
            TabItem {
                tip: tip.into(),
                title: if open.document.dirty() {
                    format!("● {name}")
                } else {
                    name
                }
                .into(),
                current: current == Some(index),
                icon: if open.image.is_some() {
                    picture_icon.clone()
                } else {
                    pdf_icon.clone()
                },
            }
        })
        .collect();
    let room = window
        .window()
        .size()
        .to_logical(window.window().scale_factor())
        .width;
    let width = tabs::tab_width(room, tabs.len());
    window.set_tab_width(width);
    window.set_tabs_vertical(state.ctl.tabs_layout == tabs::TabsLayout::Vertical);
    window.set_tabs(ModelRc::new(VecModel::from(tabs)));
}

/// One row of the toolbar from its entries.
fn tool_row(state: &mut State, entries: &[Entry]) -> (Vec<ToolItem>, Vec<Action>) {
    let (mut items, mut actions) = (Vec::new(), Vec::new());
    for entry in entries {
        match entry {
            Entry::Separator => {
                items.push(ToolItem {
                    kind: ToolKind::Separator,
                    ..ToolItem::default()
                });
                actions.push(Action::About);
            }
            Entry::Submenu(_) => {}
            Entry::Command(action) => {
                let action = *action;
                let icon = icon(state, action, IconSize::Tool);
                let has_icon = action.icon().is_some() && icon.size().width > 0;
                // the mode button names the mode a click goes to (the user's choice; Python
                // names the current one): "View" in green, "Edit" in amber, bold text
                let mode = (action == Action::EditMode).then(|| match state.ctl.shell.mode() {
                    Mode::View => Mode::Edit,
                    Mode::Edit => Mode::View,
                });
                let (tint, tint_text) = match mode {
                    Some(Mode::View) => (
                        slint::Color::from_rgb_u8(0x2e, 0x9e, 0x4f),
                        slint::Color::from_rgb_u8(255, 255, 255),
                    ),
                    Some(Mode::Edit) => (
                        slint::Color::from_rgb_u8(0xf5, 0xa3, 0x00),
                        slint::Color::from_rgb_u8(0, 0, 0),
                    ),
                    None => (slint::Color::default(), slint::Color::default()),
                };
                items.push(ToolItem {
                    kind: ToolKind::Button,
                    label: match mode {
                        Some(Mode::View) => "View".into(),
                        Some(Mode::Edit) => "Edit".into(),
                        None if has_icon => SharedString::default(),
                        None => action.short_label().into(),
                    },
                    tint,
                    tint_text,
                    tip: action.hover_tip().into(),
                    enabled: state.ctl.enabled(action),
                    on: state.ctl.tool_on(action)
                        || (action == Action::EditMode && state.ctl.shell.mode() == Mode::Edit),
                    icon,
                    menu: action == Action::Open,
                });
                actions.push(action);
            }
        }
    }
    (items, actions)
}

/// The toolbar rows and the search box.
fn toolbars(window: &MainWindow, state: &mut State) {
    let edit = state.ctl.shell.mode() == Mode::Edit;
    let (top, top_actions) = tool_row(state, if edit { STANDARD_BAR } else { VIEW_BAR });
    let (bottom, bottom_actions) = if edit {
        tool_row(state, EDIT_BAR)
    } else {
        (Vec::new(), Vec::new())
    };
    state.tools = [top_actions, bottom_actions];
    window.set_tools_top(ModelRc::new(VecModel::from(top)));
    window.set_tools_edit(ModelRc::new(VecModel::from(bottom)));
    window.set_show_edit_tools(edit);
    window.set_filter_icon(icon(state, Action::MakeAllSelectable, IconSize::Tool));
    window.set_filter_menu(
        pdftouch_ui::menu::Menu::ALL
            .iter()
            .position(|menu| *menu == pdftouch_ui::menu::Menu::Filter)
            .and_then(|menu| i32::try_from(menu).ok())
            .unwrap_or(-1),
    );
    // Python tints the toolbars: pale green for reading, pale amber for editing (light look only)
    window.set_bar_tint(
        if state.ctl.theme.kind == pdftouch_ui::theme::ThemeKind::Dark {
            slint::Color::default()
        } else if edit {
            slint::Color::from_rgb_u8(0xff, 0xf1, 0xcf)
        } else {
            slint::Color::from_rgb_u8(0xe4, 0xf6, 0xe4)
        },
    );

    window.set_has_document(state.ctl.shell.current().is_some());
    // Python's find bar draws the page arrows (`resultset_previous/next`) on these
    let steps: Vec<ToolItem> = [
        (Action::FindPrevious, Action::PreviousPage),
        (Action::FindNext, Action::NextPage),
    ]
    .into_iter()
    .map(|(action, look)| ToolItem {
        kind: ToolKind::Button,
        tip: action.hover_tip().into(),
        enabled: state.ctl.enabled(action),
        icon: icon(state, look, IconSize::Menu),
        ..ToolItem::default()
    })
    .collect();
    window.set_find_steps(ModelRc::new(VecModel::from(steps)));
    // Python's find bar: "3 of 12", or a red "No matches"
    let progress = state.ctl.shell.find_progress();
    window.set_find_missed(matches!(progress, Some((_, 0))));
    window.set_find_progress(
        match progress {
            None => String::new(),
            Some((_, 0)) => "No matches".to_owned(),
            Some((at, total)) => format!("{at} of {total}"),
        }
        .into(),
    );
    if std::mem::take(&mut state.ctl.focus_find) {
        let seed = state.ctl.find_seed.take();
        if let Some(seed) = seed.filter(|_| !window.get_find_bar_shown()) {
            window.set_find_text(seed.as_str().into());
            state.ctl.find_text = seed;
            state.ctl.find_options = find_options(window);
            state.ctl.submit_find(false);
        }
        window.invoke_focus_find();
    }
}

/// The status bar: what was last said, the page box, the zoom.
fn status_bar(window: &MainWindow, state: &mut State) {
    window.set_status(state.ctl.shell.status().into());
    let count = state.ctl.shell.page_count();
    if std::mem::take(&mut state.ctl.focus_page_box) {
        window.invoke_focus_page();
    }
    // the box shows the page we are on, except while it is being typed in
    if !window.get_typing() {
        state.ctl.sync_page_box();
        window.set_page_box(state.ctl.page_box.clone().into());
    }
    window.set_page_count(format!("/ {count}").into());
    let steps: Vec<ToolItem> = [
        Action::FirstPage,
        Action::PreviousPage,
        Action::NextPage,
        Action::LastPage,
    ]
    .into_iter()
    .map(|action| ToolItem {
        kind: ToolKind::Button,
        label: action.arrow().into(),
        tip: action.hover_tip().into(),
        enabled: state.ctl.enabled(action),
        icon: icon(state, action, IconSize::Menu),
        ..ToolItem::default()
    })
    .collect();
    window.set_page_steps(ModelRc::new(VecModel::from(steps)));
    // the zoom box too, except while it is being typed in
    if !window.get_typing() {
        window.set_zoom_box(state.ctl.zoom_label().into());
    }
    window.set_continuous(state.ctl.checked(Action::ContinuousScrolling) == Some(true));
    let percents: Vec<SharedString> = ZOOM_STEPS
        .iter()
        .map(|percent| SharedString::from(format!("{percent}%")))
        .collect();
    window.set_zoom_steps(ModelRc::new(VecModel::from(percents)));
    let fits: Vec<ToolItem> = Fit::ALL
        .into_iter()
        .map(|fit| ToolItem {
            label: fit.label().into(),
            ..ToolItem::default()
        })
        .collect();
    window.set_zoom_fits(ModelRc::new(VecModel::from(fits)));
}

/// The pages: where each lies in the strip, and the pictures of those near the view. A picture
/// is drawn again only when what it was drawn from changed (the fourth invariant's key).
fn page(window: &MainWindow, state: &mut State) {
    let welcome = format!(
        "{WINDOW_TITLE}\nPDF object editor.\n\nNo document is open. File > Open (Ctrl+O), or \
         File > New (Ctrl+N).{}",
        library_error().map_or_else(String::new, |trouble| format!("\n\n{trouble}"))
    );
    window.set_welcome(welcome.into());
    let Some(facts) = state.ctl.shell.facts() else {
        window.set_strip_width(0.0);
        window.set_strip_height(0.0);
        window.set_page_error(SharedString::default());
        state.rows.set_vec(Vec::new());
        state.row_sigs.clear();
        state.images.clear();
        state.sizes = None;
        state.laid = None;
        state.seen_page = None;
        state.pointer.cancel();
        state.pointer.leave();
        return;
    };
    let Some((doc, epoch, count)) = state.ctl.shell.current().map(|open| {
        (
            open.document.id().0,
            open.document.epoch(),
            open.document.page_count(),
        )
    }) else {
        return;
    };
    let current = facts.index;
    // another document or page: what the pointer was doing does not carry over
    if state.pointer_page != Some((doc, current)) {
        state.pointer_page = Some((doc, current));
        state.pointer.cancel();
        state.pointer.leave();
    }
    let zoom = state.ctl.shell.zoom();
    let scale = window.window().scale_factor();
    window.set_page_error(
        facts
            .error
            .as_ref()
            .map_or_else(String::new, |trouble| {
                format!("This page cannot be shown ({trouble}).")
            })
            .into(),
    );

    // the pages' sizes: read once per document state, the current page's own size being exact
    let sizes_key = (doc, epoch, count);
    if state.sizes.as_ref().map(|(key, _)| *key) != Some(sizes_key) {
        let sizes = state.ctl.shell.page_sizes();
        state.sizes = Some((sizes_key, sizes));
    }
    let continuous = state.ctl.continuous;
    let (first, end) = if continuous {
        (0, count)
    } else {
        (current, current + 1)
    };
    let dims: Vec<(f64, f64)> = (first..end)
        .map(|page| {
            let points = state
                .sizes
                .as_ref()
                .filter(|_| page != current)
                .and_then(|(_, sizes)| sizes.get(page).copied())
                .unwrap_or(facts.size);
            ((points.0 * zoom).ceil(), (points.1 * zoom).ceil())
        })
        .collect();
    let heights: Vec<f64> = dims.iter().map(|dim| dim.1).collect();
    let strip = Strip::new(&heights, PAGE_GAP);
    let widest = dims.iter().fold(0.0_f64, |most, dim| most.max(dim.0));
    let strip_height = strip.total() + 2.0 * PAGE_MARGIN;
    window.set_strip_width((widest + 2.0 * PAGE_MARGIN) as f32);
    window.set_strip_height(strip_height as f32);

    // where the view is: kept across a zoom, sent to the current page when a command went there
    let view = f64::from(window.get_area_height()).max(1.0);
    let mut scroll = f64::from(window.get_scroll_y());
    let shape = (doc, epoch, count, continuous);
    let to_current = || strip.top(current - first).unwrap_or(0.0);
    let goto = match &state.laid {
        Some(old) if old.shape == shape && old.zoom != zoom.to_bits() => old
            .strip
            .place(scroll - PAGE_MARGIN)
            .map(|place| strip.scroll_for(place, view) + PAGE_MARGIN),
        Some(old) if old.shape == shape && state.seen_page == Some(current) => None,
        _ => Some(to_current()),
    };
    if let Some(goto) = goto {
        scroll = goto.clamp(0.0, (strip_height - view).max(0.0));
        window.invoke_scroll_to(scroll as f32);
    }
    state.seen_page = Some(current);

    // pictures: drawn for the pages in view, kept for those near it, let go of the rest
    let place = scroll - PAGE_MARGIN;
    let keep = strip.keep(place, view);
    let in_view: Vec<usize> = strip
        .visible(place, view)
        .iter()
        .map(|seen| first + seen.page)
        .collect();
    let wanted = |state: &State, page: usize| -> Option<PageKey> {
        state.ctl.shell.current().map(|open| {
            (
                doc,
                open.document.page_version(page),
                page,
                zoom.to_bits(),
                scale.to_bits(),
            )
        })
    };
    for &page in &in_view {
        let Some(key) = wanted(state, page) else {
            continue;
        };
        if state.images.get(&page).map(|(drawn, _)| *drawn) == Some(key) {
            continue;
        }
        if let Some(bitmap) = state
            .ctl
            .shell
            .render_page(page, zoom * f64::from(scale), true)
        {
            let raster = Raster::of(&bitmap);
            let buffer = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                &raster.rgb,
                u32::try_from(raster.width).unwrap_or(1),
                u32::try_from(raster.height).unwrap_or(1),
            );
            state.images.insert(page, (key, Image::from_rgb8(buffer)));
        }
    }
    let kept = first + keep.start..first + keep.end;
    let stale: Vec<usize> = state
        .images
        .iter()
        .filter(|(page, (drawn, _))| !kept.contains(page) || wanted(state, **page) != Some(*drawn))
        .map(|(page, _)| *page)
        .collect();
    for page in stale {
        state.images.remove(&page);
    }

    // the rows: only the ones that changed are written, so that a row the pointer holds stays
    let mut rows = Vec::new();
    let mut sigs = Vec::new();
    for index in keep {
        let (Some(top), Some(&(width, height))) = (strip.top(index), dims.get(index)) else {
            continue;
        };
        let page = first + index;
        let drawn = state.images.get(&page);
        let y = PAGE_MARGIN + top;
        sigs.push((
            page,
            [y.to_bits(), width.to_bits(), height.to_bits()],
            page == current,
            drawn.map(|(key, _)| *key),
        ));
        rows.push(PageSlot {
            page: i32::try_from(page).unwrap_or(i32::MAX),
            y: y as f32,
            w: width as f32,
            h: height as f32,
            image: drawn.map(|(_, image)| image.clone()).unwrap_or_default(),
            current: page == current,
        });
    }
    let same_pages = state.row_sigs.len() == sigs.len()
        && state
            .row_sigs
            .iter()
            .zip(&sigs)
            .all(|(old, new)| old.0 == new.0);
    if same_pages {
        for (index, row) in rows.into_iter().enumerate() {
            if state.row_sigs.get(index) != sigs.get(index) {
                state.rows.set_row_data(index, row);
            }
        }
    } else {
        state.rows.set_vec(rows);
    }
    state.row_sigs = sigs;
    state.laid = Some(Laid {
        shape,
        zoom: zoom.to_bits(),
        first,
        strip,
    });
}

/// The thumbnails on the right and the property list on the left, while a document is open.
fn side_panels(window: &MainWindow, state: &mut State) {
    thumbnails(window, state);
    properties(window, state);
}

/// Which side panels take room from the page.
fn panels_shown(window: &MainWindow, state: &State) {
    let open = state.ctl.shell.current().is_some();
    window.set_thumbs_shown(open && state.ctl.show_thumbs);
    window.set_props_shown(open && state.ctl.show_props && state.ctl.shell.mode() == Mode::Edit);
}

/// The cells of the thumbnail strip in or near view, drawn if they are not yet; the strip
/// scrolls to the current page when that changed.
fn thumbnails(window: &MainWindow, state: &mut State) {
    let begun = if state.ctl.show_thumbs {
        state.thumbs.begin(&state.ctl.shell)
    } else {
        None
    };
    let Some((count, current)) = begun else {
        window.set_thumbs_strip_height(0.0);
        state.thumb_rows.set_vec(Vec::new());
        state.thumb_sigs.clear();
        state.thumbs_owed = false;
        return;
    };
    state
        .thumbs
        .set_density(f64::from(window.window().scale_factor()));
    let row = thumbs::row_height();
    window.set_thumbs_strip_height(row * count as f32);
    let height = window.get_thumbs_view_height();
    let mut offset = window.get_thumbs_scroll_y();
    // a view that has no size yet cannot be scrolled; it asks again when it has one
    if height > 0.0
        && state.thumbs.arrived(current, row, offset, height)
        && let Some(to) = state.thumbs.take_scroll()
    {
        window.invoke_thumbs_scroll_to(to);
        offset = to;
    }
    let seen = thumbs::visible_rows(count, row, offset, height);
    let near = seen.start.saturating_sub(1)..(seen.end + 1).min(count);
    // the pages in view first, then the one either side
    let mut order: Vec<usize> = seen.clone().collect();
    order.extend(near.clone().filter(|page| !seen.contains(page)));
    let mut budget = PER_FRAME;
    for page in order {
        state
            .thumbs
            .refresh(&mut state.ctl.shell, page, &mut budget, |raster| {
                let buffer = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                    &raster.rgb,
                    u32::try_from(raster.width).unwrap_or(1),
                    u32::try_from(raster.height).unwrap_or(1),
                );
                Image::from_rgb8(buffer)
            });
    }
    state.thumbs_owed = near
        .clone()
        .any(|page| !state.thumbs.is_fresh(&state.ctl.shell, page));
    let mut rows = Vec::new();
    let mut sigs = Vec::new();
    for page in near {
        let drawn = state.thumbs.get(page);
        let size = state.thumbs.size_of(page);
        sigs.push((page, page == current, drawn.is_some(), size));
        rows.push(ThumbSlot {
            page: i32::try_from(page).unwrap_or(i32::MAX),
            y: row * page as f32,
            w: size.0 as f32,
            h: size.1 as f32,
            image: drawn.map(|thumb| thumb.image.clone()).unwrap_or_default(),
            current: page == current,
        });
    }
    let same_pages = state.thumb_sigs.len() == sigs.len()
        && state
            .thumb_sigs
            .iter()
            .zip(&sigs)
            .all(|(old, new)| old.0 == new.0);
    if same_pages {
        for (index, row) in rows.into_iter().enumerate() {
            if state.thumb_sigs.get(index) != sigs.get(index) {
                state.thumb_rows.set_row_data(index, row);
            }
        }
    } else {
        state.thumb_rows.set_vec(rows);
    }
    state.thumb_sigs = sigs;
}

/// The property list: written again only when what it says changed, so that a box being typed
/// in is not made anew under the person's hands.
fn properties(window: &MainWindow, state: &mut State) {
    let on = state.ctl.show_props
        && state.ctl.shell.current().is_some()
        && state.ctl.shell.mode() == Mode::Edit;
    if !on {
        state.props.editing = None;
        state.prop_lines.clear();
        window.set_prop_lines(ModelRc::default());
        window.set_prop_typing(false);
        return;
    }
    state.props.begin(&state.ctl.shell);
    let groups = state.ctl.shell.properties();
    let lines = state.props.lines(&groups);
    if lines != state.prop_lines {
        let model: Vec<PropLine> = lines.iter().map(prop_line).collect();
        window.set_prop_lines(ModelRc::new(VecModel::from(model)));
        state.prop_lines = lines;
    }
    window.set_prop_typing(state.props.editing.is_some());
}

fn prop_line(line: &Line) -> PropLine {
    PropLine {
        kind: match line.kind {
            LineKind::Header => PropKind::Header,
            LineKind::Info => PropKind::Info,
            LineKind::Choice => PropKind::Choice,
            LineKind::Color => PropKind::Color,
            LineKind::Typed => PropKind::Typed,
        },
        label: line.label.clone().into(),
        tip: line.tip.clone().into(),
        shown: line.shown.clone().into(),
        has_swatch: line.swatch.is_some(),
        swatch: line.swatch.map_or_else(slint::Color::default, |colour| {
            let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
            slint::Color::from_rgb_u8(byte(colour.r), byte(colour.g), byte(colour.b))
        }),
        editing: line.editing,
        folded: line.folded,
    }
}

/// A click on a line of the property list. Gives whether a drop-down is to open, whose entries
/// are written first.
fn prop_clicked(window: &MainWindow, state: &mut State, line: i32) -> bool {
    let Ok(line) = usize::try_from(line) else {
        return false;
    };
    let groups = state.ctl.shell.properties();
    if state.props.toggle(&groups, line) {
        properties(window, state);
        return false;
    }
    let offered = state.props.row_at(&groups, line).and_then(|row| {
        let (prop, edit) = (row.prop?, row.edit.as_ref()?);
        let choices = panelstate::choices(row, edit);
        (!choices.is_empty()).then_some((prop, choices))
    });
    let Some((prop, choices)) = offered else {
        return false;
    };
    let items: Vec<ListItem> = choices
        .iter()
        .map(|choice| {
            let mark = if choice.on { "✔ " } else { "    " };
            list_item(format!("{mark}{}", choice.label), true)
        })
        .collect();
    window.set_prop_choices(ModelRc::new(VecModel::from(items)));
    state.choice = Some((prop, choices));
    true
}

/// A double click on a line of the property list: a text or number row is typed in, a colour row
/// asks for the colour window.
fn prop_double(window: &MainWindow, state: &mut State, line: i32) {
    let Ok(line) = usize::try_from(line) else {
        return;
    };
    let groups = state.ctl.shell.properties();
    let Some(row) = state.props.row_at(&groups, line) else {
        return;
    };
    match (row.prop, &row.edit) {
        (Some(prop), Some(Edit::Text | Edit::Number)) => {
            state.props.begin_edit(prop, row);
            if let Some(editing) = &state.props.editing {
                window.set_prop_edit_text(editing.text.clone().into());
            }
        }
        (Some(Prop::Fill), Some(Edit::Color)) => state.ctl.perform(Action::FillColor),
        (Some(Prop::Stroke), Some(Edit::Color)) => state.ctl.perform(Action::StrokeColor),
        _ => {}
    }
}

/// The box of the property list was left: what was typed is applied, or dropped with Escape.
fn finish_prop_edit(window: &MainWindow, state: &mut State, escape: bool) {
    if let Some(editing) = state.props.editing.as_mut() {
        editing.text = window.get_prop_edit_text().to_string();
    }
    let numeric = state
        .prop_lines
        .iter()
        .any(|line| line.editing && line.numeric);
    let applied = state.props.settle(escape, true, numeric);
    panelstate::apply(&mut state.ctl.shell, applied.into_iter().collect());
    window.invoke_focus_keys();
    sync(window, state);
}

/// The view was scrolled: the page with most in view becomes the current one (unless an object
/// is selected or the pointer is busy, which a page change would lose), and the pictures of the
/// pages now in view are drawn.
fn follow_scroll(window: &MainWindow, state: &mut State) {
    let Some(laid) = &state.laid else { return };
    let view = f64::from(window.get_area_height()).max(1.0);
    let scroll = f64::from(window.get_scroll_y());
    let most = laid
        .strip
        .most_visible(scroll - PAGE_MARGIN, view)
        .map(|index| laid.first + index);
    let current = state.ctl.shell.current().map(|open| open.page);
    let follows = state.ctl.continuous
        && state.pointer.gesture == Gesture::Idle
        && state.ctl.shell.selection().is_empty();
    if follows
        && let (Some(most), Some(current)) = (most, current)
        && most != current
    {
        state.ctl.shell.go_page(most);
        state.seen_page = Some(most);
        sync(window, state);
        return;
    }
    page(window, state);
    overlay(window, state);
}

/// The pointer shape of the page for the window.
fn page_cursor(cursor: Option<Cursor>) -> PageCursor {
    match cursor {
        None => PageCursor::Normal,
        Some(Cursor::Move) => PageCursor::Move,
        Some(Cursor::Grabbing) => PageCursor::Grabbing,
        Some(Cursor::PointingHand) => PageCursor::Hand,
        Some(Cursor::Crosshair) => PageCursor::Cross,
        Some(Cursor::Resize(ResizeCursor::Vertical)) => PageCursor::Vertical,
        Some(Cursor::Resize(ResizeCursor::Horizontal)) => PageCursor::Horizontal,
        Some(Cursor::Resize(ResizeCursor::DiagonalDown)) => PageCursor::DiagonalDown,
        Some(Cursor::Resize(ResizeCursor::DiagonalUp)) => PageCursor::DiagonalUp,
    }
}

/// What lies over the page: search hits, selection boxes, handles, a line being drawn. Written
/// again while the pointer moves, so it touches nothing else of the window.
fn overlay(window: &MainWindow, state: &mut State) {
    window.set_page_cursor(page_cursor(state.cursor));
    let Some(frame) = PageFrame::of(&mut state.ctl.shell) else {
        window.set_marks(ModelRc::default());
        return;
    };
    let page = (
        frame.facts.size.0 * frame.zoom,
        frame.facts.size.1 * frame.zoom,
    );
    let what = state.pointer.overlay(&frame, state.modifiers);
    // a ghost cuts its part out of the page picture, whose pixels are not the window's
    let ratio = state
        .images
        .get(&frame.facts.index)
        .map_or(1.0, |(_, image)| {
            f64::from(image.size().width) / page.0.max(1.0)
        });
    let marks = marks::marks(&what, page);
    if marks.iter().any(|mark| mark.kind == MarkKind::Ghost) {
        ghost_picture(state, frame.facts.index, frame.facts.size.0);
    } else {
        state.ghost = None;
    }
    window.set_ghost(
        state
            .ghost
            .as_ref()
            .map(|(_, image)| image.clone())
            .unwrap_or_default(),
    );
    let marks: Vec<ui::Mark> = marks
        .into_iter()
        .map(|mark| {
            let (kind, rect) = (mark.kind, mark.rect);
            let (x, y, w, h) = match (kind, mark.line) {
                (MarkKind::DrawLine, Some(_)) => (0.0, 0.0, page.0, page.1),
                _ => (rect.left, rect.top, rect.width(), rect.height()),
            };
            let clip = mark.source.map_or([0; 4], |source| {
                let pixel = |value: f64| (value * ratio).round() as i32;
                [
                    pixel(source.left),
                    pixel(source.top),
                    pixel(source.width()).max(1),
                    pixel(source.height()).max(1),
                ]
            });
            let path = mark.line.map_or_else(String::new, |(a, b)| {
                format!("M {} {} L {} {}", a.x, a.y, b.x, b.y)
            });
            ui::Mark {
                kind: ui_kind(kind),
                x: x as f32,
                y: y as f32,
                w: w as f32,
                h: h as f32,
                clip_x: clip[0],
                clip_y: clip[1],
                clip_w: clip[2],
                clip_h: clip[3],
                path: path.into(),
            }
        })
        .collect();
    window.set_marks(ModelRc::new(VecModel::from(marks)));
}

/// Draw the selection alone at the page picture's own scale, unless it already is: a ghost
/// shows the dragged objects, not what lies over or under them. Without it the ghost is cut
/// from the page picture.
fn ghost_picture(state: &mut State, page: usize, points_wide: f64) {
    let Some((drawn, image)) = state.images.get(&page) else {
        state.ghost = None;
        return;
    };
    let key = (*drawn, state.ctl.shell.selection().to_vec());
    if state.ghost.as_ref().is_some_and(|(made, _)| *made == key) {
        return;
    }
    let scale = f64::from(image.size().width) / points_wide.max(1.0);
    state.ghost = state.ctl.shell.render_selection(scale).and_then(|pixels| {
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            &pixels.rgba,
            u32::try_from(pixels.width).ok()?,
            u32::try_from(pixels.height).ok()?,
        );
        Some((key, Image::from_rgba8(buffer)))
    });
}

fn ui_kind(kind: MarkKind) -> ui::MarkKind {
    match kind {
        MarkKind::Find => ui::MarkKind::Find,
        MarkKind::FindCurrent => ui::MarkKind::FindCurrent,
        MarkKind::Hover => ui::MarkKind::Hover,
        MarkKind::Many => ui::MarkKind::Many,
        MarkKind::All => ui::MarkKind::All,
        MarkKind::Single => ui::MarkKind::Single,
        MarkKind::Handle => ui::MarkKind::Handle,
        MarkKind::Band => ui::MarkKind::Band,
        MarkKind::DrawRect => ui::MarkKind::DrawRect,
        MarkKind::DrawLine => ui::MarkKind::DrawLine,
        MarkKind::Ghost => ui::MarkKind::Ghost,
    }
}

// ------------------------------------------------------------------ live mode, M6b

/// Answer one line from the assistant: the server first, then what only the window can do
/// (its picture, virtual input, `ui_state`). No borrow of the state is held while the virtual
/// input runs, since the window's own callbacks borrow it.
fn answer_line(window: &MainWindow, state: &Rc<RefCell<State>>, line: &str) -> Vec<String> {
    let (mut replies, work) = {
        let Ok(mut held) = state.try_borrow_mut() else {
            return Vec::new();
        };
        let held = &mut *held;
        let replies = held.live.handle(&mut held.ctl, line);
        let work = held.live.take_window_work();
        sync(window, held);
        (replies, work)
    };
    for request in work {
        let outcome = window_call(window, state, &request.call);
        replies.push(request.reply(outcome));
    }
    if let Ok(mut held) = state.try_borrow_mut() {
        sync(window, &mut held);
    }
    replies
}

fn tool_error(code: ErrorCode, message: impl Into<String>, hint: impl Into<String>) -> ToolError {
    ToolError::new(code, message, hint)
}

fn busy_window() -> ToolError {
    tool_error(ErrorCode::Busy, "the window is busy", "try again").retryable()
}

/// Carry out one call that only the window answers.
fn window_call(
    window: &MainWindow,
    state: &Rc<RefCell<State>>,
    call: &WindowCall,
) -> Result<ToolOutput, ToolError> {
    let minimized = window.window().is_minimized();
    let gate = || -> Result<(), ToolError> {
        let held = state.try_borrow().map_err(|_| busy_window())?;
        pdftouch_ui::live::input_gate(&held.ctl, minimized, held.last_user_input, Instant::now())
    };
    match call {
        WindowCall::RunAction(_) => Err(tool_error(
            ErrorCode::Internal,
            "run_action reached the window's queue",
            "try again",
        )),
        WindowCall::UiState => {
            let held = state.try_borrow().map_err(|_| busy_window())?;
            let focused = focused_field(window, &held);
            Ok(pdftouch_ui::live::ui_state(&held.ctl, focused, minimized).output())
        }
        WindowCall::Screenshot(args) => {
            if minimized {
                return Err(pdftouch_ui::live::minimized_error());
            }
            screenshot(window, args.target, args.max_px)
        }
        WindowCall::Mouse(args) => {
            gate()?;
            mouse(window, state, args)
        }
        WindowCall::Key(args) => {
            gate()?;
            let chord = args.keys;
            let text = key_text(chord.key, chord.shift);
            press_keys(window, chord.ctrl, chord.shift, chord.alt, &[text]);
            Ok(ToolOutput::Empty)
        }
        WindowCall::TypeText(args) => {
            gate()?;
            pdftouch_ui::live::check_text(&args.text)?;
            let texts: Vec<SharedString> = args
                .text
                .chars()
                .map(|letter| match letter {
                    '\n' => slint::platform::Key::Return.into(),
                    other => SharedString::from(other.to_string()),
                })
                .collect();
            press_keys(window, false, false, false, &texts);
            Ok(ToolOutput::Empty)
        }
    }
}

/// The text box that has the keyboard, if one does.
fn focused_field(window: &MainWindow, state: &State) -> Option<FocusedField> {
    if window.get_find_focused() {
        Some(FocusedField::FindBox)
    } else if window.get_page_box_focused() {
        Some(FocusedField::PageBox)
    } else if window.get_zoom_focused() {
        Some(FocusedField::ZoomBox)
    } else if state.props.editing.is_some() {
        Some(FocusedField::PropertyEdit)
    } else if window.get_form_open() && window.get_form_has_focus_field() {
        Some(FocusedField::DialogField)
    } else {
        None
    }
}

/// A picture of the window's own drawing (never the screen): the whole window, its dialog or
/// its page area.
fn screenshot(
    window: &MainWindow,
    target: ShotTarget,
    max_px: Option<u32>,
) -> Result<ToolOutput, ToolError> {
    // the drawing lays the window out; the dialog's box tells its size once its change
    // handlers have run
    let shot = window.window().take_snapshot().map_err(|error| {
        tool_error(
            ErrorCode::Internal,
            format!("the window could not be drawn: {error}"),
            "try again",
        )
    })?;
    slint::platform::update_timers_and_animations();
    let size = window
        .window()
        .size()
        .to_logical(window.window().scale_factor());
    let (left, top, width, height) = match target {
        ShotTarget::Window => (0.0, 0.0, size.width, size.height),
        ShotTarget::PageArea => (
            window.get_area_x(),
            window.get_area_y(),
            window.get_area_width(),
            window.get_area_height(),
        ),
        ShotTarget::Dialog => {
            if !(window.get_form_open() || window.get_unsaved_open()) {
                return Err(tool_error(
                    ErrorCode::NotFound,
                    "no dialog is open",
                    "ui_state() tells what is open",
                ));
            }
            let (w, h) = (
                window.get_dialog_box_width(),
                window.get_dialog_box_height(),
            );
            ((size.width - w) / 2.0, (size.height - h) / 2.0, w, h)
        }
    };
    let scale = window.window().scale_factor();
    let (full_w, full_h) = (shot.width() as usize, shot.height() as usize);
    let to_px = |value: f32, most: usize| -> usize {
        let px = (value * scale).round();
        if px.is_finite() && px > 0.0 {
            (px as usize).min(most)
        } else {
            0
        }
    };
    let x0 = to_px(left, full_w);
    let y0 = to_px(top, full_h);
    let x1 = to_px(left + width, full_w);
    let y1 = to_px(top + height, full_h);
    if x1 <= x0 || y1 <= y0 {
        return Err(tool_error(
            ErrorCode::Unavailable,
            "that part of the window has no size now",
            "take target window instead",
        ));
    }
    let bytes = shot.as_bytes();
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        let start = (y * full_w + x0) * 4;
        let end = (y * full_w + x1) * 4;
        rgba.extend_from_slice(bytes.get(start..end).unwrap_or_default());
    }
    pdftouch_mcp::picture(x1 - x0, y1 - y0, &rgba, max_px, target)
}

/// A point of the mouse in window pixels; `page_pt` goes through the page's view (zoom and
/// rotation, as the pointer's own events do) and the scroll of the moment.
fn window_point(
    window: &MainWindow,
    state: &Rc<RefCell<State>>,
    at: At,
    coords: Coords,
) -> Result<(f32, f32), ToolError> {
    let point = match coords {
        Coords::WindowPx => (at.x, at.y),
        Coords::PagePt => {
            let mut held = state.try_borrow_mut().map_err(|_| busy_window())?;
            let held = &mut *held;
            let no_page = || {
                tool_error(
                    ErrorCode::Unavailable,
                    "no page is shown",
                    "open a document first",
                )
            };
            let page = held
                .ctl
                .shell
                .current()
                .map(|open| open.page)
                .ok_or_else(no_page)?;
            let frame = PageFrame::of(&mut held.ctl.shell).ok_or_else(no_page)?;
            let slot = held
                .rows
                .iter()
                .find(|slot| usize::try_from(slot.page).ok() == Some(page))
                .ok_or_else(no_page)?;
            let (x, y) = frame.view.apply(at.x, at.y);
            let content_w = f64::from(window.get_area_content_width());
            let sheet_x = 24.0f64.max((content_w - f64::from(slot.w)) / 2.0);
            (
                f64::from(window.get_area_x())
                    + f64::from(window.get_area_content_x())
                    + sheet_x
                    + x,
                f64::from(window.get_area_y())
                    + f64::from(window.get_area_content_y())
                    + f64::from(slot.y)
                    + y,
            )
        }
    };
    let size = window
        .window()
        .size()
        .to_logical(window.window().scale_factor());
    let inside = point.0.is_finite()
        && point.1.is_finite()
        && point.0 >= 0.0
        && point.1 >= 0.0
        && point.0 < f64::from(size.width)
        && point.1 < f64::from(size.height);
    if !inside {
        return Err(tool_error(
            ErrorCode::InvalidArgument,
            format!(
                "({:.1}, {:.1}) px is outside the window ({:.0} x {:.0})",
                point.0, point.1, size.width, size.height
            ),
            "only the PDF Touch+ window takes virtual input; screenshot() shows its size",
        ));
    }
    Ok((point.0 as f32, point.1 as f32))
}

/// The virtual mouse: events go straight to the Slint window, the real pointer stays put.
fn mouse(
    window: &MainWindow,
    state: &Rc<RefCell<State>>,
    args: &MouseArgs,
) -> Result<ToolOutput, ToolError> {
    use slint::platform::{PointerEventButton, WindowEvent};
    const STEPS: u16 = 8;
    let from = window_point(window, state, args.at, args.coords)?;
    let to = match (args.action, args.to) {
        (MouseAction::Drag, Some(to)) => Some(window_point(window, state, to, args.coords)?),
        (MouseAction::Drag, None) => {
            return Err(tool_error(
                ErrorCode::InvalidArgument,
                "drag needs to",
                "give to: {x, y}",
            ));
        }
        _ => None,
    };
    let slint_window = window.window();
    let at = |point: (f32, f32)| slint::LogicalPosition::new(point.0, point.1);
    let send = |event: WindowEvent| slint_window.dispatch_event(event);
    let click = |button: PointerEventButton| {
        send(WindowEvent::PointerPressed {
            position: at(from),
            button,
        });
        send(WindowEvent::PointerReleased {
            position: at(from),
            button,
        });
    };
    send(WindowEvent::PointerMoved { position: at(from) });
    match args.action {
        MouseAction::Move => {}
        MouseAction::Click => click(PointerEventButton::Left),
        MouseAction::Double => {
            click(PointerEventButton::Left);
            click(PointerEventButton::Left);
        }
        MouseAction::Right => click(PointerEventButton::Right),
        MouseAction::Drag => {
            let end = to.unwrap_or(from);
            send(WindowEvent::PointerPressed {
                position: at(from),
                button: PointerEventButton::Left,
            });
            for step in 1..=STEPS {
                let part = f32::from(step) / f32::from(STEPS);
                let point = (
                    from.0 + (end.0 - from.0) * part,
                    from.1 + (end.1 - from.1) * part,
                );
                send(WindowEvent::PointerMoved {
                    position: at(point),
                });
            }
            send(WindowEvent::PointerReleased {
                position: at(end),
                button: PointerEventButton::Left,
            });
        }
    }
    Ok(ToolOutput::Empty)
}

/// The text Slint reports for a key (a letter with Shift is a capital).
fn key_text(key: KeyName, shift: bool) -> SharedString {
    use slint::platform::Key;
    if let Some(letter) = key.printed() {
        let letter = if shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        };
        return SharedString::from(letter.to_string());
    }
    let named = match key {
        KeyName::Enter => Key::Return,
        KeyName::Escape => Key::Escape,
        KeyName::Tab => Key::Tab,
        KeyName::Backspace => Key::Backspace,
        KeyName::Delete => Key::Delete,
        KeyName::Home => Key::Home,
        KeyName::End => Key::End,
        KeyName::PageUp => Key::PageUp,
        KeyName::PageDown => Key::PageDown,
        KeyName::Left => Key::LeftArrow,
        KeyName::Right => Key::RightArrow,
        KeyName::Up => Key::UpArrow,
        KeyName::Down => Key::DownArrow,
        KeyName::F1 => Key::F1,
        KeyName::F2 => Key::F2,
        KeyName::F3 => Key::F3,
        KeyName::F4 => Key::F4,
        KeyName::F5 => Key::F5,
        KeyName::F6 => Key::F6,
        KeyName::F7 => Key::F7,
        KeyName::F8 => Key::F8,
        KeyName::F9 => Key::F9,
        KeyName::F10 => Key::F10,
        KeyName::F11 => Key::F11,
        _ => Key::F12,
    };
    named.into()
}

/// Press and release each key in turn, with the modifiers held down round them.
fn press_keys(window: &MainWindow, ctrl: bool, shift: bool, alt: bool, texts: &[SharedString]) {
    use slint::platform::{Key, WindowEvent};
    let slint_window = window.window();
    let held: Vec<SharedString> = [(ctrl, Key::Control), (shift, Key::Shift), (alt, Key::Alt)]
        .into_iter()
        .filter(|(down, _)| *down)
        .map(|(_, key)| key.into())
        .collect();
    for text in &held {
        slint_window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    }
    for text in texts {
        slint_window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        slint_window.dispatch_event(WindowEvent::KeyReleased { text: text.clone() });
    }
    for text in held.iter().rev() {
        slint_window.dispatch_event(WindowEvent::KeyReleased { text: text.clone() });
    }
}
