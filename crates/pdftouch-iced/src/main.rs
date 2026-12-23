//! The program `pdftouch.exe`: the iced front end of PDF Touch+. The menu bar of
//! `pdftouch_ui::menu`, the strip of document tabs, the toolbars, the page view, the thumbnail
//! and property panels, the search box and the status bar. The window only draws what
//! `pdftouch_ui` decides; its layout follows the earlier Slint window (removed in step I8).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appicon;
mod dialog;
mod filedialog;
#[cfg(test)]
mod headless;
mod icons;
mod live;
mod look;
mod menu;
mod page_view;
mod pages;
mod panels;
mod snapshot;
mod status;
mod tabs;
#[cfg(test)]
mod testwindow;
mod titlebar;
mod toolbar;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use iced::widget::text_editor;
use iced::widget::{column, container, row, scrollable, stack};
use iced::{Element, Length, Size, Subscription, Task, Theme, event, keyboard, mouse, widget};
use pdftouch_ui::action::{Action, Key};
use pdftouch_ui::controller::{Controller, Effect};
use pdftouch_ui::dialogform;
use pdftouch_ui::gesture::{Cursor, Gesture, PageFrame, PageInput, Pointer};
use pdftouch_ui::keymap::{self, Pressed};
use pdftouch_ui::marks::{self, Mark, MarkKind};
use pdftouch_ui::menu::Submenu;
use pdftouch_ui::shell::Fitted;
use pdftouch_ui::store::{Store, WindowState};
use pdftouch_ui::theme::ThemeKind;
use pdftouch_ui::view::{self, Fit, Modifiers};

use dialog::{DialogMessage, Dialogs};
use icons::Icons;
use menu::MenuState;
use page_view::{PageEvent, PageMessage};
use pages::{FieldBox, Pages};
use panels::Panels;
use snapshot::Snapshot;
use toolbar::{FindBox, FindSwitch};

/// The search box.
const FIND_ID: widget::Id = widget::Id::new("find");
/// The page box of the status bar.
const PAGE_BOX_ID: widget::Id = widget::Id::new("page-box");
/// The box of the property row being typed in.
const PROP_EDIT_ID: widget::Id = widget::Id::new("prop-edit");

/// What the window can be told.
#[derive(Debug, Clone)]
enum Message {
    /// A menu title was pressed: open (or close) that menu.
    ToggleMenu(usize),
    /// The pointer came over a menu title: another menu opens when one is open.
    HoverMenu(usize),
    /// Something outside the menu was pressed.
    CloseMenu,
    /// A submenu line was pointed at (`None`: another line, so it closes).
    OpenSub(Option<Submenu>),
    /// A command: from a menu, a toolbar button or a key.
    Perform(Action),
    /// A recent file was picked.
    OpenRecent(usize),
    /// The pointer came over the Open button: list the recent files under it.
    OpenHover,
    /// Where the Open button is, asked for that list.
    RecentAt(Option<iced::Rectangle>),
    /// The pointer moved while that list is open.
    PointerMoved(iced::Point),
    /// The title bar or a resize edge was used.
    Frame(titlebar::Frame),
    /// A document was picked (its tab or the Window menu).
    SwitchDoc(usize),
    /// The close button of a tab.
    CloseTab(usize),
    /// The page strip was scrolled.
    Scrolled(scrollable::Viewport),
    /// The window got another size.
    Resized(Size),
    /// Shift, Ctrl or Alt went down or up.
    Modifiers(keyboard::Modifiers),
    /// The mouse did something on a page.
    Page(PageMessage),
    /// A key that may be a shortcut.
    Key(Pressed),
    /// An arrow key (direction on each axis) with Shift held or not.
    Arrow(f64, f64, bool),
    /// Escape.
    Escape,
    /// The search text changed.
    FindText(String),
    /// Enter in the search box.
    FindSubmit,
    /// One of the search box's switches.
    FindSwitch(FindSwitch),
    /// The page box changed.
    PageBox(String),
    /// Enter in the page box.
    PageSubmit,
    /// An entry of the zoom list.
    ZoomPicked(String),
    /// A thumbnail was clicked.
    ThumbPicked(usize),
    /// The thumbnail strip was scrolled.
    ThumbScrolled(scrollable::Viewport),
    /// A line of the property list was clicked.
    PropClicked(usize),
    /// A choice of a property drop-down was picked.
    PropChoice(usize),
    /// Something was typed in the property row being edited.
    PropText(String),
    /// Enter in the property row being edited.
    PropFinished,
    /// Time to draw more thumbnails.
    Tick,
    /// Something was done in a dialog.
    Dialog(DialogMessage),
    /// A file was dragged onto the window.
    Dropped(PathBuf),
    /// The files of one drop have all arrived.
    DropEnd,
    /// The window has this size, and is maximized or not.
    Sized(Size, bool),
    /// The size of the monitor the window opened on.
    Screen(Option<Size>),
    /// Live mode: the pipe queued an event.
    LiveWake,
    /// The window's close button (or `taskkill`, `WM_CLOSE`): ask about unsaved work, then end.
    CloseRequested,
    /// Live mode: iced took the picture a call asked for, and found the part of it wanted.
    Shot(
        std::sync::Arc<pdftouch_mcp::ActionRequest>,
        Option<iced::window::Screenshot>,
        Option<iced::Rectangle>,
    ),
    /// Live mode: whether the window is minimized, asked for a call of the window.
    Asked(std::sync::Arc<pdftouch_mcp::ActionRequest>, bool),
    /// Live mode: the box that has the keyboard, asked for `ui_state` (and the minimized state).
    Focused(
        std::sync::Arc<pdftouch_mcp::ActionRequest>,
        bool,
        Option<pdftouch_mcp::FocusedField>,
    ),
    /// The monitor's scale factor (at the start, and when the window moves to another monitor).
    Rescaled(f32),
    /// Something was typed in the form field being filled in.
    FormType(String),
    /// Something was done in the form field of several lines being filled in.
    FormEdit(text_editor::Action),
    /// Space: fills the check box or radio button that has the keyboard.
    FormToggle,
    /// Enter in the form field being filled in.
    FormSubmit,
    /// A choice of the form list being filled in.
    FormChoose(String),
    /// Alt and a menu's letter: open that menu.
    OpenMenu(usize),
}

/// The window's state.
struct App {
    ctl: Controller,
    menu: MenuState,
    snapshot: Snapshot,
    icons: Icons,
    /// The window's size.
    window: Size,
    /// The size it last had while neither maximized nor full screen: kept for the next run.
    normal: Size,
    maximized: bool,
    /// Files of a drop, waiting for the rest of them.
    dropped: Vec<PathBuf>,
    /// The page strip: layout, pictures.
    pages: Pages,
    panels: Panels,
    /// What the mouse is doing with the page.
    pointer: Pointer,
    modifiers: Modifiers,
    /// The pointer shape the current page wants.
    cursor: Option<Cursor>,
    /// A fit waiting for the size of the page area.
    fit: Option<Fit>,
    /// The page under the pointer, as text for the status bar.
    coord: String,
    /// What is painted over the current page.
    marks: Vec<Mark>,
    /// What is painted over the other pages in view (form fields).
    other_marks: HashMap<usize, Vec<Mark>>,
    /// The form field open for typing, as it is laid over the page.
    field: Option<FieldBox>,
    /// Which field the text box was last opened for (to give it the keyboard once).
    field_open: Option<(String, usize)>,
    /// The text of a form field of several lines while it is open.
    field_lines: Option<text_editor::Content>,
    /// The page box is being typed in.
    page_typing: bool,
    /// A Tick is on its way.
    tick_waiting: bool,
    /// The window fills the screen.
    full_screen: bool,
    /// The dialog that waits, if any.
    dialogs: Dialogs,
    /// Live mode: the MCP server inside the window.
    bridge: live::Bridge,
}

/// How long the files of one drop, which arrive one event each, are waited for.
const DROP_WAIT: Duration = Duration::from_millis(50);

/// The program's typeface: the one the Slint window used (and Windows' own), not iced's default.
pub const FONT: iced::Font = iced::Font::with_name("Segoe UI");

impl App {
    fn new(files: Vec<PathBuf>, store: Store) -> (Self, Task<Message>) {
        let mut ctl = Controller::new(store);
        ctl.open_files(files);
        Self::with(ctl)
    }

    /// The window over a controller that is set up already.
    fn with(mut ctl: Controller) -> (Self, Task<Message>) {
        let snapshot = Snapshot::take(&mut ctl, false);
        let saved = saved_window(ctl.shell.store());
        let size = Size::new(saved.width, saved.height);
        let mut app = Self {
            ctl,
            menu: MenuState::default(),
            snapshot,
            icons: Icons::default(),
            window: size,
            normal: size,
            maximized: saved.maximized,
            dropped: Vec::new(),
            pages: Pages::new(size),
            panels: Panels::new(size.height),
            pointer: Pointer::new(),
            modifiers: Modifiers::default(),
            cursor: None,
            fit: None,
            coord: String::new(),
            marks: Vec::new(),
            other_marks: HashMap::new(),
            field: None,
            field_open: None,
            field_lines: None,
            page_typing: false,
            tick_waiting: false,
            full_screen: false,
            dialogs: Dialogs::default(),
            bridge: live::Bridge::start(),
        };
        // the monitor's scale, for sharp page pictures
        let scale = iced::window::latest()
            .and_then(iced::window::scale_factor)
            .map(Message::Rescaled);
        // the size the window really got (maximized: not the one asked for), and the screen
        let size = iced::window::latest()
            .and_then(iced::window::size)
            .map(Message::Resized);
        let screen = iced::window::latest()
            .and_then(iced::window::monitor_size)
            .map(Message::Screen);
        let task = Task::batch([app.sync(), scale, screen, size]);
        (app, task)
    }

    /// The room the page strip has: the window less the bars and the panels.
    fn page_area(&self) -> Size {
        let snapshot = &self.snapshot;
        let mut width = self.window.width;
        let mut height = self.window.height - menu::BAR_HEIGHT - status::HEIGHT;
        height -= toolbar::ROW_HEIGHT * if snapshot.edit { 2.0 } else { 1.0 };
        height -= titlebar::HEIGHT;
        if !snapshot.tabs.is_empty() && snapshot.tabs_vertical {
            width -= tabs::LIST_WIDTH;
        }
        if self.props_shown() {
            width -= panels::PROPS_WIDTH;
        }
        if self.thumbs_shown() {
            width -= panels::THUMBS_WIDTH;
        }
        Size::new(width, height)
    }

    fn props_shown(&self) -> bool {
        self.snapshot.has_doc && self.snapshot.props && self.snapshot.edit
    }

    fn thumbs_shown(&self) -> bool {
        self.snapshot.has_doc && self.snapshot.thumbs
    }

    /// Carry out what the controller asked of the window.
    fn carry_out(&mut self) -> Vec<Task<Message>> {
        let mut tasks = Vec::new();
        for effect in self.ctl.take_effects() {
            match effect {
                Effect::Fit(fit) => self.fit = Some(fit),
                Effect::CancelPointer => self.pointer.cancel(),
                Effect::CloseWindow => tasks.push(self.leave()),
                Effect::ToggleFullScreen => {
                    self.full_screen = !self.full_screen;
                    let mode = if self.full_screen {
                        iced::window::Mode::Fullscreen
                    } else {
                        iced::window::Mode::Windowed
                    };
                    tasks.push(
                        iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode)),
                    );
                }
                Effect::ThemeChanged => {}
            }
        }
        tasks
    }

    /// Every way the program ends itself: the window is remembered first.
    fn leave(&mut self) -> Task<Message> {
        let size = (self.normal.width, self.normal.height);
        self.ctl.keep_window(size, self.maximized);
        iced::exit()
    }

    /// A window remembered from a larger screen is cut to this one.
    fn fit_screen(&mut self, screen: Size) -> Task<Message> {
        let normal = WindowState {
            width: self.normal.width,
            height: self.normal.height,
            maximized: self.maximized,
        };
        let fitted = normal.fit_into((screen.width, screen.height));
        if fitted == normal {
            return Task::none();
        }
        self.normal = Size::new(fitted.width, fitted.height);
        let (size, maximized) = (self.normal, self.maximized);
        iced::window::latest().and_then(move |id| {
            let resize = iced::window::resize(id, size);
            if maximized {
                resize.chain(iced::window::maximize(id, true))
            } else {
                resize
            }
        })
    }

    /// Fit the page when a Fit command waits, when the document is shown for the first time, and
    /// when the page area changed while a fit holds (Edit mode, a panel, the window's size).
    fn fit_page(&mut self) {
        let room = self.pages.room();
        let wanted = self.fit.take();
        let Some(open) = self.ctl.shell.current() else {
            return;
        };
        let zoom = self.ctl.shell.zoom();
        let fit = match (wanted, open.fitted) {
            (Some(fit), _) => fit,
            (None, None) => Fit::OPENING,
            (None, Some(last)) if last.holds(zoom) && last.room != room => last.fit,
            (None, Some(_)) => return,
        };
        let Some(facts) = self.ctl.shell.facts() else {
            return;
        };
        if let Some(zoom) = view::zoom_fitting(facts.size, room, fit == Fit::Width) {
            self.ctl.shell.set_zoom(zoom);
            let zoom = self.ctl.shell.zoom();
            if let Some(open) = self.ctl.shell.current_mut() {
                open.fitted = Some(Fitted { fit, zoom, room });
            }
            // the snapshot was taken before the zoom was known
            self.snapshot.zoom = self.ctl.zoom_label();
        }
    }

    /// Write the window again from what the controller says now.
    fn sync(&mut self) -> Task<Message> {
        self.bridge.sync_gate(&mut self.ctl);
        let mut tasks = self.carry_out();
        // the Text tool's click, a double click's object edit, a locked file's password
        self.ctl.open_wanted_dialogs();
        if self.dialogs.sync(&mut self.ctl) {
            tasks.push(widget::operation::focus(dialog::FOCUS_ID));
        }
        self.snapshot = Snapshot::take(&mut self.ctl, self.page_typing);
        let area = self.page_area();
        self.pages.set_area(area);
        self.panels.set_height(area.height);
        self.fit_page();
        let goto = self.pages.lay_out(&mut self.ctl, &mut self.pointer);
        self.overlay();
        // a text box of the form that has just opened gets the keyboard
        let open_now = self
            .ctl
            .shell
            .form_edit()
            .filter(|edit| !edit.is_button())
            .map(|edit| (edit.name.clone(), edit.page));
        if open_now != self.field_open {
            self.field_lines = self
                .field
                .as_ref()
                .filter(|field| field.multiline)
                .map(|field| lines_of(&field.draft));
            if open_now.is_some() && self.field.as_ref().is_some_and(|field| !field.choice) {
                tasks.push(widget::operation::focus(pages::FIELD_ID));
            }
            self.field_open = open_now;
        }
        if let Some(y) = goto {
            tasks.push(widget::operation::scroll_to(
                pages::scroll_id(),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ));
        }
        if let Some(y) = self.panels.thumbnails(&mut self.ctl) {
            tasks.push(widget::operation::scroll_to(
                panels::thumbs_id(),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ));
        }
        self.panels.properties(&mut self.ctl);
        // thumbnails still owed, a print job (one sheet a tick, so that its window can be
        // answered) and live mode's jobs move on with the ticks
        let ticking =
            self.panels.owed || self.ctl.printing.is_some() || self.bridge.has_work(&self.ctl);
        if ticking && !self.tick_waiting {
            self.tick_waiting = true;
            tasks.push(Task::perform(
                async { std::thread::sleep(Duration::from_millis(30)) },
                |()| Message::Tick,
            ));
        }
        if std::mem::take(&mut self.ctl.focus_find) {
            if let Some(seed) = self.ctl.find_seed.take() {
                self.ctl.find_text = seed;
                self.ctl.submit_find(false);
                self.snapshot = Snapshot::take(&mut self.ctl, self.page_typing);
            }
            tasks.push(widget::operation::focus(FIND_ID));
        }
        if std::mem::take(&mut self.ctl.focus_page_box) {
            self.page_typing = false;
            tasks.push(widget::operation::focus(PAGE_BOX_ID));
        }
        Task::batch(tasks)
    }

    /// What lies over the current page: hover, selection, handles, ghost.
    fn overlay(&mut self) {
        let Some(frame) = PageFrame::of(&mut self.ctl.shell) else {
            self.marks.clear();
            self.other_marks.clear();
            self.field = None;
            return;
        };
        let page = (
            frame.facts.size.0 * frame.zoom,
            frame.facts.size.1 * frame.zoom,
        );
        let what = self.pointer.overlay(&frame, self.modifiers);
        self.marks = marks::marks(&what, page);
        self.form_layers(&frame);
        let ghost = self.marks.iter().any(|mark| mark.kind == MarkKind::Ghost);
        self.pages.keep_ghost(&mut self.ctl, ghost);
    }

    /// The form fields of the other pages in view, and the field open for typing.
    fn form_layers(&mut self, frame: &PageFrame) {
        let (current, current_view, zoom) = (frame.facts.index, frame.view, frame.zoom);
        self.other_marks.clear();
        let shell = &mut self.ctl.shell;
        for page in self.pages.shown() {
            if page == current {
                continue;
            }
            let spots = shell.form_spots(page);
            if spots.is_empty() {
                continue;
            }
            let Some(device) = shell.page_to_device(page) else {
                continue;
            };
            let matrix = view::view_matrix(device, zoom);
            let size = (0.0, 0.0);
            let overlay = pdftouch_ui::gesture::Overlay {
                fields: spots
                    .iter()
                    .map(|spot| {
                        let look = if spot.required {
                            pdftouch_ui::gesture::FieldLook::Required
                        } else {
                            pdftouch_ui::gesture::FieldLook::Plain
                        };
                        (view::object_rect(matrix, spot.rect), look)
                    })
                    .collect(),
                ..Default::default()
            };
            self.other_marks.insert(page, marks::marks(&overlay, size));
        }
        // a check box or radio button is only marked, nothing lies over it
        let edit = shell.form_edit().filter(|edit| !edit.is_button()).cloned();
        self.field = edit.map(|edit| {
            let matrix = if edit.page == current {
                Some(current_view)
            } else {
                shell
                    .page_to_device(edit.page)
                    .map(|device| view::view_matrix(device, zoom))
            };
            FieldBox {
                page: edit.page,
                rect: matrix.map_or(
                    view::Rect {
                        left: 0.0,
                        top: 0.0,
                        right: 0.0,
                        bottom: 0.0,
                    },
                    |matrix| view::object_rect(matrix, edit.rect),
                ),
                choice: !edit.is_text(),
                multiline: edit.is_text() && edit.multiline,
                zoom: zoom as f32,
                draft: edit.draft.clone(),
                options: edit.options.clone(),
            }
        });
    }

    /// Carry out a command and write the window again.
    fn perform(&mut self, action: Action) -> Task<Message> {
        self.menu = MenuState::default();
        self.ctl.perform(action);
        self.page_typing = false;
        self.sync()
    }

    /// Carry out a call of live mode that only the window can (a picture, virtual input): first
    /// ask iced whether the window is minimized (a task, not a value).
    fn window_work(&mut self, request: pdftouch_mcp::ActionRequest) -> Task<Message> {
        let request = std::sync::Arc::new(request);
        iced::window::latest().then(move |id| {
            let request = std::sync::Arc::clone(&request);
            match id {
                Some(id) => iced::window::is_minimized(id).map(move |minimized| {
                    Message::Asked(std::sync::Arc::clone(&request), minimized.unwrap_or(false))
                }),
                None => Task::done(Message::Asked(request, false)),
            }
        })
    }

    /// The top-left corner of the page area in the window, as the view lays the bars out.
    fn page_origin(&self) -> (f32, f32) {
        let snapshot = &self.snapshot;
        let mut x = 0.0;
        let mut y = titlebar::HEIGHT + menu::BAR_HEIGHT;
        y += toolbar::ROW_HEIGHT * if snapshot.edit { 2.0 } else { 1.0 };
        if !snapshot.tabs.is_empty() && snapshot.tabs_vertical {
            x += tabs::LIST_WIDTH;
        }
        if self.props_shown() {
            x += panels::PROPS_WIDTH;
        }
        (x, y)
    }

    /// A call of the window, now that it is known whether the window is minimized.
    fn window_call(
        &mut self,
        request: &std::sync::Arc<pdftouch_mcp::ActionRequest>,
        minimized: bool,
        focused: Option<pdftouch_mcp::FocusedField>,
    ) -> Task<Message> {
        let (left, top) = self.page_origin();
        let pages = &self.pages;
        let locate = |x: f64, y: f64, only: Option<usize>| {
            pages.locate(x - f64::from(left), y - f64::from(top), only)
        };
        // what the focused box holds: typed text goes to its end
        let held = match focused {
            Some(pdftouch_mcp::FocusedField::FindBox) => self.ctl.find_text.clone(),
            Some(pdftouch_mcp::FocusedField::PageBox) => self.snapshot.page_box.clone(),
            Some(pdftouch_mcp::FocusedField::PropertyEdit) => self.panels.edit_text.clone(),
            _ => String::new(),
        };
        let facts = live::Facts {
            minimized,
            focused,
            held: &held,
            locate: &locate,
        };
        match live::window_work(&mut self.ctl, &request.call, &facts) {
            live::Work::Done(outcome) => {
                self.bridge.answer(request, outcome);
                Task::none()
            }
            live::Work::Picture(target) => {
                let request = std::sync::Arc::clone(request);
                let part = match target {
                    pdftouch_mcp::ShotTarget::Window => Task::done(None),
                    pdftouch_mcp::ShotTarget::PageArea => live::bounds_of(pages::AREA_ID),
                    pdftouch_mcp::ShotTarget::Dialog => live::bounds_of(dialog::BOX_ID),
                };
                part.then(move |part| {
                    let request = std::sync::Arc::clone(&request);
                    iced::window::latest().then(move |id| {
                        let request = std::sync::Arc::clone(&request);
                        match id {
                            Some(id) => iced::window::screenshot(id).map(move |shot| {
                                Message::Shot(std::sync::Arc::clone(&request), Some(shot), part)
                            }),
                            None => Task::done(Message::Shot(request, None, part)),
                        }
                    })
                })
            }
            live::Work::Play(messages) => {
                let tasks: Vec<Task<Message>> = messages
                    .into_iter()
                    .map(|message| self.update(message))
                    .collect();
                self.bridge
                    .answer(request, Ok(pdftouch_mcp::ToolOutput::Empty));
                Task::batch(tasks)
            }
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // while a dialog waits, the keys belong to it: Escape cancels it, shortcuts wait
        if self.dialogs.open() {
            match message {
                Message::Escape => {
                    let cancel = if self.dialogs.unsaved.is_some() {
                        DialogMessage::Unsaved(pdftouch_ui::controller::Answer::Cancel)
                    } else {
                        DialogMessage::Form(dialogform::Event::Cancel)
                    };
                    return self.update(Message::Dialog(cancel));
                }
                Message::Key(_) | Message::Arrow(..) | Message::Page(_) | Message::FormToggle => {
                    return Task::none();
                }
                _ => {}
            }
        }
        match message {
            Message::ToggleMenu(index) => {
                self.menu.open = if self.menu.open == Some(index) {
                    None
                } else {
                    Some(index)
                };
                self.menu.sub = None;
            }
            Message::HoverMenu(index) => {
                if self.menu.open.is_some() && self.menu.open != Some(index) {
                    self.menu = MenuState {
                        open: Some(index),
                        ..MenuState::default()
                    };
                }
            }
            Message::CloseMenu => self.menu = MenuState::default(),
            Message::OpenHover => {
                if !self.menu.any_open() {
                    return live::bounds_of(toolbar::OPEN_ID).map(Message::RecentAt);
                }
            }
            Message::RecentAt(open) => {
                if !self.menu.any_open() {
                    self.menu.recent = open;
                }
            }
            Message::PointerMoved(at) => {
                if let Some(open) = self.menu.recent
                    && !menu::recent_holds(&self.snapshot, open, self.window, at)
                {
                    self.menu = MenuState::default();
                }
            }
            Message::Frame(what) => {
                self.menu = MenuState::default();
                return iced::window::latest().and_then(move |id| match what {
                    titlebar::Frame::Drag => iced::window::drag(id),
                    titlebar::Frame::Minimize => iced::window::minimize(id, true),
                    titlebar::Frame::Maximize => iced::window::toggle_maximize(id),
                    titlebar::Frame::Resize(edge) => iced::window::drag_resize(id, edge),
                });
            }
            Message::Rescaled(factor) => {
                let factor = f64::from(factor);
                if factor.is_finite() && factor > 0.0 && factor != self.pages.scale {
                    self.pages.scale = factor.clamp(0.5, 4.0);
                    self.panels.set_density(self.pages.scale);
                    return self.sync();
                }
            }
            Message::OpenMenu(index) => {
                self.menu = MenuState {
                    open: Some(index),
                    ..MenuState::default()
                };
            }
            Message::OpenSub(sub) => self.menu.sub = sub,
            Message::Perform(action) => return self.perform(action),
            Message::OpenRecent(index) => return self.perform(Action::OpenRecent(index)),
            Message::SwitchDoc(index) => {
                self.menu = MenuState::default();
                self.ctl.shell.switch_to(index);
                return self.sync();
            }
            Message::CloseTab(index) => {
                self.ctl.close_tab(index);
                return self.sync();
            }
            Message::Scrolled(viewport) => {
                self.pages.scrolled(&viewport);
                // the page most in view becomes the current one (as in the earlier Slint window)
                if let Some(most) = self.pages.most_visible()
                    && self.ctl.continuous
                    && self.pointer.gesture == Gesture::Idle
                    && self.ctl.shell.selection().is_empty()
                    && self
                        .ctl
                        .shell
                        .current()
                        .is_some_and(|open| open.page != most)
                {
                    self.ctl.shell.go_page(most);
                    self.pages.seen_page = Some(most);
                }
                return self.sync();
            }
            Message::Resized(size) => {
                self.window = size;
                let ask = iced::window::latest()
                    .and_then(iced::window::is_maximized)
                    .map(move |maximized| Message::Sized(size, maximized));
                return Task::batch([self.sync(), ask]);
            }
            Message::Sized(size, maximized) => {
                // a minimized window reports no size; a full screen one is not the user's
                if size.width >= 1.0 && size.height >= 1.0 && !self.full_screen {
                    self.maximized = maximized;
                    if !maximized {
                        self.normal = size;
                    }
                }
            }
            Message::Screen(screen) => {
                if let Some(screen) = screen {
                    return self.fit_screen(screen);
                }
            }
            Message::Modifiers(keys) => {
                self.modifiers = Modifiers {
                    shift: keys.shift(),
                    ctrl: keys.control(),
                    alt: keys.alt(),
                };
                self.overlay();
            }
            Message::Page(PageMessage {
                page,
                event,
                at,
                window,
            }) => {
                if let PageEvent::Zoom(notches) = event {
                    let notches = f64::from(notches).clamp(-4.0, 4.0);
                    Pointer::zoom_by(&mut self.ctl.shell, 1.1_f64.powf(notches));
                    return self.sync();
                }
                let Some(event) = event.shared() else {
                    return Task::none();
                };
                let input = PageInput {
                    page: Some(page),
                    event,
                    at,
                    modifiers: self.modifiers,
                };
                let outcome = self.pointer.page_event(
                    &mut self.ctl.shell,
                    &mut self.cursor,
                    &mut self.coord,
                    input,
                );
                if let Some(page) = outcome.switched {
                    self.pages.seen_page = Some(page);
                }
                if outcome.menu {
                    self.menu = MenuState {
                        context: Some(window),
                        ..MenuState::default()
                    };
                }
                if outcome.changed {
                    return self.sync();
                }
                self.overlay();
            }
            Message::Key(press) => {
                let found = keymap::actions_for(press)
                    .into_iter()
                    .find(|action| self.ctl.shortcut_wanted(*action, false));
                if let Some(action) = found {
                    return self.perform(action);
                }
            }
            Message::Escape => {
                if self.menu.any_open() {
                    self.menu = MenuState::default();
                    return Task::none();
                }
                self.pointer.cancel();
                let press = Pressed {
                    key: Key::Escape,
                    ctrl: false,
                    shift: false,
                    alt: false,
                };
                return self.update(Message::Key(press));
            }
            Message::Arrow(dx, dy, shift) => {
                if let Some(frame) = PageFrame::of(&mut self.ctl.shell) {
                    Pointer::nudge(&mut self.ctl.shell, &frame, (dx, dy), shift, false);
                    return self.sync();
                }
            }
            Message::FindText(text) => self.ctl.find_text = text,
            Message::FormType(text) => {
                self.ctl.shell.form_type(text);
                if let (Some(field), Some(edit)) = (self.field.as_mut(), self.ctl.shell.form_edit())
                {
                    field.draft = edit.draft.clone();
                }
            }
            Message::FormEdit(action) => {
                if let Some(lines) = self.field_lines.as_mut() {
                    let typed = action.is_edit();
                    lines.perform(action);
                    if typed {
                        let text = lines.text();
                        self.ctl.shell.form_type(text.clone());
                        // cut to the most characters the field takes
                        if let Some(edit) = self.ctl.shell.form_edit()
                            && edit.draft.chars().count()
                                < text.replace("\r\n", "\n").chars().count()
                        {
                            *lines = lines_of(&edit.draft);
                        }
                    }
                }
            }
            Message::FormToggle => {
                if self.ctl.shell.form_toggle() {
                    return self.sync();
                }
            }
            Message::FormSubmit => {
                self.ctl.shell.form_commit();
                return self.sync();
            }
            Message::FormChoose(choice) => {
                self.ctl.shell.form_choose(choice);
                return self.sync();
            }
            Message::FindSubmit => {
                self.ctl.submit_find(false);
                return self.sync();
            }
            Message::FindSwitch(which) => {
                let options = &mut self.ctl.find_options;
                match which {
                    FindSwitch::Regex => options.regex = !options.regex,
                    FindSwitch::Case => options.match_case = !options.match_case,
                    FindSwitch::Word => options.whole_word = !options.whole_word,
                }
                if !self.ctl.find_text.trim().is_empty() {
                    self.ctl.submit_find(false);
                }
                return self.sync();
            }
            Message::PageBox(text) => {
                self.ctl.page_box = text;
                self.page_typing = true;
                self.snapshot.page_box = self.ctl.page_box.clone();
            }
            Message::PageSubmit => {
                self.ctl.submit_page_box();
                self.page_typing = false;
                return self.sync();
            }
            Message::ZoomPicked(text) => {
                if let Some(fit) = self.ctl.submit_zoom_box(&text) {
                    self.fit = Some(fit);
                }
                return self.sync();
            }
            Message::ThumbPicked(page) => {
                self.ctl.shell.go_page(page);
                return self.sync();
            }
            Message::ThumbScrolled(viewport) => {
                self.panels.scrolled(&viewport);
                return self.sync();
            }
            Message::PropClicked(line) => {
                let typing = self.panels.prop_clicked(&mut self.ctl, line);
                let task = self.sync();
                return if typing {
                    Task::batch([task, widget::operation::focus(PROP_EDIT_ID)])
                } else {
                    task
                };
            }
            Message::PropChoice(at) => {
                self.panels.prop_choice(&mut self.ctl, at);
                return self.sync();
            }
            Message::PropText(text) => self.panels.edit_text = text,
            Message::PropFinished => {
                self.panels.prop_finished(&mut self.ctl, false);
                return self.sync();
            }
            Message::Dialog(DialogMessage::Unsaved(answer)) => {
                if let Some(pdftouch_ui::controller::Dialog::Unsaved(target)) =
                    self.ctl.dialog.take()
                {
                    self.ctl.answer_unsaved(target, answer);
                }
                return self.sync();
            }
            Message::Dialog(message) => {
                if let Some(event) = self.dialogs.event(message) {
                    dialogform::handle(&mut self.ctl, event);
                    return self.sync();
                }
            }
            Message::Tick => {
                self.tick_waiting = false;
                if self.ctl.printing.is_some() {
                    self.ctl.step_print();
                }
                self.bridge.pump(&mut self.ctl);
                return self.sync();
            }
            Message::CloseRequested => {
                if self.ctl.close_requested() {
                    return self.sync(); // the Unsaved question is shown; its answer ends it
                }
                return self.leave();
            }
            Message::Dropped(path) => {
                // one event per file: wait a moment so that they are taken together
                self.dropped.push(path);
                if self.dropped.len() == 1 {
                    return Task::perform(async { std::thread::sleep(DROP_WAIT) }, |()| {
                        Message::DropEnd
                    });
                }
            }
            Message::DropEnd => {
                let files = std::mem::take(&mut self.dropped);
                self.ctl.drop_files(files);
                return self.sync();
            }
            Message::LiveWake => {
                let (any, work) = self.bridge.take_events(&mut self.ctl);
                let mut tasks = Vec::new();
                for request in work {
                    tasks.push(self.window_work(request));
                }
                if any {
                    tasks.push(self.sync());
                }
                return Task::batch(tasks);
            }
            Message::Asked(request, minimized) => {
                // `ui_state` names the box with the keyboard; `type_text` types into it
                if matches!(
                    request.call,
                    pdftouch_mcp::WindowCall::UiState | pdftouch_mcp::WindowCall::TypeText(_)
                ) {
                    // a box of a dialog says so itself; the others are asked of iced
                    if self.dialogs.has_focus_field() {
                        let field = Some(pdftouch_mcp::FocusedField::DialogField);
                        return self.window_call(&request, minimized, field);
                    }
                    let editing = self.panels.editing();
                    return live::focus_probe().map(move |field| {
                        let field = field.filter(|_| {
                            editing || field != Some(pdftouch_mcp::FocusedField::PropertyEdit)
                        });
                        Message::Focused(std::sync::Arc::clone(&request), minimized, field)
                    });
                }
                return self.window_call(&request, minimized, None);
            }
            Message::Focused(request, minimized, focused) => {
                return self.window_call(&request, minimized, focused);
            }
            Message::Shot(request, shot, part) => {
                let (max_px, target) = match &request.call {
                    pdftouch_mcp::WindowCall::Screenshot(args) => (args.max_px, args.target),
                    _ => (None, pdftouch_mcp::ShotTarget::Window),
                };
                let outcome = match shot {
                    Some(shot) => live::picture_of(&shot, max_px, target, part),
                    None => Err(pdftouch_mcp::ToolError::new(
                        pdftouch_mcp::ErrorCode::Internal,
                        "the window could not be drawn",
                        "try again",
                    )),
                };
                self.bridge.answer(&request, outcome);
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(|event, status, _| match event {
                _ if status == event::Status::Captured => None,
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(keys)) => {
                    Some(Message::Modifiers(keys))
                }
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    key_message(key.as_ref(), modifiers)
                }
                _ => None,
            }),
            // the person's own input, for live mode's "the user is at work" rule (virtual input is
            // played as messages and never comes through here)
            event::listen_with(|event, _, _| {
                if matches!(
                    event,
                    iced::Event::Mouse(
                        mouse::Event::CursorMoved { .. }
                            | mouse::Event::ButtonPressed(_)
                            | mouse::Event::WheelScrolled { .. }
                    ) | iced::Event::Keyboard(keyboard::Event::KeyPressed { .. })
                ) {
                    live::note_user_input();
                }
                None
            }),
            iced::window::resize_events().map(|(_, size)| Message::Resized(size)),
            iced::window::events().filter_map(|(_, event)| match event {
                iced::window::Event::Rescaled(factor) => Some(Message::Rescaled(factor)),
                iced::window::Event::FileDropped(path) => Some(Message::Dropped(path)),
                _ => None,
            }),
            // the list of recent files closes when the pointer leaves it
            if self.menu.recent.is_some() {
                event::listen_with(|event, _, _| match event {
                    iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                        Some(Message::PointerMoved(position))
                    }
                    iced::Event::Mouse(mouse::Event::CursorLeft) => {
                        Some(Message::PointerMoved(iced::Point::new(-1.0, -1.0)))
                    }
                    _ => None,
                })
            } else {
                Subscription::none()
            },
            Subscription::run(live::wakes).map(|()| Message::LiveWake),
            iced::window::close_requests().map(|_| Message::CloseRequested),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let palette = self.ctl.theme.colors;
        let kind = self.ctl.theme.kind;
        let lift = palette.icon_lift;
        let snapshot = &self.snapshot;

        let layers = pages::Layers {
            marks: &self.marks,
            others: &self.other_marks,
            field: self.field.as_ref(),
            lines: self.field_lines.as_ref(),
            on_edit: Message::FormEdit,
            on_escape: Message::Escape,
            on_type: Message::FormType,
            on_submit: Message::FormSubmit,
            on_choose: Message::FormChoose,
        };
        let page = self.pages.view(
            layers,
            self.cursor,
            self.modifiers.ctrl,
            kind == ThemeKind::Dark,
            Message::Scrolled,
            Message::Page,
        );
        let mut body = row![];
        if self.props_shown() {
            body = body.push(self.panels.props_view(palette));
        }
        body = body.push(page);
        if self.thumbs_shown() {
            body = body.push(self.panels.thumbs_view(palette));
        }

        let find = FindBox {
            text: &self.ctl.find_text,
            options: [
                self.ctl.find_options.regex,
                self.ctl.find_options.match_case,
                self.ctl.find_options.whole_word,
            ],
        };
        let title = |blocked| {
            let state = titlebar::State {
                width: self.window.width,
                maximized: self.maximized,
                ai_connected: self.ctl.ai_connected,
                blocked,
            };
            titlebar::view(snapshot, state, &self.icons, palette, lift)
        };
        let listed = !snapshot.tabs.is_empty();
        let mut main = column![title(false), menu::bar(self.menu, palette)];
        main = main.push(toolbar::view(
            snapshot,
            &self.icons,
            palette,
            kind,
            lift,
            &find,
        ));
        let middle: Element<'_, Message> = if listed && snapshot.tabs_vertical {
            row![tabs::list(snapshot, &self.icons, palette, lift), body].into()
        } else {
            body.into()
        };
        let main = main
            .push(container(middle).height(Length::Fill))
            .push(status::view(
                snapshot,
                self.ctl.shell.status(),
                &self.coord,
                &self.icons,
                palette,
                lift,
            ));
        let main = container(main).style(look::panel(palette, None));

        let mut layers = stack![main];
        if let Some(layer) = menu::layer(snapshot, self.menu, &self.icons, palette, lift) {
            layers = layers.push(layer);
        }
        if let Some(layer) =
            menu::context_layer(snapshot, self.menu, self.window, &self.icons, palette, lift)
        {
            layers = layers.push(layer);
        }
        if let Some(layer) =
            menu::recent_layer(snapshot, self.menu, self.window, &self.icons, palette, lift)
        {
            layers = layers.push(layer);
        }
        if let Some(shown) = self.dialogs.view(palette) {
            layers = layers.push(shown.map(Message::Dialog));
            // over the dialog's shade: the window can still be moved and closed
            layers = layers.push(column![title(true)]);
        }
        if !self.maximized && !self.full_screen {
            layers = layers.push(titlebar::resize_edges());
        }
        layers.into()
    }

    fn theme(&self) -> Theme {
        look::theme(self.ctl.theme.kind, self.ctl.theme.colors)
    }

    fn title(&self) -> String {
        // "- AI connected" while the assistant's bridge is connected, as in the earlier Slint window
        self.ctl.window_title()
    }
}

/// The text of a form field of several lines, with the cursor at its end.
fn lines_of(text: &str) -> text_editor::Content {
    let mut lines = text_editor::Content::with_text(text);
    lines.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    lines
}

/// The message a key press stands for (real presses and live mode's virtual ones alike).
fn key_message(key: keyboard::Key<&str>, modifiers: keyboard::Modifiers) -> Option<Message> {
    use keyboard::key::Named;
    let shift = modifiers.shift();
    let plain = !modifiers.control() && !modifiers.alt();
    match key.clone() {
        keyboard::Key::Named(Named::Escape) => Some(Message::Escape),
        keyboard::Key::Named(Named::Space) if plain && !shift => Some(Message::FormToggle),
        keyboard::Key::Named(Named::ArrowLeft) if plain => Some(Message::Arrow(-1.0, 0.0, shift)),
        keyboard::Key::Named(Named::ArrowRight) if plain => Some(Message::Arrow(1.0, 0.0, shift)),
        keyboard::Key::Named(Named::ArrowUp) if plain => Some(Message::Arrow(0.0, -1.0, shift)),
        keyboard::Key::Named(Named::ArrowDown) if plain => Some(Message::Arrow(0.0, 1.0, shift)),
        // Alt and a menu's underlined letter opens that menu
        keyboard::Key::Character(letter) if modifiers.alt() && !modifiers.control() => {
            let mut chars = letter.chars();
            match (chars.next(), chars.next()) {
                (Some(first), None) => pdftouch_ui::menu::menu_for_mnemonic(first)
                    .map(Message::OpenMenu)
                    .or_else(|| pressed(key.clone(), modifiers).map(Message::Key)),
                _ => pressed(key.clone(), modifiers).map(Message::Key),
            }
        }
        other => pressed(other, modifiers).map(Message::Key),
    }
}

/// A key press as a shortcut sees it, if a command could use the key.
fn pressed(key: keyboard::Key<&str>, modifiers: keyboard::Modifiers) -> Option<Pressed> {
    use keyboard::key::Named;
    let key = match key {
        keyboard::Key::Character(text) => keymap::key_of(text)?,
        keyboard::Key::Named(named) => match named {
            Named::Delete => Key::Delete,
            Named::Home => Key::Home,
            Named::End => Key::End,
            Named::PageUp => Key::PageUp,
            Named::PageDown => Key::PageDown,
            Named::Tab => Key::Tab,
            Named::F1 => Key::F1,
            Named::F2 => Key::F2,
            Named::F3 => Key::F3,
            Named::F4 => Key::F4,
            Named::F11 => Key::F11,
            _ => return None,
        },
        keyboard::Key::Unidentified => return None,
    };
    Some(Pressed {
        key,
        ctrl: modifiers.control(),
        shift: modifiers.shift(),
        alt: modifiers.alt(),
    })
}

/// The window as it was last closed, or the first one.
fn saved_window(store: &Store) -> WindowState {
    store.window().unwrap_or(WindowState::FIRST)
}

/// How the window is opened.
fn window_settings(saved: WindowState) -> iced::window::Settings {
    iced::window::Settings {
        size: Size::new(saved.width, saved.height),
        maximized: saved.maximized,
        icon: appicon::window_icon(),
        // the title bar is the window's own (titlebar.rs), with the tabs in it
        decorations: false,
        platform_specific: iced::window::settings::PlatformSpecific {
            undecorated_shadow: true,
            ..Default::default()
        },
        // closing is the program's own decision (unsaved work), see Message::CloseRequested
        exit_on_close_request: false,
        ..iced::window::Settings::default()
    }
}

fn main() -> iced::Result {
    pdftouch_ui::filedialog::install(&filedialog::Native);
    // a path on the command line opens that file
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let saved = saved_window(&Store::open());
    let start = move || App::new(files.clone(), Store::open());
    let result = iced::application(start, App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .default_font(FONT)
        .window(window_settings(saved))
        .run();
    // the window is gone: end the process now, whatever thread (the live pipe's listener
    // waiting for a bridge, a file dialog) is still about, so no windowless process stays
    std::process::exit(i32::from(result.is_err()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyboard::key::Named;

    /// The key iced reports for `key`, without modifiers.
    fn iced_key(key: Key) -> keyboard::Key {
        let named = match key {
            Key::Delete => Named::Delete,
            Key::Home => Named::Home,
            Key::End => Named::End,
            Key::PageUp => Named::PageUp,
            Key::PageDown => Named::PageDown,
            Key::Tab => Named::Tab,
            Key::Escape => Named::Escape,
            Key::F1 => Named::F1,
            Key::F2 => Named::F2,
            Key::F3 => Named::F3,
            Key::F4 => Named::F4,
            Key::F11 => Named::F11,
            other => {
                return keyboard::Key::Character(other.label().to_lowercase().into());
            }
        };
        keyboard::Key::Named(named)
    }

    /// Every shortcut of the table (the one Help > Shortcuts shows) reaches its command.
    #[test]
    fn every_shortcut_reaches_its_action() {
        for action in Action::all() {
            for chord in action.shortcuts() {
                if chord.key == Key::Escape {
                    // Escape is its own message, forwarded as this press
                    continue;
                }
                let mut modifiers = keyboard::Modifiers::empty();
                modifiers.set(keyboard::Modifiers::CTRL, chord.ctrl);
                modifiers.set(keyboard::Modifiers::SHIFT, chord.shift);
                modifiers.set(keyboard::Modifiers::ALT, chord.alt);
                let key = iced_key(chord.key);
                let press = pressed(key.as_ref(), modifiers);
                let found = press.map(keymap::actions_for).unwrap_or_default();
                assert!(found.contains(&action), "{action:?} {chord:?}");
            }
        }
    }
}
