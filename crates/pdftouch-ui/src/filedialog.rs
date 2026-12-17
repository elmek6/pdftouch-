//! A window-library-independent request for the native file windows.
//!
//! The front end installs the real file windows once ([`install`]); without one (tests,
//! headless runs) every request is answered with "nothing chosen".

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One file type offered by a file window.
#[derive(Clone)]
pub struct FileFilter {
    /// The name shown for the type.
    pub name: String,
    /// Its filename extensions, without a leading dot.
    pub extensions: Vec<String>,
}

/// What a front end shows when asked.
#[derive(Clone, Default)]
pub struct FileRequest {
    /// The folder the window starts in.
    pub directory: Option<PathBuf>,
    /// The suggested name (save windows).
    pub file_name: Option<String>,
    /// The file types offered.
    pub filters: Vec<FileFilter>,
}

/// The file windows a front end can show.
pub trait FileDialogs: Sync + Send {
    /// Choose zero or more files to open.
    fn pick_files(&self, request: &FileRequest) -> Option<Vec<PathBuf>>;

    /// Choose one file to open.
    fn pick_file(&self, request: &FileRequest) -> Option<PathBuf>;

    /// Choose where to save one file.
    fn save_file(&self, request: &FileRequest) -> Option<PathBuf>;
}

static BACKEND: OnceLock<&'static dyn FileDialogs> = OnceLock::new();

/// Install the front end's file windows (the first call wins).
pub fn install(backend: &'static dyn FileDialogs) {
    let _ = BACKEND.set(backend);
}

/// A file window being described; the chain ends in `pick_files`, `pick_file` or `save_file`.
#[derive(Default)]
pub struct FileDialog {
    request: FileRequest,
}

impl FileDialog {
    /// A window with no folder, name or filter yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Offer one file type.
    pub fn add_filter(mut self, name: &str, extensions: &[&str]) -> Self {
        self.request.filters.push(FileFilter {
            name: name.to_owned(),
            extensions: extensions.iter().map(|ext| (*ext).to_owned()).collect(),
        });
        self
    }

    /// Start in this folder.
    pub fn set_directory(mut self, directory: impl AsRef<Path>) -> Self {
        self.request.directory = Some(directory.as_ref().to_path_buf());
        self
    }

    /// Suggest this file name.
    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.request.file_name = Some(name.into());
        self
    }

    /// Choose zero or more files.
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        BACKEND.get()?.pick_files(&self.request)
    }

    /// Choose one file.
    pub fn pick_file(self) -> Option<PathBuf> {
        BACKEND.get()?.pick_file(&self.request)
    }

    /// Choose where to save.
    pub fn save_file(self) -> Option<PathBuf> {
        BACKEND.get()?.save_file(&self.request)
    }
}
