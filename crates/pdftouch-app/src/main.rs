//! The program: one window over the open documents.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pdftouch_app::app::{PdfTouch, WINDOW_TITLE};
use pdftouch_app::store::Store;

fn main() -> eframe::Result {
    // the window comes back the size it was closed at
    let window = Store::open().window();
    let (width, height) = window.map_or((1100.0, 760.0), |window| (window.width, window.height));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            // the window draws its own title bar, where the tabs sit
            .with_decorations(false)
            .with_inner_size([width, height])
            .with_maximized(window.is_some_and(|window| window.maximized))
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };
    // "Open with" and a file dragged on the program's icon hand the files over as arguments
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(move |cc| Ok(Box::new(PdfTouch::new(cc, files)))),
    )
}
