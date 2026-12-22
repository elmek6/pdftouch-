//! What the pointer does with the page: select, move, resize, rubber band, draw.
//!
//! The state machine of the page view, with no window library: the interface turns its mouse
//! events into [`Pointer::press`], [`Pointer::drag_to`] and [`Pointer::release`], asks
//! [`Pointer::overlay`] what to draw over the page and [`Cursor`] which pointer to show.
//! Every position is in *view pixels*, the page's top-left corner being the origin, and every
//! number comes from [`crate::view`].

use std::collections::BTreeSet;

use pdftouch_core::insert::Point as PagePoint;
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;

use crate::shell::{FormSpot, Mode, PageFacts, Shell, Tool};
use crate::view::{
    self, DRAG_THRESHOLD, HANDLE_HIT, Handle, Modifiers, Objects, Point, Rect, ResizeCursor,
};

/// How far the keyboard nudges a selected object, in points; Shift makes it ten times that.
pub const NUDGE: f64 = 1.0;
/// The shortest drag that draws a line or a rectangle, in pixels.
const MIN_DRAW: f64 = 3.0;

/// The pointer shape the page wants, when it wants one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// Over a selected object: it can be dragged.
    Move,
    /// While it is dragged.
    Grabbing,
    /// Over an object that is not selected.
    PointingHand,
    /// An adding tool is in hand.
    Crosshair,
    /// Over a handle, or dragging one.
    Resize(ResizeCursor),
    /// View mode: text can be selected here.
    Text,
}

/// What the pointer is doing with the page.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesture {
    /// Nothing.
    Idle,
    /// Dragging the selected object(s).
    Move {
        /// Where the button went down.
        start: Point,
        /// Where the pointer is now.
        to: Option<Point>,
    },
    /// Dragging a handle of the selected object.
    Resize {
        /// The handle held.
        handle: Handle,
        /// Where the button went down.
        start: Point,
        /// Where the pointer is now.
        to: Option<Point>,
    },
    /// Dragging a rubber band over empty page.
    Band {
        /// Where the button went down.
        start: Point,
        /// Where the pointer is now.
        to: Option<Point>,
        /// What was already selected and stays so (Ctrl / Shift).
        add: Vec<usize>,
    },
    /// Dragging out a new line or rectangle.
    Draw {
        /// Where the button went down.
        start: Point,
        /// Where the pointer is now.
        to: Option<Point>,
    },
    /// View mode: dragging over text to select it (the shell keeps the selection).
    SelectText,
}

/// Everything the pointer and the painting need to know about the page, for one frame.
pub struct PageFrame {
    /// The page's own facts.
    pub facts: PageFacts,
    /// The kinds of the visible objects.
    pub kinds: Vec<Kind>,
    /// Their bounds on the page.
    pub bounds: Vec<[f64; 4]>,
    /// The kinds that are hidden.
    pub hidden: BTreeSet<Kind>,
    /// Page space to view pixels.
    pub view: Matrix,
    /// The zoom.
    pub zoom: f64,
    /// The selected objects.
    pub selection: Vec<usize>,
    /// The tool in hand.
    pub tool: Tool,
    /// The search hits on this page: whether it is the current one, and its boxes.
    pub finds: Vec<(bool, Vec<[f64; 4]>)>,
    /// View mode: the form field widgets to paint.
    pub form: Vec<FormSpot>,
    /// View mode: the boxes of the selected text.
    pub text: Vec<[f64; 4]>,
}

impl PageFrame {
    /// The frame of the page on screen at the shell's zoom. `None` when nothing is shown.
    pub fn of(shell: &mut Shell) -> Option<Self> {
        let facts = shell.facts()?;
        let layout = shell.layout()?;
        let zoom = shell.zoom();
        let page = facts.index;
        let form = shell.form_spots(page);
        let text = shell.text_boxes(page);
        Some(Self {
            form,
            text,
            view: view::view_matrix(layout.to_device, zoom),
            kinds: layout.kinds,
            bounds: layout.bounds,
            hidden: shell.hidden().clone(),
            selection: shell.selection().to_vec(),
            zoom,
            tool: shell.tool(),
            finds: shell.find_marks(),
            facts,
        })
    }

    /// The objects the hit tests look at.
    pub fn objects(&self) -> Objects<'_> {
        Objects {
            kinds: &self.kinds,
            bounds: &self.bounds,
            hidden: &self.hidden,
        }
    }

    /// An object's rectangle in view pixels.
    pub fn rect_of(&self, index: usize) -> Option<Rect> {
        self.bounds
            .get(index)
            .map(|bounds| view::object_rect(self.view, *bounds))
    }
}

/// A selected object as it is shown: where it is and, while it is dragged, where it was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    /// Where to draw it.
    pub rect: Rect,
    /// While dragged: the rectangle of the page picture that moves with it.
    pub ghost_from: Option<Rect>,
}

/// The selection box of a single object, with its handles.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionBox {
    /// The dashed box.
    pub rect: Rect,
    /// While the object is resized: the picture's old and new rectangle.
    pub ghost: Option<(Rect, Rect)>,
    /// The handle squares' centres.
    pub handles: Vec<Point>,
}

/// What to draw over the page, in view pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    /// Search hits: whether it is the current one, and the rectangle.
    pub finds: Vec<(bool, Rect)>,
    /// The object under the pointer, grown a pixel.
    pub hover: Option<Rect>,
    /// Several selected objects: each box (grown one pixel).
    pub many: Vec<Shown>,
    /// Several selected objects: the box around them all.
    pub all: Option<Rect>,
    /// One selected object.
    pub single: Option<SelectionBox>,
    /// While drawing: the line or rectangle's two corners, and which of the two.
    pub drawing: Option<(Point, Point, Tool)>,
    /// While a rubber band is dragged.
    pub band: Option<Rect>,
    /// While one selected object is dragged: the object's rectangle and where it goes.
    pub dragged: Option<(Rect, Rect)>,
    /// View mode: form field widgets, each with how it is painted.
    pub fields: Vec<(Rect, FieldLook)>,
    /// View mode: the selected text, one box per line piece.
    pub text: Vec<Rect>,
}

/// How a form field widget is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldLook {
    /// Pale blue: a field that can be filled in.
    Plain,
    /// A field that must be filled in and is empty: a red edge as well.
    Required,
    /// The field open for typing.
    Focused,
}

/// The pointer's state between frames.
#[derive(Debug, Clone)]
pub struct Pointer {
    /// What the buttons are doing.
    pub gesture: Gesture,
    /// The object under the pointer when no button is held.
    pub hover: Option<usize>,
}

impl Default for Pointer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pointer {
    /// A pointer doing nothing.
    pub fn new() -> Self {
        Self {
            gesture: Gesture::Idle,
            hover: None,
        }
    }

    /// Give up what the pointer was doing (Escape, a page change).
    pub fn cancel(&mut self) {
        self.gesture = Gesture::Idle;
    }

    /// The pointer left the page.
    pub fn leave(&mut self) {
        self.hover = None;
    }

    /// Nothing is held and the select tool is in hand: hover boxes are wanted.
    pub fn hover_wanted(&self, frame: &PageFrame) -> bool {
        frame.facts.editable && self.gesture == Gesture::Idle && frame.tool == Tool::Select
    }

    /// The handle of the selected object under a point, if exactly one object is selected.
    pub fn handle_under(frame: &PageFrame, at: Point) -> Option<Handle> {
        let [only] = frame.selection[..] else {
            return None;
        };
        let object = frame.rect_of(only)?;
        view::handle_at(&view::selection_rect(object), at)
    }

    /// What is under the pointer when no button is held: the hover box, and the cursor.
    pub fn hover_at(&mut self, frame: &PageFrame, at: Point, active: bool) -> Option<Cursor> {
        self.hover = None;
        if !active {
            return None;
        }
        if let Some(handle) = Self::handle_under(frame, at) {
            return Some(Cursor::Resize(handle.cursor()));
        }
        let found = view::hits(frame.view, frame.zoom, at, frame.objects());
        self.hover = found.first().copied();
        self.hover.map(|hover| {
            if frame.selection.contains(&hover) {
                Cursor::Move
            } else {
                Cursor::PointingHand
            }
        })
    }

    /// The button went down at `at`: start whatever it starts.
    pub fn press(&mut self, shell: &mut Shell, frame: &PageFrame, at: Point, modifiers: Modifiers) {
        if let Some(handle) = Self::handle_under(frame, at) {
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
                found
                    .get((at_index + 1) % found.len())
                    .copied()
                    .unwrap_or(top)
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

    /// A click without a drag: press and release at once.
    pub fn click(&mut self, shell: &mut Shell, frame: &PageFrame, at: Point, modifiers: Modifiers) {
        self.press(shell, frame, at, modifiers);
        self.release(shell, frame, modifiers);
    }

    /// A right click selects what is under it, like Foxit.
    pub fn secondary_click(shell: &mut Shell, frame: &PageFrame, at: Point) {
        let found = view::hits(frame.view, frame.zoom, at, frame.objects());
        if let Some(&first) = found.first()
            && !frame.selection.contains(&first)
        {
            shell.select(&[first]);
        }
    }

    /// A double click on a selection opens Edit Object.
    pub fn double_click(shell: &mut Shell, frame: &PageFrame) {
        if !frame.selection.is_empty() {
            shell.want_object_edit();
        }
    }

    /// The pointer moved with the button held: gives the cursor to show.
    pub fn drag_to(&mut self, at: Point) -> Option<Cursor> {
        match &mut self.gesture {
            Gesture::Move { to, .. }
            | Gesture::Resize { to, .. }
            | Gesture::Band { to, .. }
            | Gesture::Draw { to, .. } => *to = Some(at),
            Gesture::Idle | Gesture::SelectText => {}
        }
        match &self.gesture {
            Gesture::Resize { handle, .. } => Some(Cursor::Resize(handle.cursor())),
            Gesture::Move { .. } => Some(Cursor::Grabbing),
            _ => None,
        }
    }

    /// With an adding tool in hand, a click: Text asks for its place.
    pub fn tool_click(shell: &mut Shell, frame: &PageFrame, at: Point) {
        if frame.tool == Tool::Text
            && let Some((x, y)) = view::to_page(frame.view, at)
        {
            shell.want_text(PagePoint::new(x, y));
        }
    }

    /// With Line or Rectangle in hand, the button went down.
    pub fn draw_start(&mut self, frame: &PageFrame, at: Point) {
        if matches!(frame.tool, Tool::Line | Tool::Rectangle) {
            self.gesture = Gesture::Draw {
                start: at,
                to: None,
            };
        }
    }

    /// The button went up: carry the gesture out.
    pub fn release(&mut self, shell: &mut Shell, frame: &PageFrame, modifiers: Modifiers) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        match gesture {
            Gesture::Idle | Gesture::SelectText => {}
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

    /// The arrow keys move the selection by a point (ten with Shift). `step` is the direction
    /// pressed: -1, 0 or 1 on each axis. `typing` is a text box holding the keyboard.
    pub fn nudge(
        shell: &mut Shell,
        frame: &PageFrame,
        step: (f64, f64),
        shift: bool,
        typing: bool,
    ) {
        if frame.selection.is_empty() || !frame.facts.editable || typing || step == (0.0, 0.0) {
            return;
        }
        let n = if shift { 10.0 * NUDGE } else { NUDGE };
        let by = Point::new(step.0 * n * frame.zoom, step.1 * n * frame.zoom);
        if let Some((dx, dy)) = view::page_delta(frame.view, Point::new(0.0, 0.0), by) {
            let outcome = shell.move_selection(dx, dy);
            shell.report(outcome);
        }
    }

    /// Ctrl + wheel (or a pinch) zooms by this factor.
    pub fn zoom_by(shell: &mut Shell, factor: f64) {
        if (factor - 1.0).abs() > f64::from(f32::EPSILON) {
            shell.set_zoom(shell.zoom() * factor);
        }
    }

    /// What to draw over the page for this frame, in view pixels.
    pub fn overlay(&self, frame: &PageFrame, modifiers: Modifiers) -> Overlay {
        let mut overlay = Overlay::default();
        for spot in &frame.form {
            let look = if spot.focused {
                FieldLook::Focused
            } else if spot.required {
                FieldLook::Required
            } else {
                FieldLook::Plain
            };
            overlay
                .fields
                .push((view::object_rect(frame.view, spot.rect), look));
        }
        for (current, rects) in &frame.finds {
            for bounds in rects {
                overlay
                    .finds
                    .push((*current, view::object_rect(frame.view, *bounds)));
            }
        }
        for bounds in &frame.text {
            overlay.text.push(view::object_rect(frame.view, *bounds));
        }
        if !frame.facts.editable {
            return overlay;
        }
        if let Some(hover) = self.hover
            && !frame.selection.contains(&hover)
            && let Some(rect) = frame.rect_of(hover)
        {
            overlay.hover = Some(rect.grown(1.0));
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

        let many = frame.selection.len() > 1;
        let mut all: Option<Rect> = None;
        for &index in &frame.selection {
            let Some(rect) = frame.rect_of(index) else {
                continue;
            };
            if !many {
                continue;
            }
            let shown = rect.grown(1.0);
            let (target, ghost_from) = match moved {
                Some(offset) => (shown.moved(offset), Some(shown)),
                None => (shown, None),
            };
            overlay.many.push(Shown {
                rect: target,
                ghost_from,
            });
            all = Some(all.map_or(target, |sofar| union(sofar, target)));
        }
        overlay.all = all.map(|all| all.grown(2.0));

        if let [only] = frame.selection[..]
            && let Some(object) = frame.rect_of(only)
        {
            let mut selection = view::selection_rect(object);
            if let Some(offset) = moved {
                overlay.dragged = Some((object.grown(2.0), object.grown(2.0).moved(offset)));
                selection = selection.moved(offset);
            }
            let mut ghost = None;
            if let Gesture::Resize {
                handle,
                start,
                to: Some(to),
            } = &self.gesture
            {
                let drag = Point::new(to.x - start.x, to.y - start.y);
                let scale = view::resize_scale(*handle, &object, drag, modifiers);
                let resized = view::resized_rect(&object, scale);
                ghost = Some((object, resized));
                selection = view::selection_rect(resized);
            }
            let mut handles = Vec::new();
            for handle in Handle::ALL {
                let (hx, hy) = handle.direction();
                // the edge handles of a flat box would sit on top of its corners
                if (hx == 0 && selection.width() < 4.0 * HANDLE_HIT)
                    || (hy == 0 && selection.height() < 4.0 * HANDLE_HIT)
                {
                    continue;
                }
                handles.push(handle.position(&selection));
            }
            overlay.single = Some(SelectionBox {
                rect: selection,
                ghost,
                handles,
            });
        }

        if let Gesture::Draw {
            start,
            to: Some(to),
        } = &self.gesture
        {
            overlay.drawing = Some((*start, *to, frame.tool));
        }
        if let Gesture::Band {
            start,
            to: Some(to),
            ..
        } = &self.gesture
        {
            overlay.band = Some(Rect::from_corners(*start, *to));
        }
        overlay
    }
}

/// The smallest rectangle holding both.
pub(crate) fn union(a: Rect, b: Rect) -> Rect {
    Rect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// What the mouse did on a page, in the words both front ends share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageEvent {
    /// Left button down.
    Press,
    /// Left button up.
    Release,
    /// Moved.
    Hover,
    /// Left the page.
    Leave,
    /// Right button down.
    Secondary,
    /// Second quick press.
    Double,
}

/// What a page event changed beyond the pointer's own marks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageOutcome {
    /// The commands it carried out may have changed more than the marks: write the window again.
    pub changed: bool,
    /// The right-click menu is to open.
    pub menu: bool,
    /// A click made this page the current one.
    pub switched: Option<usize>,
}

/// One mouse event on a page.
#[derive(Debug, Clone, Copy)]
pub struct PageInput {
    /// The page it happened on (`None`: the current one is meant).
    pub page: Option<usize>,
    /// What happened.
    pub event: PageEvent,
    /// Where, in view pixels of that page.
    pub at: Point,
    /// The keys held.
    pub modifiers: Modifiers,
}

impl Pointer {
    /// The mouse did `input`. `cursor` and `coord` are what the window shows: the pointer shape
    /// and the page coordinates under the pointer. Both front ends call this.
    pub fn page_event(
        &mut self,
        shell: &mut Shell,
        cursor: &mut Option<Cursor>,
        coord: &mut String,
        input: PageInput,
    ) -> PageOutcome {
        let PageInput {
            page,
            event,
            at,
            modifiers,
        } = input;
        let mut outcome = PageOutcome::default();
        // a page that is not the current one only takes the pointer when nothing is going on: a
        // click on it makes it the current one, and the click goes on there
        if let (Some(page), Some(current)) = (page, shell.current().map(|open| open.page))
            && page != current
        {
            let starts = matches!(
                event,
                PageEvent::Press | PageEvent::Secondary | PageEvent::Double
            );
            if !starts || self.gesture != Gesture::Idle {
                if self.gesture == Gesture::Idle {
                    self.leave();
                    *cursor = None;
                }
                return outcome;
            }
            shell.go_page(page);
            self.cancel();
            self.leave();
            outcome.switched = Some(page);
        }
        let Some(frame) = PageFrame::of(shell) else {
            return outcome;
        };
        if shell.mode() == Mode::View {
            if event == PageEvent::Hover {
                *coord = view::to_page(frame.view, at)
                    .map_or_else(String::new, |(x, y)| format!("x: {x:.1}   y: {y:.1} pt"));
            } else if event == PageEvent::Leave {
                coord.clear();
            }
            self.view_event(shell, &frame, cursor, event, at, &mut outcome);
            return outcome;
        }
        let editable = frame.facts.editable;
        let selecting = frame.tool == Tool::Select;
        if !editable {
            self.cancel();
        }
        match event {
            PageEvent::Leave => {
                self.leave();
                coord.clear();
            }
            PageEvent::Hover => {
                *coord = view::to_page(frame.view, at)
                    .map_or_else(String::new, |(x, y)| format!("x: {x:.1}   y: {y:.1} pt"));
                let shape = if self.gesture == Gesture::Idle {
                    let active = self.hover_wanted(&frame);
                    self.hover_at(&frame, at, active)
                } else {
                    self.drag_to(at)
                };
                *cursor = match (editable, selecting) {
                    (false, _) => None,
                    (true, false) => Some(Cursor::Crosshair),
                    (true, true) => shape,
                };
            }
            PageEvent::Press if editable => {
                if selecting {
                    self.press(shell, &frame, at, modifiers);
                } else {
                    self.draw_start(&frame, at);
                }
                outcome.changed = true;
            }
            PageEvent::Release if editable => {
                if selecting {
                    self.release(shell, &frame, modifiers);
                } else {
                    let drawn = matches!(self.gesture, Gesture::Draw { to: Some(_), .. });
                    self.release(shell, &frame, Modifiers::default());
                    if !drawn {
                        Pointer::tool_click(shell, &frame, at);
                    }
                }
                outcome.changed = true;
            }
            PageEvent::Secondary if editable && selecting => {
                Pointer::secondary_click(shell, &frame, at);
                outcome.changed = true;
                outcome.menu = true;
            }
            PageEvent::Double if editable && selecting => {
                Pointer::double_click(shell, &frame);
                outcome.changed = true;
            }
            _ => {}
        }
        outcome
    }
}

impl Pointer {
    /// View mode: a click on a form field fills it or opens it; anywhere else the pointer
    /// selects text (drag), a word (double click), and the right button opens the menu.
    fn view_event(
        &mut self,
        shell: &mut Shell,
        frame: &PageFrame,
        cursor: &mut Option<Cursor>,
        event: PageEvent,
        at: Point,
        outcome: &mut PageOutcome,
    ) {
        self.hover = None;
        let point = view::to_page(frame.view, at);
        match event {
            PageEvent::Hover => {
                if self.gesture == Gesture::SelectText {
                    if let Some((x, y)) = point {
                        shell.text_drag(x, y);
                        outcome.changed = true;
                    }
                    *cursor = Some(Cursor::Text);
                } else {
                    *cursor = match point {
                        Some((x, y)) if shell.form_field_at(x, y) => Some(Cursor::PointingHand),
                        _ => Some(Cursor::Text),
                    };
                }
            }
            PageEvent::Leave => {
                if self.gesture == Gesture::Idle {
                    *cursor = None;
                }
            }
            PageEvent::Press => {
                if let Some((x, y)) = point {
                    shell.text_clear();
                    if !shell.form_click(x, y) {
                        shell.text_press(x, y);
                        self.gesture = Gesture::SelectText;
                    }
                    outcome.changed = true;
                }
            }
            PageEvent::Release => {
                if self.gesture == Gesture::SelectText {
                    self.gesture = Gesture::Idle;
                    outcome.changed = true;
                }
            }
            PageEvent::Double => {
                if let Some((x, y)) = point
                    && !shell.form_field_at(x, y)
                {
                    shell.text_word(x, y);
                    outcome.changed = true;
                }
            }
            PageEvent::Secondary => {
                outcome.changed = true;
                outcome.menu = true;
            }
        }
    }
}
