//! The program: one Slint window over the open documents.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use pdftouch_app::slintapp;

fn main() -> Result<(), slint::PlatformError> {
    // "Open with" and a file dragged on the program's icon hand the files over as arguments
    let files: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    slintapp::run(files)
}
