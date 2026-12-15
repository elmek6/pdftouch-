//! The window-independent part of starting the program: the files on the command line and the
//! size the window opens with (stored in points, 96 to the inch, as the Slint program stores it,
//! so both programs share the setting).

use std::ffi::OsString;
use std::path::PathBuf;

use pdftouch_ui::store::WindowState;

/// The work area of the screen the window opens on, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Where and how large the window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The client width and height, in pixels.
    pub client: (i32, i32),
    /// Whether the window starts in the work area's corner (it nearly fills the area).
    pub corner: bool,
    /// Whether the window opens maximized.
    pub maximized: bool,
    /// The stored top left corner of the window, in screen pixels (not yet checked against the
    /// screens: see [`title_probe`]).
    pub origin: Option<(i32, i32)>,
}

/// The patch of the title bar that must be on some screen for a stored position to be used:
/// 64 x 32 pixels in the middle of the window's top edge. A monitor that has gone leaves the
/// patch on no screen, and the stored position is then ignored.
pub fn title_probe(origin: (i32, i32), outer_width: i32) -> (i32, i32, i32, i32) {
    let middle = origin.0.saturating_add(outer_width / 2);
    (
        middle.saturating_sub(32),
        origin.1,
        middle.saturating_add(32),
        origin.1.saturating_add(32),
    )
}

/// The files the command line names: every argument after the program's own name, in order.
/// Empty arguments are no file.
pub fn files_of_arguments(arguments: impl IntoIterator<Item = OsString>) -> Vec<PathBuf> {
    arguments
        .into_iter()
        .filter(|argument| !argument.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// A size in points for a size in pixels on a screen of `dpi`, never below the smallest window
/// the program asks for.
pub fn stored_size(client: (i32, i32), dpi: u32) -> (f32, f32) {
    (
        to_points(client.0, dpi).max(WindowState::MIN.0),
        to_points(client.1, dpi).max(WindowState::MIN.1),
    )
}

/// Points to pixels on a screen of `dpi`.
pub fn to_pixels(points: f32, dpi: u32) -> i32 {
    (points * dpi.max(1) as f32 / 96.0).round() as i32
}

/// Pixels to points on a screen of `dpi`.
pub fn to_points(pixels: i32, dpi: u32) -> f32 {
    pixels as f32 * 96.0 / dpi.max(1) as f32
}

/// The window's placement for the stored size `saved`, cut to the work area (`None` when the
/// screen is unknown). A window that nearly fills the area starts in its corner, so that it does
/// not hang below the taskbar.
pub fn placement(saved: WindowState, work: Option<WorkArea>, dpi: u32) -> Placement {
    let room = work.map(|area| (to_points(area.width, dpi), to_points(area.height, dpi)));
    let fitted = match room {
        Some(room) => saved.fit_into(room),
        None => saved,
    };
    let corner = room
        .is_some_and(|(width, height)| fitted.width > 0.9 * width || fitted.height > 0.9 * height);
    Placement {
        client: (to_pixels(fitted.width, dpi), to_pixels(fitted.height, dpi)),
        corner,
        maximized: saved.maximized,
        origin: saved.position,
    }
}

/// The outer size of a window whose client area is `client`, given the frame (outer size minus
/// client size) that the window has with its menu and borders.
pub fn outer_size(client: (i32, i32), frame: (i32, i32)) -> (i32, i32) {
    (
        client.0.saturating_add(frame.0),
        client.1.saturating_add(frame.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(width: i32, height: i32) -> Option<WorkArea> {
        Some(WorkArea {
            left: 0,
            top: 0,
            width,
            height,
        })
    }

    #[test]
    fn the_files_are_the_arguments_in_order_without_empty_ones() {
        let arguments = ["a.pdf", "", "b folder\\c.pdf"].map(OsString::from);
        assert_eq!(
            files_of_arguments(arguments),
            vec![PathBuf::from("a.pdf"), PathBuf::from("b folder\\c.pdf")]
        );
        assert!(files_of_arguments(Vec::<OsString>::new()).is_empty());
    }

    #[test]
    fn points_and_pixels_convert_both_ways() {
        assert_eq!(to_pixels(1280.0, 96), 1280);
        assert_eq!(to_pixels(1280.0, 144), 1920);
        assert_eq!(to_points(1920, 144), 1280.0);
        assert_eq!(to_pixels(0.0, 0), 0, "a zero dpi is read as one");
    }

    #[test]
    fn a_stored_size_is_never_below_the_smallest_window() {
        let (width, height) = stored_size((100, 50), 96);
        assert_eq!((width, height), WindowState::MIN);
        assert_eq!(stored_size((1000, 800), 120), (800.0, 640.0));
    }

    #[test]
    fn a_stored_size_is_cut_to_the_work_area() {
        let saved = WindowState {
            width: 3000.0,
            height: 2000.0,
            maximized: false,
            position: None,
        };
        let placed = placement(saved, work(1920, 1040), 96);
        assert_eq!(placed.client, (1920, 1040));
        assert!(
            placed.corner,
            "a window that fills the area starts in its corner"
        );
        assert!(!placed.maximized);
    }

    #[test]
    fn a_small_window_keeps_its_place_and_its_maximized_state() {
        let saved = WindowState {
            width: 800.0,
            height: 600.0,
            maximized: true,
            position: None,
        };
        let placed = placement(saved, work(1920, 1040), 96);
        assert_eq!(placed.client, (800, 600));
        assert!(!placed.corner);
        assert!(placed.maximized);
    }

    #[test]
    fn without_a_known_screen_the_stored_size_is_used_as_it_is() {
        let saved = WindowState {
            width: 1500.0,
            height: 900.0,
            maximized: false,
            position: None,
        };
        let placed = placement(saved, None, 96);
        assert_eq!(placed.client, (1500, 900));
        assert!(!placed.corner);
    }

    #[test]
    fn the_stored_position_goes_to_the_placement() {
        let saved = WindowState {
            width: 800.0,
            height: 600.0,
            maximized: false,
            position: Some((-1500, 30)),
        };
        assert_eq!(
            placement(saved, work(1920, 1040), 96).origin,
            Some((-1500, 30))
        );
    }

    #[test]
    fn the_title_probe_is_in_the_middle_of_the_top_edge() {
        assert_eq!(title_probe((100, 50), 800), (468, 50, 532, 82));
        let far = title_probe((i32::MAX, i32::MAX), i32::MAX);
        assert!(far.2 >= far.0 && far.3 >= far.1, "no overflow");
    }

    #[test]
    fn the_frame_is_added_to_the_client_size() {
        assert_eq!(outer_size((800, 600), (16, 39)), (816, 639));
        assert_eq!(outer_size((i32::MAX, 1), (1, 1)), (i32::MAX, 2));
    }
}
