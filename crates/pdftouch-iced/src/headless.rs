//! Window-free drawing for tests: an iced view is laid out and drawn with iced's software
//! renderer into a pixmap, which tests write as PNG files and look at. No window opens and
//! the screen is never touched.

use iced::advanced::graphics::Viewport;
use iced::advanced::{mouse, renderer};
use iced::{Color, Element, Pixels, Rectangle, Size, Theme};
use iced_runtime::user_interface::{Cache, UserInterface};

/// A drawn picture: straight RGBA, `width` * `height` pixels.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// The picture as a PNG file.
    pub fn write_png(&self, path: &std::path::Path) -> std::io::Result<()> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(&self.rgba)
            .map_err(std::io::Error::other)
    }

    /// The pixel at (x, y) as RGBA.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        let mut out = [0; 4];
        if let Some(bytes) = self.rgba.get(at..at + 4) {
            out.copy_from_slice(bytes);
        }
        out
    }
}

/// Draw `view` into a window of `size` logical pixels at `scale`, on `ground`.
pub fn draw<'a, M: 'a>(
    view: impl Into<Element<'a, M>>,
    size: Size,
    scale: f32,
    theme: &Theme,
    ground: Color,
) -> Option<Picture> {
    let tiny = iced_tiny_skia::Renderer::new(crate::FONT, Pixels(16.0));
    let mut renderer: iced::Renderer = iced_renderer::fallback::Renderer::Secondary(tiny);
    let mut interface = UserInterface::build(view, size, Cache::new(), &mut renderer);
    // Widgets such as buttons learn their status from the first redraw; without it they are
    // drawn as disabled.
    let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(
        iced::time::Instant::now(),
    ));
    let mut messages = Vec::new();
    let _ = interface.update(
        &[redraw],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut iced::advanced::clipboard::Null,
        &mut messages,
    );
    paint(&mut interface, &mut renderer, size, scale, theme, ground)
}

/// Draw an interface that is built and up to date.
pub fn paint<M>(
    interface: &mut UserInterface<'_, M, Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
    size: Size,
    scale: f32,
    theme: &Theme,
    ground: Color,
) -> Option<Picture> {
    let style = renderer::Style {
        text_color: theme.palette().text,
    };
    interface.draw(renderer, theme, &style, mouse::Cursor::Unavailable);
    let viewport = Viewport::with_physical_size(
        Size::new((size.width * scale) as u32, (size.height * scale) as u32),
        scale,
    );
    let physical = viewport.physical_size();
    let mut pixmap = tiny_skia::Pixmap::new(physical.width, physical.height)?;
    let mut mask = tiny_skia::Mask::new(physical.width, physical.height)?;
    let iced_renderer::fallback::Renderer::Secondary(tiny) = renderer else {
        return None;
    };
    tiny.draw(
        &mut pixmap.as_mut(),
        &mut mask,
        &viewport,
        &[Rectangle::with_size(size)],
        ground,
    );
    // the renderer writes blue first (for the window system); the ground is opaque, so there
    // is nothing to un-premultiply
    let mut rgba = pixmap.data().to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Picture {
        width: physical.width,
        height: physical.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{App, look, toolbar};
    use pdftouch_ui::controller::Controller;
    use pdftouch_ui::store::Store;
    use pdftouch_ui::theme::ThemeKind;

    /// Where the pictures go (outside the repository); `PDFTOUCH_PICTURES` overrides it.
    fn folder() -> std::path::PathBuf {
        let dir = std::env::var_os("PDFTOUCH_PICTURES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("pdftouch-iced-pictures"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// A window with one new A4 page, in this theme and mode.
    fn app(kind: ThemeKind, edit: bool) -> App {
        let mut ctl = Controller::new(Store::in_memory());
        ctl.theme = kind.theme();
        let _ = ctl.shell.new_sized(595.0, 842.0);
        if edit {
            ctl.shell.set_mode(pdftouch_ui::shell::Mode::Edit);
        }
        let (app, _task) = App::with(ctl);
        app
    }

    fn name(kind: ThemeKind) -> &'static str {
        match kind {
            ThemeKind::Light => "light",
            ThemeKind::Dark => "dark",
        }
    }

    fn picture<'a>(app: &'a App, view: Element<'a, crate::Message>, scale: f32) -> Picture {
        let palette = app.ctl.theme.colors;
        draw(
            view,
            Size::new(app.window.width, app.window.height),
            scale,
            &app.theme(),
            look::color(palette.window),
        )
        .expect("the picture can be drawn")
    }

    #[test]
    fn toolbars_and_windows_draw_in_both_themes() {
        let dir = folder();
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            for edit in [false, true] {
                let app = app(kind, edit);
                let mode = if edit { "edit" } else { "view" };
                let palette = app.ctl.theme.colors;
                let find = toolbar::FindBox {
                    text: "",
                    options: [false; 3],
                };
                let bar = toolbar::view(
                    &app.snapshot,
                    &app.icons,
                    palette,
                    kind,
                    palette.icon_lift,
                    &find,
                );
                let shot = {
                    let mut small = app.window;
                    small.height = 90.0;
                    draw(bar, small, 2.0, &app.theme(), look::color(palette.window))
                        .expect("the toolbar can be drawn")
                };
                shot.write_png(&dir.join(format!("toolbar_{}_{mode}.png", name(kind))))
                    .expect("the file can be written");
                let full = picture(&app, app.view(), 1.0);
                full.write_png(&dir.join(format!("window_{}_{mode}.png", name(kind))))
                    .expect("the file can be written");
                // not an empty picture
                assert_ne!(full.pixel(5, 5), full.pixel(600, 400));
            }
            // a dialog over the window
            let mut app = app(kind, false);
            app.ctl.open_new_dialog();
            let _ = app.sync();
            let shown = picture(&app, app.view(), 1.0);
            shown
                .write_png(&dir.join(format!("dialog_{}.png", name(kind))))
                .expect("the file can be written");
        }
    }
}

/// Finds containers' places by id in a laid-out interface (what live mode's crop does through
/// iced's runtime).
#[cfg(test)]
struct Probe {
    wanted: Vec<iced::widget::Id>,
    found: Vec<(iced::widget::Id, Rectangle)>,
}

#[cfg(test)]
impl iced::advanced::widget::Operation for Probe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: Rectangle) {
        if let Some(id) = id.filter(|id| self.wanted.contains(id)) {
            self.found.push((id.clone(), bounds));
        }
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;
    use crate::{App, dialog, pages};
    use pdftouch_ui::controller::Controller;
    use pdftouch_ui::store::Store;

    fn places(app: &App) -> Vec<(iced::widget::Id, Rectangle)> {
        let tiny = iced_tiny_skia::Renderer::new(crate::FONT, Pixels(16.0));
        let mut renderer: iced::Renderer = iced_renderer::fallback::Renderer::Secondary(tiny);
        let mut interface =
            UserInterface::build(app.view(), app.window, Cache::new(), &mut renderer);
        let mut probe = Probe {
            wanted: vec![pages::AREA_ID, dialog::BOX_ID],
            found: Vec::new(),
        };
        interface.operate(&renderer, &mut probe);
        probe.found
    }

    fn window(edit: bool) -> App {
        let mut ctl = Controller::new(Store::in_memory());
        let _ = ctl.shell.new_sized(595.0, 842.0);
        if edit {
            ctl.shell.set_mode(pdftouch_ui::shell::Mode::Edit);
        }
        let (app, _task) = App::with(ctl);
        app
    }

    /// The page area's corner that live mode computes is where the view really puts it, in
    /// View and Edit mode, and a window point on the page maps back into the page.
    #[test]
    fn the_page_origin_is_where_the_view_puts_the_area() {
        for edit in [false, true] {
            let app = window(edit);
            let found = places(&app);
            let area = found
                .iter()
                .find(|(id, _)| *id == pages::AREA_ID)
                .map(|(_, bounds)| *bounds)
                .expect("the page area is there");
            let (x, y) = app.page_origin();
            assert_eq!((area.x, area.y), (x, y), "edit: {edit}");
            assert!(found.iter().all(|(id, _)| *id != dialog::BOX_ID));
            // the page is centred in the strip: its middle is found at its own middle
            let middle = (
                f64::from(x) + f64::from(area.width) / 2.0,
                f64::from(y) + 60.0,
            );
            let (page, at) = app
                .pages
                .locate(middle.0 - f64::from(x), middle.1 - f64::from(y), None)
                .expect("a point on the page");
            assert_eq!(page, 0);
            assert!(at.x > 0.0 && at.y > 0.0, "{at:?}");
        }
    }

    #[test]
    fn an_open_dialog_has_a_place() {
        let mut app = window(false);
        app.ctl.open_new_dialog();
        let _ = app.sync();
        let found = places(&app);
        let boxed = found
            .iter()
            .find(|(id, _)| *id == dialog::BOX_ID)
            .map(|(_, bounds)| *bounds)
            .expect("the dialog is there");
        assert!(boxed.width > 100.0 && boxed.height > 100.0);
        assert!(boxed.x > 0.0 && boxed.y > 0.0);
    }
}
