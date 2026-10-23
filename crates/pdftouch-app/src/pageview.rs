//! The page on screen: the bitmap as an `egui` texture, the selection drawn over it, and the
//! pointer turned into select, move and resize.
//!
//! Every number comes from [`crate::view`]; this module only keeps what lives between
//! frames (the texture, the gesture in progress) and paints. Positions are kept in *view
//! pixels* — the page's top-left corner is the origin — so a screen position is converted
//! once, on the way in.

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, CursorIcon, Pos2, Rect as ScreenRect, Sense, Shape,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2, pos2, vec2,
};
use pdftouch_doc::PageVersion;

use crate::gesture::{Cursor, Overlay, PageFrame, Pointer};
use crate::shell::{Shell, Tool};
use crate::view::{self, HANDLE, Modifiers, Point, Rect, ResizeCursor};

/// The space around the page, in points.
const MARGIN: f32 = 24.0;
/// The accent colour of selection boxes and handles.
const ACCENT: Color32 = Color32::from_rgb(0, 120, 215);

pub use crate::view::Fit;

/// The texture of the page, with what it was drawn from.
struct Drawn {
    key: (u64, PageVersion, usize, u64, u32),
    texture: TextureHandle,
}

/// The page view's state between frames.
pub struct PageView {
    drawn: Option<Drawn>,
    pointer: Pointer,
    /// Where the page's top-left corner was on screen in the last frame.
    origin: Pos2,
    /// A Fit command waiting for the window's size.
    pub fit: Option<Fit>,
}

impl Default for PageView {
    fn default() -> Self {
        Self::new()
    }
}

impl PageView {
    /// A view with nothing drawn yet.
    pub fn new() -> Self {
        Self {
            drawn: None,
            pointer: Pointer::new(),
            origin: Pos2::ZERO,
            fit: None,
        }
    }

    /// Where the page's top-left corner was on screen in the last frame, in points.
    pub fn origin(&self) -> Pos2 {
        self.origin
    }

    /// Give up what the pointer was doing (Escape, a page change).
    pub fn cancel(&mut self) {
        self.pointer.cancel();
    }

    /// Draw the current page and handle the pointer on it.
    ///
    /// Gives back the response of the page area, so the window can hang the right-click
    /// menu on it.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell) -> Option<egui::Response> {
        let facts = shell.facts()?;
        let open_id = shell.current().map(|open| open.document.id());
        let room = ui.available_size();
        if let Some(fit) = self.fit.take()
            && let Some(zoom) = view::zoom_fitting(
                facts.size,
                (
                    f64::from(room.x - 2.0 * MARGIN - 16.0),
                    f64::from(room.y - 2.0 * MARGIN),
                ),
                fit == Fit::Width,
            )
        {
            shell.set_zoom(zoom);
        }
        let frame = PageFrame::of(shell)?;
        let zoom = frame.zoom;

        let page_size = vec2(
            (frame.facts.size.0 * zoom).ceil() as f32,
            (frame.facts.size.1 * zoom).ceil() as f32,
        );
        let ppp = ui.ctx().pixels_per_point();
        let key = open_id.and_then(|id| {
            let open = shell.current()?;
            Some((
                id.0,
                open.document.page_version(frame.facts.index),
                frame.facts.index,
                zoom.to_bits(),
                ppp.to_bits(),
            ))
        });
        if let Some(key) = key
            && self.drawn.as_ref().map(|drawn| drawn.key) != Some(key)
        {
            // a texture cannot be larger than the graphics card allows: past that the page
            // is drawn smaller and stretched
            let side = ui.input(|input| input.max_texture_side) as f64;
            let longest = frame.facts.size.0.max(frame.facts.size.1).max(1.0);
            let scale = (zoom * f64::from(ppp)).min(side / longest);
            self.drawn = Self::draw_texture(ui.ctx(), shell, scale, key);
        }

        let mut origin = Pos2::ZERO;
        let mut response = None;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_source(egui::scroll_area::ScrollSource::NONE)
            .show(ui, |ui| {
                let outer = vec2(
                    (page_size.x + 2.0 * MARGIN).max(ui.available_width()),
                    (page_size.y + 2.0 * MARGIN).max(ui.available_height()),
                );
                let (area, answer) = ui.allocate_exact_size(outer, Sense::click_and_drag());
                let left = area.left() + ((area.width() - page_size.x) / 2.0).max(MARGIN);
                origin = pos2(left, area.top() + MARGIN);
                response = Some(answer);
            });
        let response = response?;
        let page_rect = ScreenRect::from_min_size(origin, page_size);
        self.origin = origin;

        let modifiers = ui.input(|input| {
            let held = input.modifiers;
            Modifiers {
                shift: held.shift,
                ctrl: held.ctrl || held.command,
                alt: held.alt,
            }
        });
        let to_view = |at: Pos2| Point::new(f64::from(at.x - origin.x), f64::from(at.y - origin.y));
        self.pointer(ui, shell, &frame, &response, modifiers, &to_view);
        self.nudge(ui, shell, &frame);
        self.wheel(ui, shell, &response);

        let painter = ui.painter_at(response.rect);
        let overlay = self.pointer_state().overlay(&frame, modifiers);
        self.paint(&painter, &frame, &overlay, page_rect, origin);
        Some(response)
    }

    /// The pointer's state, for the tests and the painting.
    pub fn pointer_state(&self) -> &Pointer {
        &self.pointer
    }

    /// Render the page and put it in a texture.
    fn draw_texture(
        ctx: &egui::Context,
        shell: &mut Shell,
        scale: f64,
        key: (u64, PageVersion, usize, u64, u32),
    ) -> Option<Drawn> {
        let bitmap = shell.render(scale)?;
        let mut rgb = Vec::with_capacity(bitmap.width * bitmap.height * 3);
        for row in 0..bitmap.height {
            let line = bitmap
                .data
                .get(row * bitmap.stride..row * bitmap.stride + bitmap.width * 3)?;
            // the renderer already gives red, green, blue (see the viewer's own test)
            rgb.extend_from_slice(line);
        }
        let image = ColorImage::from_rgb([bitmap.width, bitmap.height], &rgb);
        let texture = ctx.load_texture("page", image, TextureOptions::LINEAR);
        Some(Drawn { key, texture })
    }

    // ------------------------------------------------------------------ the pointer

    /// Turn what the mouse did this frame into pointer events.
    fn pointer(
        &mut self,
        ui: &egui::Ui,
        shell: &mut Shell,
        frame: &PageFrame,
        response: &egui::Response,
        modifiers: Modifiers,
        to_view: &dyn Fn(Pos2) -> Point,
    ) {
        let editable = frame.facts.editable;
        if let Some(at) = response.hover_pos() {
            let active = self.pointer.hover_wanted(frame);
            if let Some(shape) = self.pointer.hover_at(frame, to_view(at), active) {
                ui.ctx().set_cursor_icon(cursor(shape));
            }
        } else {
            self.pointer.leave();
        }
        if !editable {
            self.pointer.cancel();
            return;
        }
        let here = response.interact_pointer_pos().map(to_view);
        let started = response.drag_started_by(egui::PointerButton::Primary);
        let press_origin = || {
            ui.input(|input| input.pointer.press_origin())
                .map(to_view)
                .or(here)
        };
        if frame.tool != Tool::Select {
            if response.hover_pos().is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if response.clicked_by(egui::PointerButton::Primary)
                && let Some(at) = here
            {
                Pointer::tool_click(shell, frame, at);
            }
            if started && let Some(start) = press_origin() {
                self.pointer.draw_start(frame, start);
            }
            if response.dragged_by(egui::PointerButton::Primary)
                && let Some(at) = here
            {
                self.pointer.drag_to(at);
            }
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                self.pointer.release(shell, frame, Modifiers::default());
            }
            return;
        }

        if started {
            if let Some(start) = press_origin() {
                self.pointer.press(shell, frame, start, modifiers);
            }
        } else if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(at) = here {
                self.pointer.click(shell, frame, at, modifiers);
            }
        } else if response.secondary_clicked()
            && let Some(at) = here
        {
            Pointer::secondary_click(shell, frame, at);
        }

        if response.double_clicked_by(egui::PointerButton::Primary) {
            Pointer::double_click(shell, frame);
        }

        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(at) = here
            && let Some(shape) = self.pointer.drag_to(at)
        {
            ui.ctx().set_cursor_icon(cursor(shape));
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.pointer.release(shell, frame, modifiers);
        }
    }

    /// The arrow keys move the selection by a point (ten with Shift).
    fn nudge(&mut self, ui: &egui::Ui, shell: &mut Shell, frame: &PageFrame) {
        let (step, shift) = ui.input(|input| {
            let mut step = (0.0, 0.0);
            if input.key_pressed(egui::Key::ArrowLeft) {
                step.0 = -1.0;
            }
            if input.key_pressed(egui::Key::ArrowRight) {
                step.0 = 1.0;
            }
            if input.key_pressed(egui::Key::ArrowUp) {
                step.1 = -1.0;
            }
            if input.key_pressed(egui::Key::ArrowDown) {
                step.1 = 1.0;
            }
            (step, input.modifiers.shift)
        });
        Pointer::nudge(shell, frame, step, shift, ui.ctx().wants_keyboard_input());
    }

    /// Ctrl + wheel (or a pinch) zooms.
    fn wheel(&mut self, ui: &egui::Ui, shell: &mut Shell, response: &egui::Response) {
        if response.hovered() {
            Pointer::zoom_by(shell, f64::from(ui.input(|input| input.zoom_delta())));
        }
    }

    // ------------------------------------------------------------------ painting

    fn paint(
        &self,
        painter: &egui::Painter,
        frame: &PageFrame,
        overlay: &Overlay,
        page_rect: ScreenRect,
        origin: Pos2,
    ) {
        painter.rect_filled(
            page_rect.translate(vec2(2.0, 3.0)),
            CornerRadius::ZERO,
            Color32::from_black_alpha(40),
        );
        match &self.drawn {
            Some(drawn) => {
                painter.image(
                    drawn.texture.id(),
                    page_rect,
                    ScreenRect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(page_rect, CornerRadius::ZERO, Color32::WHITE);
            }
        }
        if let Some(trouble) = &frame.facts.error {
            painter.text(
                page_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("This page cannot be shown ({trouble})."),
                egui::FontId::proportional(14.0),
                Color32::from_rgb(160, 40, 40),
            );
        }
        let on_screen = |rect: Rect| {
            ScreenRect::from_min_max(
                pos2(rect.left as f32 + origin.x, rect.top as f32 + origin.y),
                pos2(rect.right as f32 + origin.x, rect.bottom as f32 + origin.y),
            )
        };
        let at = |point: Point| pos2(point.x as f32 + origin.x, point.y as f32 + origin.y);
        for (current, rect) in &overlay.finds {
            let fill = if *current {
                Color32::from_rgba_unmultiplied(255, 150, 0, 120)
            } else {
                Color32::from_rgba_unmultiplied(255, 230, 0, 90)
            };
            painter.rect_filled(on_screen(*rect), CornerRadius::ZERO, fill);
        }
        if !frame.facts.editable {
            return;
        }
        let dashed = Stroke::new(1.0_f32, ACCENT);
        let outline = |rect: ScreenRect, stroke: Stroke| {
            let corners = [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ];
            Shape::dashed_line(&corners, stroke, 4.0, 3.0)
        };

        if let Some(rect) = overlay.hover {
            painter.extend(outline(
                on_screen(rect),
                Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.6)),
            ));
        }

        let uv_of = |rect: ScreenRect| {
            let size = page_rect.size();
            ScreenRect::from_min_max(
                pos2(
                    (rect.left() - origin.x) / size.x,
                    (rect.top() - origin.y) / size.y,
                ),
                pos2(
                    (rect.right() - origin.x) / size.x,
                    (rect.bottom() - origin.y) / size.y,
                ),
            )
        };
        let ghost = |source: ScreenRect, target: ScreenRect| {
            if let Some(drawn) = &self.drawn {
                painter.image(
                    drawn.texture.id(),
                    target,
                    uv_of(source),
                    Color32::WHITE.gamma_multiply(0.55),
                );
            }
        };

        if let Some((from, to)) = overlay.dragged {
            ghost(on_screen(from), on_screen(to));
        }
        for shown in &overlay.many {
            if let Some(from) = shown.ghost_from {
                ghost(on_screen(from), on_screen(shown.rect));
            }
            let screen = on_screen(shown.rect);
            painter.rect_filled(screen, CornerRadius::ZERO, ACCENT.gamma_multiply(0.08));
            painter.extend(outline(screen, Stroke::new(1.0_f32, ACCENT)));
        }
        if let Some(all) = overlay.all {
            painter.extend(outline(on_screen(all), dashed));
        }

        if let Some(single) = &overlay.single {
            if let Some((object, resized)) = single.ghost {
                ghost(on_screen(object), on_screen(resized));
            }
            let screen = on_screen(single.rect);
            painter.rect_filled(screen, CornerRadius::ZERO, ACCENT.gamma_multiply(0.11));
            painter.extend(outline(screen, dashed));
            for place in &single.handles {
                let square =
                    ScreenRect::from_center_size(at(*place), Vec2::splat(2.0 * HANDLE as f32));
                painter.rect_filled(square, CornerRadius::ZERO, ACCENT);
                painter.rect_stroke(
                    square,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
        }

        if let Some((start, to, tool)) = overlay.drawing {
            let stroke = Stroke::new(1.0_f32, Color32::BLACK);
            if tool == Tool::Line {
                painter.line_segment([at(start), at(to)], stroke);
            } else {
                painter.rect_stroke(
                    on_screen(Rect::from_corners(start, to)),
                    CornerRadius::ZERO,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }

        if let Some(band) = overlay.band {
            let band = on_screen(band);
            painter.rect_filled(band, CornerRadius::ZERO, ACCENT.gamma_multiply(0.08));
            painter.rect_stroke(
                band,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Color32::BLACK),
                StrokeKind::Inside,
            );
        }
    }
}

/// The `egui` cursor of the page's pointer shape.
fn cursor(shape: Cursor) -> CursorIcon {
    match shape {
        Cursor::Move => CursorIcon::Move,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::PointingHand => CursorIcon::PointingHand,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Resize(ResizeCursor::Vertical) => CursorIcon::ResizeVertical,
        Cursor::Resize(ResizeCursor::Horizontal) => CursorIcon::ResizeHorizontal,
        Cursor::Resize(ResizeCursor::DiagonalDown) => CursorIcon::ResizeNwSe,
        Cursor::Resize(ResizeCursor::DiagonalUp) => CursorIcon::ResizeNeSw,
    }
}
