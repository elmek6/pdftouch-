//! The iced front end of PDF Touch+ (step I2 of the iced migration): a window with the menu bar
//! of `pdftouch_ui::menu`, File > Open, page 1 of the open document and a light/dark theme.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod filedialog;

use std::path::PathBuf;

use iced::widget::{Space, button, column, container, image, row, scrollable, stack, text};
use iced::{Element, Length, Task, Theme};
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::Controller;
use pdftouch_ui::menu::{Entry, Menu};
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::store::Store;
use pdftouch_ui::theme::ThemeKind;

/// Scale of the page picture (1.0 = 72 dpi).
const PAGE_SCALE: f64 = 1.5;

/// What the window can be told.
#[derive(Debug, Clone)]
enum Message {
    /// A menu title was pressed: open (or close) that menu.
    ToggleMenu(usize),
    /// A menu line was pressed.
    Perform(Action),
}

/// The window's state.
struct App {
    ctl: Controller,
    /// The open menu, by its place in the bar.
    open_menu: Option<usize>,
    theme: ThemeKind,
    /// Page 1 of the current document.
    page: Option<image::Handle>,
}

impl App {
    fn new(files: Vec<PathBuf>) -> Self {
        let mut ctl = Controller::new(Store::open());
        ctl.open_files(files);
        let mut app = Self {
            ctl,
            open_menu: None,
            theme: ThemeKind::Light,
            page: None,
        };
        app.refresh_page();
        app
    }

    /// Render page 1 of the current document again.
    fn refresh_page(&mut self) {
        self.page = self
            .ctl
            .shell
            .render_page(0, PAGE_SCALE, true)
            .map(|bitmap| {
                let raster = Raster::of(&bitmap);
                let mut rgba = Vec::with_capacity(raster.rgb.len() / 3 * 4);
                for pixel in raster.rgb.as_chunks::<3>().0 {
                    rgba.extend_from_slice(pixel);
                    rgba.push(255);
                }
                let width = u32::try_from(raster.width).unwrap_or(1);
                let height = u32::try_from(raster.height).unwrap_or(1);
                image::Handle::from_rgba(width, height, rgba)
            });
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
                    Action::Open => {
                        self.ctl.perform(Action::Open);
                        self.refresh_page();
                    }
                    Action::Theme(kind) => self.theme = kind,
                    // TODO(I3+): wire the other commands
                    _ => {}
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let bar = row(Menu::ALL.iter().enumerate().map(|(index, menu)| {
            button(text(menu.label()))
                .style(button::text)
                .on_press(Message::ToggleMenu(index))
                .into()
        }));

        let page: Element<'_, Message> = match &self.page {
            Some(handle) => scrollable(container(image(handle.clone())).padding(12))
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            None => container(text("No document. File > Open…"))
                .center(Length::Fill)
                .into(),
        };

        let status = text(format!("Ready ✅ 📄  {}", self.ctl.shell.status()));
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

fn main() -> iced::Result {
    pdftouch_ui::filedialog::install(&filedialog::Native);
    // a path on the command line opens that file
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    iced::application(move || App::new(files.clone()), App::update, App::view)
        .title("PDF Touch+")
        .theme(App::theme)
        .run()
}
