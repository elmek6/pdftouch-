//! The page on screen: the bitmap as an `egui` texture, the selection drawn over it, and the
//! pointer turned into select, move and resize.
//!
//! Every number comes from [`crate::view`]; this module only keeps what lives between
//! frames (the texture, the gesture in progress) and paints. Positions are kept in *view
//! pixels* — the page's top-left corner is the origin — so a screen position is converted
//! once, on the way in.

use std::collections::BTreeSet;

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, CursorIcon, Pos2, Rect as ScreenRect, Sense, Shape,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2, pos2, vec2,
};
use pdftouch_core::insert::Point as PagePoint;
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;
use pdftouch_doc::PageVersion;

use crate::shell::{PageFacts, Shell, Tool};
use crate::view::{
    self, DRAG_THRESHOLD, HANDLE, Handle, Modifiers, Objects, Point, Rect, ResizeCursor,
};

/// The space around the page, in points.
const MARGIN: f32 = 24.0;
/// How far the keyboard nudges a selected object, in points; Shift makes it ten times that.
const NUDGE: f64 = 1.0;
/// The shortest drag that draws a line or a rectangle, in pixels.
const MIN_DRAW: f64 = 3.0;
/// The accent colour of selection boxes and handles.
const ACCENT: Color32 = Color32::from_rgb(0, 120, 215);

/// What a Fit command asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// The page as wide as the window.
    Width,
    /// The whole page inside the window.
    Page,
}

/// What the pointer is doing with the page.
#[derive(Debug, Clone, PartialEq)]
enum Gesture {
    /// Nothing.
    Idle,
    /// Dragging the selected object(s).
    Move { start: Point, to: Option<Point> },
    /// Dragging a handle of the selected object.
    Resize {
        handle: Handle,
        start: Point,
        to: Option<Point>,
    },
    /// Dragging a rubber band over empty page.
    Band {
        start: Point,
        to: Option<Point>,
        add: Vec<usize>,
    },
    /// Dragging out a new line or rectangle.
    Draw { start: Point, to: Option<Point> },
}

/// The texture of the page, with what it was drawn from.
struct Drawn {
    key: (u64, PageVersion, usize, u64, u32),
    texture: TextureHandle,
}

/// The page view's state between frames.
pub struct PageView {
    drawn: Option<Drawn>,
    gesture: Gesture,
    hover: Option<usize>,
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

/// Everything the painting and the pointer need to know about the page, for one frame.
struct Frame {
    facts: PageFacts,
    kinds: Vec<Kind>,
    bounds: Vec<[f64; 4]>,
    hidden: BTreeSet<Kind>,
    view: Matrix,
    zoom: f64,
    selection: Vec<usize>,
    tool: Tool,
    /// The search hits on this page: whether it is the current one, and its boxes.
    finds: Vec<(bool, Vec<[f64; 4]>)>,
}

impl Frame {
    fn objects(&self) -> Objects<'_> {
        Objects {
            kinds: &self.kinds,
            bounds: &self.bounds,
            hidden: &self.hidden,
        }
    }

    fn rect_of(&self, index: usize) -> Option<Rect> {
        self.bounds
            .get(index)
            .map(|bounds| view::object_rect(self.view, *bounds))
    }
}

impl PageView {
    /// A view with nothing drawn yet.
    pub fn new() -> Self {
        Self {
            drawn: None,
            gesture: Gesture::Idle,
            hover: None,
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
        self.gesture = Gesture::Idle;
    }

    /// Draw the current page and handle the pointer on it.
    ///
    /// Gives back the response of the page area, so the window can hang the right-click
    /// menu on it.
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell) -> Option<egui::Response> {
        let facts = shell.facts()?;
        let layout = shell.layout()?;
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
        let zoom = shell.zoom();
        let frame = Frame {
            view: view::view_matrix(layout.to_device, zoom),
            kinds: layout.kinds,
            bounds: layout.bounds,
            hidden: shell.hidden().clone(),
            selection: shell.selection().to_vec(),
            zoom,
            tool: shell.tool(),
            finds: shell.find_marks(),
            facts,
        };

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
        self.paint(&painter, &frame, page_rect, origin, modifiers);
        Some(response)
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
            let line = &bitmap.data[row * bitmap.stride..row * bitmap.stride + bitmap.width * 3];
            // the renderer already gives red, green, blue (see the viewer's own test)
            rgb.extend_from_slice(line);
        }
        let image = ColorImage::from_rgb([bitmap.width, bitmap.height], &rgb);
        let texture = ctx.load_texture("page", image, TextureOptions::LINEAR);
        Some(Drawn { key, texture })
    }

    // ------------------------------------------------------------------ the pointer

    fn pointer(
        &mut self,
        ui: &egui::Ui,
        shell: &mut Shell,
        frame: &Frame,
        response: &egui::Response,
        modifiers: Modifiers,
        to_view: &dyn Fn(Pos2) -> Point,
    ) {
        let editable = frame.facts.editable;
        if let Some(at) = response.hover_pos() {
            self.hover_at(
                ui,
                frame,
                to_view(at),
                editable && self.gesture == Gesture::Idle && frame.tool == Tool::Select,
            );
        } else {
            self.hover = None;
        }
        if !editable {
            self.gesture = Gesture::Idle;
            return;
        }
        if frame.tool != Tool::Select {
            self.tool_pointer(ui, shell, frame, response, to_view);
            return;
        }
        let here = response.interact_pointer_pos().map(to_view);

        if response.drag_started_by(egui::PointerButton::Primary) {
            let start = ui
                .input(|input| input.pointer.press_origin())
                .map(to_view)
                .or(here);
            if let Some(start) = start {
                self.press(shell, frame, start, modifiers);
            }
        } else if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(at) = here {
                self.press(shell, frame, at, modifiers);
                self.release(shell, frame, modifiers);
            }
        } else if response.secondary_clicked()
            && let Some(at) = response.interact_pointer_pos().map(to_view)
        {
            // a right click selects what is under it, like Foxit
            let found = view::hits(frame.view, frame.zoom, at, frame.objects());
            if let Some(&first) = found.first()
                && !frame.selection.contains(&first)
            {
                shell.select(&[first]);
            }
        }

        if response.double_clicked_by(egui::PointerButton::Primary) && !frame.selection.is_empty() {
            shell.want_object_edit();
        }

        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(at) = here
        {
            match &mut self.gesture {
                Gesture::Move { to, .. }
                | Gesture::Resize { to, .. }
                | Gesture::Band { to, .. }
                | Gesture::Draw { to, .. } => {
                    *to = Some(at);
                }
                Gesture::Idle => {}
            }
            if let Gesture::Resize { handle, .. } = &self.gesture {
                ui.ctx().set_cursor_icon(cursor(handle.cursor()));
            } else if matches!(self.gesture, Gesture::Move { .. }) {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.release(shell, frame, modifiers);
        }
    }

    /// The pointer with an adding tool in hand: a click for Text, a drag for Line and Rectangle.
    fn tool_pointer(
        &mut self,
        ui: &egui::Ui,
        shell: &mut Shell,
        frame: &Frame,
        response: &egui::Response,
        to_view: &dyn Fn(Pos2) -> Point,
    ) {
        if response.hover_pos().is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        let here = response.interact_pointer_pos().map(to_view);
        match frame.tool {
            Tool::Select => {}
            Tool::Text => {
                if response.clicked_by(egui::PointerButton::Primary)
                    && let Some(at) = here
                    && let Some((x, y)) = view::to_page(frame.view, at)
                {
                    shell.want_text(PagePoint::new(x, y));
                }
            }
            Tool::Line | Tool::Rectangle => {
                if response.drag_started_by(egui::PointerButton::Primary) {
                    let start = ui
                        .input(|input| input.pointer.press_origin())
                        .map(to_view)
                        .or(here);
                    if let Some(start) = start {
                        self.gesture = Gesture::Draw { start, to: None };
                    }
                }
                if response.dragged_by(egui::PointerButton::Primary)
                    && let (Some(at), Gesture::Draw { to, .. }) = (here, &mut self.gesture)
                {
                    *to = Some(at);
                }
                if response.drag_stopped_by(egui::PointerButton::Primary) {
                    self.release(shell, frame, Modifiers::default());
                }
            }
        }
    }

    /// What is under the pointer when no button is held: the hover box and the cursor.
    fn hover_at(&mut self, ui: &egui::Ui, frame: &Frame, at: Point, active: bool) {
        self.hover = None;
        if !active {
            return;
        }
        if let Some(handle) = self.handle_under(frame, at) {
            ui.ctx().set_cursor_icon(cursor(handle.cursor()));
            return;
        }
        let found = view::hits(frame.view, frame.zoom, at, frame.objects());
        self.hover = found.first().copied();
        if let Some(hover) = self.hover {
            ui.ctx()
                .set_cursor_icon(if frame.selection.contains(&hover) {
                    CursorIcon::Move
                } else {
                    CursorIcon::PointingHand
                });
        }
    }

    /// The handle of the selected object under a point, if exactly one object is selected.
    fn handle_under(&self, frame: &Frame, at: Point) -> Option<Handle> {
        let [only] = frame.selection[..] else {
            return None;
        };
        let object = frame.rect_of(only)?;
        view::handle_at(&view::selection_rect(object), at)
    }

    /// The button went down at `at`: start whatever it starts.
    fn press(&mut self, shell: &mut Shell, frame: &Frame, at: Point, modifiers: Modifiers) {
        if let Some(handle) = self.handle_under(frame, at) {
            self.gesture = Gesture::Resize {
                handle,
                start: at,
                to: None,
            };
            return;
        }
        let found = view::hits(frame.view, frame.zoom, at, frame.objects());
        let adding = modifiers.adds();
        let Some(&top) = found.first() else {
            // an empty spot: a rubber band selects what lies inside it
            let add = if adding {
                frame.selection.clone()
            } else {
                shell.deselect();
                Vec::new()
            };
            self.gesture = Gesture::Band {
                start: at,
                to: None,
                add,
            };
            return;
        };
        if adding {
            // Ctrl / Shift + click puts the object in the selection, or takes it out
            let picked = found
                .iter()
                .copied()
                .find(|hit| frame.selection.contains(hit))
                .unwrap_or(top);
            let mut now = frame.selection.clone();
            if now.contains(&picked) {
                now.retain(|&index| index != picked);
            } else {
                now.push(picked);
            }
            shell.select(&now);
            self.gesture = Gesture::Idle;
            return;
        }
        if frame.selection.len() > 1 && found.iter().any(|hit| frame.selection.contains(hit)) {
            self.gesture = Gesture::Move {
                start: at,
                to: None,
            };
            return;
        }
        let next = match frame.selection[..] {
            // Alt + click on a stack: step to the next object underneath
            [only] if modifiers.alt && found.contains(&only) => {
                let at_index = found.iter().position(|&hit| hit == only).unwrap_or(0);
                found[(at_index + 1) % found.len()]
            }
            // keep what is selected, so that it can be dragged
            [only] if found.contains(&only) => only,
            _ => top,
        };
        shell.select(&[next]);
        self.gesture = Gesture::Move {
            start: at,
            to: None,
        };
    }

    /// The button went up: carry the gesture out.
    fn release(&mut self, shell: &mut Shell, frame: &Frame, modifiers: Modifiers) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        match gesture {
            Gesture::Idle => {}
            Gesture::Draw { start, to } => {
                let Some(to) = to else { return };
                if (to.x - start.x).hypot(to.y - start.y) < MIN_DRAW {
                    shell.say("Drag to draw.");
                    return;
                }
                if let (Some((x0, y0)), Some((x1, y1))) = (
                    view::to_page(frame.view, start),
                    view::to_page(frame.view, to),
                ) {
                    let (a, b) = (PagePoint::new(x0, y0), PagePoint::new(x1, y1));
                    let outcome = match frame.tool {
                        Tool::Line => shell.add_line(a, b),
                        _ => shell.add_rectangle(a, b),
                    };
                    shell.report(outcome);
                }
            }
            Gesture::Band { start, to, add } => {
                if let Some(to) = to
                    && (to.x - start.x).abs() + (to.y - start.y).abs() >= DRAG_THRESHOLD
                {
                    let band = Rect::from_corners(start, to);
                    let mut now = add;
                    now.extend(view::band_hits(frame.view, band, frame.objects()));
                    shell.select(&now);
                }
            }
            Gesture::Move { start, to } => {
                let Some(to) = to else { return };
                let drag = Point::new(to.x - start.x, to.y - start.y);
                let offset = view::drag_offset(drag, modifiers);
                if offset.x == 0.0 && offset.y == 0.0 {
                    return;
                }
                let end = Point::new(start.x + offset.x, start.y + offset.y);
                if let Some((dx, dy)) = view::page_delta(frame.view, start, end) {
                    let outcome = shell.move_selection(dx, dy);
                    shell.report(outcome);
                }
            }
            Gesture::Resize { handle, start, to } => {
                let (Some(to), [only]) = (to, &frame.selection[..]) else {
                    return;
                };
                let Some(object) = frame.rect_of(*only) else {
                    return;
                };
                let drag = Point::new(to.x - start.x, to.y - start.y);
                let scale = view::resize_scale(handle, &object, drag, modifiers);
                if scale.is_change()
                    && let Some(matrix) = view::resize_matrix(frame.view, scale)
                {
                    let outcome = shell.resize_object(*only, matrix);
                    shell.report(outcome);
                }
            }
        }
    }

    /// The arrow keys move the selection by a point (ten with Shift).
    fn nudge(&mut self, ui: &egui::Ui, shell: &mut Shell, frame: &Frame) {
        if frame.selection.is_empty() || !frame.facts.editable || ui.ctx().wants_keyboard_input() {
            return;
        }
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
        if step == (0.0, 0.0) {
            return;
        }
        let n = if shift { 10.0 * NUDGE } else { NUDGE };
        let by = Point::new(step.0 * n * frame.zoom, step.1 * n * frame.zoom);
        if let Some((dx, dy)) = view::page_delta(frame.view, Point::new(0.0, 0.0), by) {
            let outcome = shell.move_selection(dx, dy);
            shell.report(outcome);
        }
    }

    /// Ctrl + wheel (or a pinch) zooms.
    fn wheel(&mut self, ui: &egui::Ui, shell: &mut Shell, response: &egui::Response) {
        if !response.hovered() {
            return;
        }
        let delta = ui.input(|input| input.zoom_delta());
        if (delta - 1.0).abs() > f32::EPSILON {
            shell.set_zoom(shell.zoom() * f64::from(delta));
        }
    }

    // ------------------------------------------------------------------ painting

    fn paint(
        &self,
        painter: &egui::Painter,
        frame: &Frame,
        page_rect: ScreenRect,
        origin: Pos2,
        modifiers: Modifiers,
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
        for (current, rects) in &frame.finds {
            let fill = if *current {
                Color32::from_rgba_unmultiplied(255, 150, 0, 120)
            } else {
                Color32::from_rgba_unmultiplied(255, 230, 0, 90)
            };
            for bounds in rects {
                let rect = view::object_rect(frame.view, *bounds);
                painter.rect_filled(
                    ScreenRect::from_min_max(
                        pos2(rect.left as f32 + origin.x, rect.top as f32 + origin.y),
                        pos2(rect.right as f32 + origin.x, rect.bottom as f32 + origin.y),
                    ),
                    CornerRadius::ZERO,
                    fill,
                );
            }
        }
        if !frame.facts.editable {
            return;
        }
        let on_screen = |rect: Rect| {
            ScreenRect::from_min_max(
                pos2(rect.left as f32 + origin.x, rect.top as f32 + origin.y),
                pos2(rect.right as f32 + origin.x, rect.bottom as f32 + origin.y),
            )
        };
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

        if let Some(hover) = self.hover
            && !frame.selection.contains(&hover)
            && let Some(rect) = frame.rect_of(hover)
        {
            painter.extend(outline(
                on_screen(rect.grown(1.0)),
                Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.6)),
            ));
        }

        // where the selection is while it is dragged
        let moved = match &self.gesture {
            Gesture::Move {
                start,
                to: Some(to),
            } => Some(view::drag_offset(
                Point::new(to.x - start.x, to.y - start.y),
                modifiers,
            )),
            _ => None,
        };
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

        let many = frame.selection.len() > 1;
        let mut all: Option<ScreenRect> = None;
        for &index in &frame.selection {
            let Some(rect) = frame.rect_of(index) else {
                continue;
            };
            let mut shown = on_screen(rect.grown(if many { 1.0 } else { 2.0 }));
            if let Some(offset) = moved {
                let target = shown.translate(vec2(offset.x as f32, offset.y as f32));
                ghost(shown, target);
                shown = target;
            }
            if many {
                painter.rect_filled(shown, CornerRadius::ZERO, ACCENT.gamma_multiply(0.08));
                painter.extend(outline(shown, Stroke::new(1.0_f32, ACCENT)));
                all = Some(all.map_or(shown, |sofar| sofar.union(shown)));
            }
        }
        if let Some(all) = all {
            painter.extend(outline(all.expand(2.0), dashed));
        }

        if let [only] = frame.selection[..]
            && let Some(object) = frame.rect_of(only)
        {
            let mut selection = view::selection_rect(object);
            if let Some(offset) = moved {
                selection = selection.moved(offset);
            }
            if let Gesture::Resize {
                handle,
                start,
                to: Some(to),
            } = &self.gesture
            {
                let drag = Point::new(to.x - start.x, to.y - start.y);
                let scale = view::resize_scale(*handle, &object, drag, modifiers);
                let resized = view::resized_rect(&object, scale);
                ghost(on_screen(object), on_screen(resized));
                selection = view::selection_rect(resized);
            }
            let screen = on_screen(selection);
            painter.rect_filled(screen, CornerRadius::ZERO, ACCENT.gamma_multiply(0.11));
            painter.extend(outline(screen, dashed));
            for handle in Handle::ALL {
                let (hx, hy) = handle.direction();
                // the edge handles of a flat box would sit on top of its corners
                if (hx == 0 && selection.width() < 4.0 * view::HANDLE_HIT)
                    || (hy == 0 && selection.height() < 4.0 * view::HANDLE_HIT)
                {
                    continue;
                }
                let place = handle.position(&selection);
                let square = ScreenRect::from_center_size(
                    pos2(place.x as f32 + origin.x, place.y as f32 + origin.y),
                    Vec2::splat(2.0 * HANDLE as f32),
                );
                painter.rect_filled(square, CornerRadius::ZERO, ACCENT);
                painter.rect_stroke(
                    square,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
        }

        if let Gesture::Draw {
            start,
            to: Some(to),
        } = &self.gesture
        {
            let stroke = Stroke::new(1.0_f32, Color32::BLACK);
            if frame.tool == Tool::Line {
                painter.line_segment(
                    [
                        pos2(start.x as f32 + origin.x, start.y as f32 + origin.y),
                        pos2(to.x as f32 + origin.x, to.y as f32 + origin.y),
                    ],
                    stroke,
                );
            } else {
                painter.rect_stroke(
                    on_screen(Rect::from_corners(*start, *to)),
                    CornerRadius::ZERO,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }

        if let Gesture::Band {
            start,
            to: Some(to),
            ..
        } = &self.gesture
        {
            let band = on_screen(Rect::from_corners(*start, *to));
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

/// The `egui` cursor of a resize.
fn cursor(shape: ResizeCursor) -> CursorIcon {
    match shape {
        ResizeCursor::Vertical => CursorIcon::ResizeVertical,
        ResizeCursor::Horizontal => CursorIcon::ResizeHorizontal,
        ResizeCursor::DiagonalDown => CursorIcon::ResizeNwSe,
        ResizeCursor::DiagonalUp => CursorIcon::ResizeNeSw,
    }
}
