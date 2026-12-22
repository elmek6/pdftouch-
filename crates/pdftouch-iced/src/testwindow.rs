//! The window without a window: the program's own `update` and `view`, with the tasks iced
//! would carry out (focus, scrolling, the window's picture) carried out here on iced's software
//! renderer. No window opens, and neither the screen nor the real mouse is touched.

mod form;
mod live_mode;
mod pictures;
mod window;

use std::collections::VecDeque;

use iced::advanced::widget::operation::{Operation, Outcome};
use iced::futures::executor::block_on_stream;
use iced::window::Screenshot;
use iced::{Pixels, Size, Task};
use iced_runtime::Action;
use iced_runtime::user_interface::{Cache, UserInterface};
use iced_runtime::window::Action as WindowAction;
use pdftouch_ui::controller::Controller;
use pdftouch_ui::store::Store;

use crate::headless::{self, Picture};
use crate::{App, Message, look};

/// Ticks one call may run: a question that waits for the user asks for ticks for ever.
const MAX_TICKS: usize = 60;

struct TestWindow {
    app: App,
    renderer: iced::Renderer,
    /// Widget state (focus, scroll places), kept between drawings as iced keeps it.
    cache: Cache,
    id: iced::window::Id,
    /// What the pretend window says of itself, and what the program did to it.
    screen: Option<Size>,
    maximized: bool,
    resized: Vec<Size>,
    exited: bool,
}

impl TestWindow {
    /// A window of this size over a controller that remembers nothing between runs.
    fn new(width: f32, height: f32) -> Self {
        let mut window = Self::over(Store::in_memory(), None);
        window.send(Message::Resized(Size::new(width, height)));
        window
    }

    /// The window as it starts with these settings, on a screen of this size.
    fn over(store: Store, screen: Option<Size>) -> Self {
        let maximized = store.window().is_some_and(|saved| saved.maximized);
        let mut ctl = Controller::new(store);
        // no real HTTP gate in a test
        ctl.ai_access = false;
        let (app, task) = App::with(ctl);
        let tiny = iced_tiny_skia::Renderer::new(crate::FONT, Pixels(16.0));
        let mut window = Self {
            app,
            renderer: iced_renderer::fallback::Renderer::Secondary(tiny),
            cache: Cache::new(),
            id: iced::window::Id::unique(),
            screen,
            maximized,
            resized: Vec::new(),
            exited: false,
        };
        window.run(task);
        window
    }

    /// Give the window a message and carry out everything that follows from it.
    fn send(&mut self, message: Message) {
        let task = self.app.update(message);
        self.run(task);
    }

    /// Work on the controller (open a file, run a command), then write the window again.
    fn with(&mut self, work: impl FnOnce(&mut Controller)) {
        work(&mut self.app.ctl);
        let task = self.app.sync();
        self.run(task);
    }

    fn run(&mut self, task: Task<Message>) {
        let mut queue = VecDeque::from([task]);
        let mut ticks = 0;
        while let Some(task) = queue.pop_front() {
            let Some(stream) = iced_runtime::task::into_stream(task) else {
                continue;
            };
            for action in block_on_stream(stream) {
                match action {
                    Action::Output(Message::Tick) if ticks >= MAX_TICKS => {
                        self.app.tick_waiting = false;
                    }
                    Action::Output(message) => {
                        ticks += usize::from(matches!(message, Message::Tick));
                        queue.push_back(self.app.update(message));
                    }
                    Action::Widget(operation) => self.operate(operation),
                    Action::Window(action) => self.window_action(action),
                    Action::Exit => self.exited = true,
                    _ => {}
                }
            }
        }
    }

    fn operate(&mut self, mut operation: Box<dyn Operation>) {
        let cache = std::mem::take(&mut self.cache);
        let mut interface =
            UserInterface::build(self.app.view(), self.app.window, cache, &mut self.renderer);
        loop {
            interface.operate(&self.renderer, operation.as_mut());
            match operation.finish() {
                Outcome::Chain(next) => operation = next,
                _ => break,
            }
        }
        self.cache = interface.into_cache();
    }

    fn window_action(&mut self, action: WindowAction) {
        match action {
            WindowAction::GetLatest(reply) | WindowAction::GetOldest(reply) => {
                let _ = reply.send(Some(self.id));
            }
            WindowAction::GetMinimized(_, reply) => {
                let _ = reply.send(Some(false));
            }
            WindowAction::GetSize(_, reply) => {
                let _ = reply.send(self.app.window);
            }
            WindowAction::GetMaximized(_, reply) => {
                let _ = reply.send(self.maximized);
            }
            WindowAction::GetMonitorSize(_, reply) => {
                let _ = reply.send(self.screen);
            }
            WindowAction::Resize(_, size) => self.resized.push(size),
            WindowAction::Maximize(_, maximized) => self.maximized = maximized,
            WindowAction::GetScaleFactor(_, reply) => {
                let _ = reply.send(1.0);
            }
            WindowAction::Screenshot(_, reply) => {
                let picture = self.picture();
                let size = Size::new(picture.width, picture.height);
                let _ = reply.send(Screenshot::new(picture.rgba, size, 1.0));
            }
            _ => {}
        }
    }

    /// The window as it is now.
    fn picture(&mut self) -> Picture {
        let theme = self.app.theme();
        let ground = look::color(self.app.ctl.theme.colors.window);
        let size = self.app.window;
        let cache = std::mem::take(&mut self.cache);
        let mut interface = UserInterface::build(self.app.view(), size, cache, &mut self.renderer);
        // widgets learn how to look from a redraw
        let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(
            iced::time::Instant::now(),
        ));
        let mut messages = Vec::new();
        let _ = interface.update(
            &[redraw],
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        let picture = headless::paint(
            &mut interface,
            &mut self.renderer,
            size,
            1.0,
            &theme,
            ground,
        );
        self.cache = interface.into_cache();
        picture.expect("the window can be drawn")
    }
}
