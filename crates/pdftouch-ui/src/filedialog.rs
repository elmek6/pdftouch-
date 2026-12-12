//! A window-library-independent request for native file windows.

use std::path::{Path, PathBuf};

/// One file type offered by a file window.
#[derive(Clone, Copy)]
pub struct FileFilter {
    /// The name shown for the type.
    pub name: &'static str,
    /// Its filename extensions, without a leading dot.
    pub extensions: &'static [&'static str],
}

/// The file windows the front end can show.
pub trait FileDialogs {
    /// Choose zero or more files to open.
    fn open_files(&self, directory: Option<&Path>, filters: &[FileFilter]) -> Option<Vec<PathBuf>>;

    /// Choose one file to open.
    fn open_file(&self, directory: Option<&Path>, filters: &[FileFilter]) -> Option<PathBuf>;

    /// Choose where to save one file.
    fn save_file(
        &self,
        directory: Option<&Path>,
        file_name: Option<&str>,
        filters: &[FileFilter],
    ) -> Option<PathBuf>;
}
