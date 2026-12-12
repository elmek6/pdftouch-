//! The Slint front end's `rfd` adapter for native file windows.

use std::path::{Path, PathBuf};

use pdftouch_ui::filedialog::{FileDialogs, FileFilter};

/// The Slint front end's native file windows.
pub struct RfdFileDialogs;

impl FileDialogs for RfdFileDialogs {
    fn open_files(&self, directory: Option<&Path>, filters: &[FileFilter]) -> Option<Vec<PathBuf>> {
        configured(directory, filters).pick_files()
    }

    fn open_file(&self, directory: Option<&Path>, filters: &[FileFilter]) -> Option<PathBuf> {
        configured(directory, filters).pick_file()
    }

    fn save_file(
        &self,
        directory: Option<&Path>,
        file_name: Option<&str>,
        filters: &[FileFilter],
    ) -> Option<PathBuf> {
        let mut dialog = configured(directory, filters);
        if let Some(file_name) = file_name {
            dialog = dialog.set_file_name(file_name);
        }
        dialog.save_file()
    }
}

fn configured(directory: Option<&Path>, filters: &[FileFilter]) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    for filter in filters {
        dialog = dialog.add_filter(filter.name, filter.extensions);
    }
    dialog
}
