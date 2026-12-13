//! Small, window-independent conversions used by the Win32 page selection bridge.

use pdftouch_ui::gesture::Cursor as GestureCursor;
use pdftouch_ui::shell::Tool;
use pdftouch_ui::view::{Modifiers, Point, ResizeCursor};

/// A native Windows cursor selected from the window-library-independent gesture state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCursor {
    Arrow,
    Hand,
    Crosshair,
    SizeAll,
    SizeNWSE,
    SizeNESW,
    SizeWE,
    SizeNS,
}

/// Map the shared gesture's pointer shape and active tool to a native cursor.
pub fn window_cursor(cursor: Option<GestureCursor>, tool: Tool) -> WindowCursor {
    match cursor {
        Some(GestureCursor::Move | GestureCursor::Grabbing) => WindowCursor::SizeAll,
        Some(GestureCursor::PointingHand) => WindowCursor::Hand,
        Some(GestureCursor::Crosshair) => WindowCursor::Crosshair,
        Some(GestureCursor::Resize(ResizeCursor::DiagonalDown)) => WindowCursor::SizeNWSE,
        Some(GestureCursor::Resize(ResizeCursor::DiagonalUp)) => WindowCursor::SizeNESW,
        Some(GestureCursor::Resize(ResizeCursor::Horizontal)) => WindowCursor::SizeWE,
        Some(GestureCursor::Resize(ResizeCursor::Vertical)) => WindowCursor::SizeNS,
        None if tool != Tool::Select => WindowCursor::Crosshair,
        None => WindowCursor::Arrow,
    }
}

/// An arrow key that can move the selected objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowKey {
    Left,
    Right,
    Up,
    Down,
}

/// The logical direction consumed by [`pdftouch_ui::gesture::Pointer::nudge`].
pub fn nudge_step(key: ArrowKey) -> (f64, f64) {
    match key {
        ArrowKey::Left => (-1.0, 0.0),
        ArrowKey::Right => (1.0, 0.0),
        ArrowKey::Up => (0.0, -1.0),
        ArrowKey::Down => (0.0, 1.0),
    }
}

/// Turn a device-pixel location into the logical page-view coordinates used by `gesture`.
pub fn page_point(x: i32, y: i32, page_left: i32, page_top: i32, dpi: u32) -> Option<Point> {
    let scale = f64::from(dpi.clamp(48, 960)) / 96.0;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some(Point::new(
        f64::from(x.saturating_sub(page_left)) / scale,
        f64::from(y.saturating_sub(page_top)) / scale,
    ))
}

/// The normalized device-pixel rectangle of a rubber-band drag.
#[cfg(test)]
pub fn band_rect(start: (i32, i32), end: (i32, i32)) -> pdftouch_ui::view::Rect {
    pdftouch_ui::view::Rect::from_corners(
        Point::new(f64::from(start.0), f64::from(start.1)),
        Point::new(f64::from(end.0), f64::from(end.1)),
    )
}

/// The modifier state consumed by the shared gesture state machine.
pub fn modifiers(ctrl: bool, shift: bool, alt: bool) -> Modifiers {
    Modifiers { ctrl, shift, alt }
}

#[cfg(test)]
mod tests {
    use super::{
        ArrowKey, WindowCursor, band_rect, modifiers, nudge_step, page_point, window_cursor,
    };
    use pdftouch_ui::gesture::Cursor;
    use pdftouch_ui::shell::Tool;
    use pdftouch_ui::view::ResizeCursor;

    #[test]
    fn device_pixel_becomes_page_view_pixel() {
        let point = page_point(160, 260, 100, 200, 144).expect("fixed DPI is valid");
        assert_eq!((point.x, point.y), (40.0, 40.0));
    }

    #[test]
    fn band_is_normalized_regardless_of_drag_direction() {
        let band = band_rect((40, 30), (10, 70));
        assert_eq!(
            (band.left, band.top, band.right, band.bottom),
            (10.0, 30.0, 40.0, 70.0)
        );
    }

    #[test]
    fn modifier_mapping_preserves_multi_selection_and_underlying_hit() {
        let keys = modifiers(true, true, true);
        assert!(keys.adds());
        assert!(keys.alt);
    }

    #[test]
    fn arrow_keys_have_point_nudge_directions() {
        assert_eq!(nudge_step(ArrowKey::Left), (-1.0, 0.0));
        assert_eq!(nudge_step(ArrowKey::Down), (0.0, 1.0));
    }

    #[test]
    fn gesture_cursor_maps_to_native_size_and_tool_shapes() {
        assert_eq!(
            window_cursor(Some(Cursor::Move), Tool::Select),
            WindowCursor::SizeAll
        );
        assert_eq!(
            window_cursor(
                Some(Cursor::Resize(ResizeCursor::DiagonalDown)),
                Tool::Select,
            ),
            WindowCursor::SizeNWSE
        );
        assert_eq!(window_cursor(None, Tool::Line), WindowCursor::Crosshair);
        assert_eq!(window_cursor(None, Tool::Select), WindowCursor::Arrow);
    }
}
