//! The iced front end of PDF Touch+ (steps I2-I3 of the iced migration): a window with the menu
//! bar of `pdftouch_ui::menu`, File > Open, and the page view: all pages in one scrolling strip,
//! zoom, and object hover / selection / move over a canvas.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod filedialog;
mod page_view;
mod pages;

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, row, scrollable, stack, text};
use iced::{Element, Length, Size, Subscription, Task, Theme, event, keyboard};
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{Controller, Effect};
use pdftouch_ui::gesture::{Cursor, Gesture, PageFrame, Pointer};
use pdftouch_ui::marks::{self, Mark, MarkKind};
use pdftouch_ui::menu::{Entry, Menu};
use pdftouch_ui::shell::Tool;
use pdftouch_ui::store::Store;
use pdftouch_ui::theme::ThemeKind;
use pdftouch_ui::view::{self, Fit, Modifiers, Point};

use page_view::{PageEvent, PageMessage};
use pages::Pages;

/// The height of the menu bar and of the status bar, for the first size guess of the page area.
const CHROME: f32 = 70.0;

/// What the window can be told.
#[derive(Debug, Clone)]
enum Message {
    /// A menu title was pressed: open (or close) that menu.
    ToggleMenu(usize),
    /// A menu line was pressed.
    Perform(Action),
    /// The page strip was scrolled.
    Scrolled(scrollable::Viewport),
    /// The window got another size.
    Resized(Size),
    /// Shift, Ctrl or Alt went down or up.
    Modifiers(keyboard::Modifiers),
    /// The mouse did something on a page.
    Page(PageMessage),
    /// Escape.
    Escape,
    /// An arrow key (direction on each axis) with Shift held or not.
    Arrow(f64, f64, bool),
}

/// The window's state.
struct App {
    ctl: Controller,
    /// The open menu, by its place in the bar.
    open_menu: Option<usize>,
    theme: ThemeKind,
    /// The page strip: layout, pictures.
    pages: Pages,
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
}

impl App {
    fn new(files: Vec<PathBuf>) -> (Self, Task<Message>) {
        let mut ctl = Controller::new(Store::open());
        ctl.open_files(files);
        let mut app = Self {
            ctl,
            open_menu: None,
            theme: ThemeKind::Light,
            pages: Pages::new(Size::new(WINDOW.0, WINDOW.1 - CHROME)),
            pointer: Pointer::new(),
            modifiers: Modifiers::default(),
            cursor: None,
            fit: None,
            coord: String::new(),
            marks: Vec::new(),
        };
        let task = app.sync();
        (app, task)
    }

    /// Carry out what the controller asked of the window.
    fn carry_out(&mut self) {
        for effect in self.ctl.take_effects() {
            match effect {
                Effect::Fit(fit) => self.fit = Some(fit),
                Effect::CancelPointer => self.pointer.cancel(),
                // TODO(I4+): full screen, closing the window, icons
                _ => {}
            }
        }
    }

    /// A Fit command waits for the size of the page area.
    fn fit_page(&mut self) {
        if let Some(open) = self.ctl.shell.current_mut()
            && !std::mem::replace(&mut open.fitted, true)
            && self.fit.is_none()
        {
            self.fit = Some(Fit::OPENING);
        }
        let Some(fit) = self.fit.take() else { return };
        let Some(facts) = self.ctl.shell.facts() else {
            return;
        };
        let room = self.pages.room();
        if let Some(zoom) = view::zoom_fitting(facts.size, room, fit == Fit::Width) {
            self.ctl.shell.set_zoom(zoom);
            self.ctl.fitted = Some((fit, self.ctl.shell.zoom()));
        }
    }

    /// Write the page view again from what the controller says now.
    fn sync(&mut self) -> Task<Message> {
        self.carry_out();
        self.fit_page();
        let goto = self.pages.lay_out(&mut self.ctl, &mut self.pointer);
        self.overlay();
        match goto {
            Some(y) => iced::widget::operation::scroll_to(
                pages::scroll_id(),
                scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            ),
            None => Task::none(),
        }
    }

    /// What lies over the current page: hover, selection, handles, ghost.
    fn overlay(&mut self) {
        let Some(frame) = PageFrame::of(&mut self.ctl.shell) else {
            self.marks.clear();
            return;
        };
        let page = (
            frame.facts.size.0 * frame.zoom,
            frame.facts.size.1 * frame.zoom,
        );
        let what = self.pointer.overlay(&frame, self.modifiers);
        self.marks = marks::marks(&what, page);
        let ghost = self.marks.iter().any(|mark| mark.kind == MarkKind::Ghost);
        self.pages.keep_ghost(&mut self.ctl, ghost);
    }

    /// The mouse did something on `page`; true when the strip must be laid out again.
    /// This is `pointer_event` of the Slint window, for the same gestures.
    fn pointer_event(&mut self, page: usize, event: PageEvent, at: Point) -> bool {
        let shell = &mut self.ctl.shell;
        let pointer = &mut self.pointer;
        let modifiers = self.modifiers;
        // a page that is not the current one only takes the pointer when nothing is going on: a
        // click on it makes it the current one, and the click goes on there
        if let Some(current) = shell.current().map(|open| open.page)
            && page != current
        {
            let starts = matches!(
                event,
                PageEvent::Press | PageEvent::Secondary | PageEvent::Double
            );
            if !starts || pointer.gesture != Gesture::Idle {
                if pointer.gesture == Gesture::Idle {
                    pointer.leave();
                    self.cursor = None;
                }
                return false;
            }
            shell.go_page(page);
            pointer.cancel();
            pointer.leave();
            self.pages.seen_page = Some(page);
        }
        let Some(frame) = PageFrame::of(shell) else {
            return false;
        };
        let editable = frame.facts.editable;
        let selecting = frame.tool == Tool::Select;
        if !editable {
            pointer.cancel();
        }
        match event {
            PageEvent::Leave => {
                pointer.leave();
                self.coord.clear();
                false
            }
            PageEvent::Hover => {
                self.coord = view::to_page(frame.view, at)
                    .map_or_else(String::new, |(x, y)| format!("x: {x:.1}   y: {y:.1} pt"));
                let shape = if pointer.gesture == Gesture::Idle {
                    let active = pointer.hover_wanted(&frame);
                    pointer.hover_at(&frame, at, active)
                } else {
                    pointer.drag_to(at)
                };
                self.cursor = match (editable, selecting) {
                    (false, _) => None,
                    (true, false) => Some(Cursor::Crosshair),
                    (true, true) => shape,
                };
                false
            }
            PageEvent::Press if editable => {
                if selecting {
                    pointer.press(shell, &frame, at, modifiers);
                } else {
                    pointer.draw_start(&frame, at);
                }
                true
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
                true
            }
            PageEvent::Secondary if editable && selecting => {
                Pointer::secondary_click(shell, &frame, at);
                true
            }
            PageEvent::Double if editable && selecting => {
                Pointer::double_click(shell, &frame);
                true
            }
            PageEvent::Zoom(notches) => {
                let notches = f64::from(notches).clamp(-4.0, 4.0);
                Pointer::zoom_by(shell, 1.1_f64.powf(notches));
                true
            }
            _ => false,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ToggleMenu(index) => {
                self.open_menu = if self.open_menu == Some(index) {
                    None
                } else {
                    Some(index)
                };
            }
            Message::Perform(action) => {
                self.open_menu = None;
                match action {
                    Action::Theme(kind) => self.theme = kind,
                    // TODO(I4+): dialogs (`open_wanted_dialogs`) have no form yet
                    _ => {
                        self.ctl.perform(action);
                        return self.sync();
                    }
                }
            }
            Message::Scrolled(viewport) => {
                self.pages.scrolled(&viewport);
                // the page most in view becomes the current one (as in the Slint window)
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
            Message::Resized(size) => self.pages.window_resized(size, CHROME),
            Message::Modifiers(keys) => {
                self.modifiers = Modifiers {
                    shift: keys.shift(),
                    ctrl: keys.control(),
                    alt: keys.alt(),
                };
                self.overlay();
            }
            Message::Page(PageMessage { page, event, at }) => {
                let relayout = self.pointer_event(page, event, at);
                if relayout {
                    return self.sync();
                }
                self.overlay();
            }
            Message::Escape => {
                self.pointer.cancel();
                self.overlay();
            }
            Message::Arrow(dx, dy, shift) => {
                if let Some(frame) = PageFrame::of(&mut self.ctl.shell) {
                    Pointer::nudge(&mut self.ctl.shell, &frame, (dx, dy), shift, false);
                    return self.sync();
                }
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
                    use keyboard::key::Named;
                    let shift = modifiers.shift();
                    match key.as_ref() {
                        keyboard::Key::Named(Named::Escape) => Some(Message::Escape),
                        keyboard::Key::Named(Named::ArrowLeft) => {
                            Some(Message::Arrow(-1.0, 0.0, shift))
                        }
                        keyboard::Key::Named(Named::ArrowRight) => {
                            Some(Message::Arrow(1.0, 0.0, shift))
                        }
                        keyboard::Key::Named(Named::ArrowUp) => {
                            Some(Message::Arrow(0.0, -1.0, shift))
                        }
                        keyboard::Key::Named(Named::ArrowDown) => {
                            Some(Message::Arrow(0.0, 1.0, shift))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }),
            iced::window::resize_events().map(|(_, size)| Message::Resized(size)),
        ])
    }

    fn view(&self) -> Element<'_, Message> {
        let bar = row(Menu::ALL.iter().enumerate().map(|(index, menu)| {
            button(text(menu.label()))
                .style(button::text)
                .on_press(Message::ToggleMenu(index))
                .into()
        }));

        let page = self.pages.view(
            &self.marks,
            self.cursor,
            self.modifiers.ctrl,
            self.theme == ThemeKind::Dark,
            Message::Scrolled,
            Message::Page,
        );

        let status = text(format!(
            "Ready ✅ 📄  {}   {}",
            self.ctl.shell.status(),
            self.coord
        ));
        let body = column![bar, page, container(status).padding(4)];

        match self
            .open_menu
            .and_then(|index| Some((index, *Menu::ALL.get(index)?)))
        {
            Some((index, menu)) => {
                let dropdown = container(column(menu_lines(menu.entries(), 0)))
                    .padding(4)
                    .style(container::bordered_box);
                // shift the dropdown under its title (rough: titles are about 64 px apart)
                let shift = f32::from(u16::try_from(index).unwrap_or(0)) * 64.0;
                let overlay = column![
                    Space::new().height(32),
                    row![Space::new().width(shift), dropdown]
                ];
                stack![body, overlay].into()
            }
            None => body.into(),
        }
    }

    fn theme(&self) -> Theme {
        match self.theme {
            ThemeKind::Light => Theme::Light,
            ThemeKind::Dark => Theme::Dark,
        }
    }
}

/// The lines of a menu; a submenu's lines follow its title, indented.
fn menu_lines(entries: &[Entry], depth: usize) -> Vec<Element<'static, Message>> {
    let indent = "    ".repeat(depth);
    let mut lines = Vec::new();
    for entry in entries {
        match entry {
            Entry::Command(action) => lines.push(
                button(text(format!("{indent}{}", action.label())))
                    .style(button::text)
                    .width(Length::Fixed(240.0))
                    .on_press(Message::Perform(*action))
                    .into(),
            ),
            Entry::Separator => lines.push(text("────────────").into()),
            Entry::Submenu(submenu) => {
                lines.push(text(format!("{indent}{} ▸", submenu.label())).into());
                lines.extend(menu_lines(submenu.entries(), depth + 1));
            }
        }
    }
    lines
}

/// The first size of the window.
const WINDOW: (f32, f32) = (1100.0, 800.0);

fn main() -> iced::Result {
    pdftouch_ui::filedialog::install(&filedialog::Native);
    // a path on the command line opens that file
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    iced::application(move || App::new(files.clone()), App::update, App::view)
        .title("PDF Touch+")
        .theme(App::theme)
        .subscription(App::subscription)
        .window_size(Size::new(WINDOW.0, WINDOW.1))
        .run()
}
