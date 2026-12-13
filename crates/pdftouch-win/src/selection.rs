//! Small, window-independent conversions used by the Win32 page selection bridge.

use pdftouch_ui::view::{Modifiers, Point};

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
    use super::{band_rect, modifiers, page_point};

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
}
