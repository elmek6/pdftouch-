//! The canvas laid over one page: it paints the marks of `pdftouch_ui::marks` (hover, selection,
//! handles, ghost, band, drawing) and turns the mouse into [`PageEvent`]s for the app, which
//! feeds them to `pdftouch_ui::gesture::Pointer` exactly as the earlier Slint window did.

use std::time::{Duration, Instant};

use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::image;
use iced::{Color, Event, Point, Rectangle, Renderer, Size, Theme, Vector};
use pdftouch_ui::gesture::Cursor;
use pdftouch_ui::marks::{Mark, MarkKind};
use pdftouch_ui::view::{self, Rect, ResizeCursor};

/// Two presses this close in time (and place) are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// The accent colour of the marks.
const ACCENT: Color = Color::from_rgb(0.2, 0.6, 1.0);
/// The pale blue a form field is painted with (View > Highlight Fields).
const FIELD_BLUE: Color = Color::from_rgba(0.6, 0.75, 1.0, 0.35);

/// What the mouse did on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageEvent {
    /// Moved (with or without a button held).
    Hover,
    /// Left the page.
    Leave,
    /// Left button down.
    Press,
    /// Left button up.
    Release,
    /// Right button down.
    Secondary,
    /// Second quick press.
    Double,
    /// Wheel with Ctrl held: the notches turned.
    Zoom(f32),
}

impl PageEvent {
    /// The event as the shared pointer logic knows it (`None` for the wheel, which zooms).
    pub fn shared(self) -> Option<pdftouch_ui::gesture::PageEvent> {
        use pdftouch_ui::gesture::PageEvent as Shared;
        Some(match self {
            Self::Hover => Shared::Hover,
            Self::Leave => Shared::Leave,
            Self::Press => Shared::Press,
            Self::Release => Shared::Release,
            Self::Secondary => Shared::Secondary,
            Self::Double => Shared::Double,
            Self::Zoom(_) => return None,
        })
    }
}

/// A page event with where it happened (page pixels, top-left origin).
#[derive(Debug, Clone, Copy)]
pub struct PageMessage {
    /// The page's index.
    pub page: usize,
    /// What happened.
    pub event: PageEvent,
    /// Where, in view pixels of that page.
    pub at: view::Point,
    /// Where, in the window (the right-click menu opens there).
    pub window: (f32, f32),
}

/// The canvas of one page.
pub struct PageCanvas<'a> {
    /// The page's index.
    pub page: usize,
    /// Its size on screen.
    pub size: Size,
    /// What to paint (empty for pages that are not the current one).
    pub marks: &'a [Mark],
    /// The selection alone, for the ghost.
    pub ghost: Option<&'a image::Handle>,
    /// The pointer shape the page wants.
    pub cursor: Option<Cursor>,
    /// Ctrl is held: the wheel zooms.
    pub ctrl: bool,
}

/// Mouse bookkeeping between events.
#[derive(Debug, Default)]
pub struct MouseState {
    pressed: bool,
    inside: bool,
    /// Where the pointer was last seen, for a release the window no longer places.
    last_at: Point,
    last_press: Option<(Instant, Point)>,
}

impl canvas::Program<PageMessage> for PageCanvas<'_> {
    type State = MouseState;

    fn update(
        &self,
        state: &mut MouseState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<PageMessage>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        // outside the page area the scroll widget lets the cursor "levitate": its place is still
        // known and a drag needs it
        let local = cursor
            .land()
            .position()
            .map(|at| at - Vector::new(bounds.x, bounds.y));
        if let Some(at) = local {
            state.last_at = at;
        }
        let inside = cursor.position_in(bounds).is_some();
        let say = |event: PageEvent, at: Point| {
            canvas::Action::publish(PageMessage {
                page: self.page,
                event,
                at: view::Point::new(f64::from(at.x), f64::from(at.y)),
                window: cursor.position().map_or((0.0, 0.0), |at| (at.x, at.y)),
            })
        };
        match event {
            mouse::Event::CursorMoved { .. } => {
                let was_inside = std::mem::replace(&mut state.inside, inside);
                match local {
                    Some(at) if inside || state.pressed => Some(say(PageEvent::Hover, at)),
                    Some(at) if was_inside => Some(say(PageEvent::Leave, at)),
                    _ => None,
                }
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) if inside => {
                let at = local?;
                state.pressed = true;
                let double = state.last_press.take().is_some_and(|(when, place)| {
                    when.elapsed() < DOUBLE_CLICK && (place - at).x.hypot((place - at).y) < 4.0
                });
                if double {
                    return Some(say(PageEvent::Double, at).and_capture());
                }
                state.last_press = Some((Instant::now(), at));
                Some(say(PageEvent::Press, at).and_capture())
            }
            mouse::Event::ButtonPressed(mouse::Button::Right) if inside => {
                Some(say(PageEvent::Secondary, local?).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.pressed => {
                state.pressed = false;
                // a release always ends the drag, also with no cursor at all (off the window)
                Some(say(PageEvent::Release, local.unwrap_or(state.last_at)).and_capture())
            }
            mouse::Event::WheelScrolled { delta } if inside && self.ctrl => {
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                Some(say(PageEvent::Zoom(notches), local?).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &MouseState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for mark in self.marks {
            self.paint(&mut frame, mark);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &MouseState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.position_in(bounds).is_none() {
            return mouse::Interaction::default();
        }
        match self.cursor {
            None => mouse::Interaction::default(),
            Some(Cursor::Move) => mouse::Interaction::Grab,
            Some(Cursor::Grabbing) => mouse::Interaction::Grabbing,
            Some(Cursor::PointingHand) => mouse::Interaction::Pointer,
            Some(Cursor::Crosshair) => mouse::Interaction::Crosshair,
            Some(Cursor::Text) => mouse::Interaction::Text,
            Some(Cursor::Resize(ResizeCursor::Vertical)) => mouse::Interaction::ResizingVertically,
            Some(Cursor::Resize(ResizeCursor::Horizontal)) => {
                mouse::Interaction::ResizingHorizontally
            }
            Some(Cursor::Resize(ResizeCursor::DiagonalDown)) => {
                mouse::Interaction::ResizingDiagonallyDown
            }
            Some(Cursor::Resize(ResizeCursor::DiagonalUp)) => {
                mouse::Interaction::ResizingDiagonallyUp
            }
        }
    }
}

impl PageCanvas<'_> {
    /// Paint one mark, in the colours of the earlier Slint window.
    fn paint(&self, frame: &mut Frame, mark: &Mark) {
        let rect = bounds_of(mark.rect);
        let at = rect.position();
        let size = rect.size();
        let tint = |alpha: f32| Color { a: alpha, ..ACCENT };
        let outline = |frame: &mut Frame, color: Color| {
            frame.stroke(
                &Path::rectangle(at, size),
                Stroke::default().with_color(color).with_width(1.0),
            );
        };
        match mark.kind {
            MarkKind::Find => frame.fill_rectangle(at, size, Color::from_rgba(1.0, 0.9, 0.0, 0.35)),
            MarkKind::FindCurrent => {
                frame.fill_rectangle(at, size, Color::from_rgba(1.0, 0.59, 0.0, 0.47));
            }
            MarkKind::Hover => outline(frame, tint(0.6)),
            MarkKind::Many => {
                frame.fill_rectangle(at, size, tint(0.08));
                outline(frame, ACCENT);
            }
            MarkKind::All => outline(frame, ACCENT),
            MarkKind::Single => {
                frame.fill_rectangle(at, size, tint(0.11));
                outline(frame, ACCENT);
            }
            MarkKind::Handle => {
                frame.fill_rectangle(at, size, ACCENT);
                outline(frame, Color::WHITE);
            }
            MarkKind::Band => {
                frame.fill_rectangle(at, size, tint(0.08));
                outline(frame, Color::BLACK);
            }
            MarkKind::DrawRect => outline(frame, Color::BLACK),
            MarkKind::DrawLine => {
                if let Some((a, b)) = mark.line {
                    frame.stroke(
                        &Path::line(point_of(a), point_of(b)),
                        Stroke::default().with_color(Color::BLACK).with_width(1.0),
                    );
                }
            }
            MarkKind::Ghost => self.ghost(frame, mark, rect),
            MarkKind::Field => frame.fill_rectangle(at, size, FIELD_BLUE),
            MarkKind::FieldRequired => {
                frame.fill_rectangle(at, size, FIELD_BLUE);
                outline(frame, Color::from_rgb(0.85, 0.1, 0.1));
            }
            MarkKind::FieldFocused => {
                frame.fill_rectangle(
                    at,
                    size,
                    Color {
                        a: 0.7,
                        ..FIELD_BLUE
                    },
                );
                frame.stroke(
                    &Path::rectangle(at, size),
                    Stroke::default().with_color(ACCENT).with_width(1.5),
                );
            }
            MarkKind::TextSelection => {
                frame.fill_rectangle(at, size, Color::from_rgba(0.2, 0.45, 1.0, 0.3));
            }
        }
    }

    /// The selection's picture, cut from its own place and stretched onto the target.
    fn ghost(&self, frame: &mut Frame, mark: &Mark, target: Rectangle) {
        let (Some(handle), Some(source)) = (self.ghost, mark.source) else {
            return;
        };
        if source.width() <= 0.0 || source.height() <= 0.0 {
            return;
        }
        let kx = target.width / source.width() as f32;
        let ky = target.height / source.height() as f32;
        // the whole picture, placed so that its `source` part lands on `target`, clipped to it
        let whole = Rectangle {
            x: target.x - source.left as f32 * kx,
            y: target.y - source.top as f32 * ky,
            width: self.size.width * kx,
            height: self.size.height * ky,
        };
        frame.with_clip(target, |frame| {
            frame.draw_image(whole, canvas::Image::new(handle.clone()).opacity(0.55_f32));
        });
    }
}

fn bounds_of(rect: Rect) -> Rectangle {
    Rectangle {
        x: rect.left as f32,
        y: rect.top as f32,
        width: rect.width() as f32,
        height: rect.height() as f32,
    }
}

fn point_of(point: view::Point) -> Point {
    Point::new(point.x as f32, point.y as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::Program;

    fn canvas<'a>(ctrl: bool) -> PageCanvas<'a> {
        PageCanvas {
            page: 2,
            size: Size::new(100.0, 100.0),
            marks: &[],
            ghost: None,
            cursor: None,
            ctrl,
        }
    }

    /// What the canvas says about one mouse event with the pointer at `at` (window pixels).
    fn say(
        program: &PageCanvas<'_>,
        state: &mut MouseState,
        event: mouse::Event,
        at: Point,
    ) -> Option<PageMessage> {
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(100.0, 100.0));
        let action = program.update(
            state,
            &Event::Mouse(event),
            bounds,
            mouse::Cursor::Available(at),
        )?;
        action.into_inner().0
    }

    #[test]
    fn press_move_release_become_page_events_in_page_pixels() {
        let program = canvas(false);
        let mut state = MouseState::default();
        let press = mouse::Event::ButtonPressed(mouse::Button::Left);
        let got = say(&program, &mut state, press, Point::new(30.0, 50.0)).unwrap();
        assert_eq!((got.page, got.event), (2, PageEvent::Press));
        assert_eq!((got.at.x, got.at.y), (20.0, 30.0));
        // a drag may leave the page and still reaches it
        let moved = mouse::Event::CursorMoved {
            position: Point::new(300.0, 300.0),
        };
        let got = say(&program, &mut state, moved, Point::new(300.0, 300.0)).unwrap();
        assert_eq!(got.event, PageEvent::Hover);
        let up = mouse::Event::ButtonReleased(mouse::Button::Left);
        let got = say(&program, &mut state, up, Point::new(300.0, 300.0)).unwrap();
        assert_eq!(got.event, PageEvent::Release);
        // without a button the pointer outside the page says nothing
        assert!(say(&program, &mut state, moved, Point::new(300.0, 300.0)).is_none());
    }

    #[test]
    fn a_drag_that_ends_outside_the_page_area_is_still_released() {
        let program = canvas(false);
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(100.0, 100.0));
        for cursor in [
            mouse::Cursor::Levitating(Point::new(300.0, 300.0)),
            mouse::Cursor::Unavailable,
        ] {
            let mut state = MouseState::default();
            let press = mouse::Event::ButtonPressed(mouse::Button::Left);
            say(&program, &mut state, press, Point::new(30.0, 50.0)).unwrap();
            let up = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
            let action = program.update(&mut state, &up, bounds, cursor).unwrap();
            let got = action.into_inner().0.unwrap();
            assert_eq!(got.event, PageEvent::Release);
            let expected = if cursor == mouse::Cursor::Unavailable {
                (20.0, 30.0)
            } else {
                (290.0, 280.0)
            };
            assert_eq!((got.at.x, got.at.y), expected);
        }
    }

    #[test]
    fn leaving_the_page_is_told_once_and_ctrl_wheel_zooms() {
        let program = canvas(true);
        let mut state = MouseState::default();
        let inside = Point::new(30.0, 50.0);
        let moved = |position| mouse::Event::CursorMoved { position };
        let got = say(&program, &mut state, moved(inside), inside).unwrap();
        assert_eq!(got.event, PageEvent::Hover);
        let outside = Point::new(500.0, 50.0);
        let got = say(&program, &mut state, moved(outside), outside).unwrap();
        assert_eq!(got.event, PageEvent::Leave);
        assert!(say(&program, &mut state, moved(outside), outside).is_none());
        let wheel = mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 2.0 },
        };
        let got = say(&program, &mut state, wheel, inside).unwrap();
        assert_eq!(got.event, PageEvent::Zoom(2.0));
        // without Ctrl the wheel scrolls the strip instead
        assert!(say(&canvas(false), &mut state, wheel, inside).is_none());
    }
}
