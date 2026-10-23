//! The Slint program: one window over the open documents (stage S2 of the move away from
//! `egui`; the `egui` program `pdftouch` stays until Slint has everything it has).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pdftouch_app::slintapp;

fn main() -> Result<(), slint::PlatformError> {
    // "Open with" and a file dragged on the program's icon hand the files over as arguments
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    slintapp::run(files)
}
