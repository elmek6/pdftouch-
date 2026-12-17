//! The native file windows (`rfd`) behind the trait of `pdftouch_ui::filedialog`.

use std::path::PathBuf;

use pdftouch_ui::filedialog::{FileDialogs, FileRequest};

/// The file windows of the operating system.
pub struct Native;

/// The `rfd` window that matches a request.
fn dialog(request: &FileRequest) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    for filter in &request.filters {
        dialog = dialog.add_filter(&filter.name, &filter.extensions);
    }
    if let Some(folder) = &request.directory {
        dialog = dialog.set_directory(folder);
    }
    if let Some(name) = &request.file_name {
        dialog = dialog.set_file_name(name);
    }
    dialog
}

impl FileDialogs for Native {
    fn pick_files(&self, request: &FileRequest) -> Option<Vec<PathBuf>> {
        dialog(request).pick_files()
    }

    fn pick_file(&self, request: &FileRequest) -> Option<PathBuf> {
        dialog(request).pick_file()
    }

    fn save_file(&self, request: &FileRequest) -> Option<PathBuf> {
        dialog(request).save_file()
    }
}
