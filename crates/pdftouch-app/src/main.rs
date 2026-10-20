//! The program: one window over the open documents.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pdftouch_app::app::{PdfTouch, WINDOW_TITLE};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size([1100.0, 760.0])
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
