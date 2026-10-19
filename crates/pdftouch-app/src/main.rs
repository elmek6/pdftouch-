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
    eframe::run_native(
        WINDOW_TITLE,
        options,
        Box::new(|cc| Ok(Box::new(PdfTouch::new(cc)))),
    )
}
