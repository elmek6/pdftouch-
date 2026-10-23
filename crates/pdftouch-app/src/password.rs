//! The window that asks for the password of a locked file, for Open and for Import Page(s):
//! what it asks and what a try does. `dialogs` draws it.

use std::path::PathBuf;

use crate::shell::{OpenError, Shell, SourceFile};

/// What the file is wanted for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// File > Open.
    Open,
    /// Document > Import Page(s).
    Import,
}

/// What the window did this frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Still asking.
    Asking,
    /// Given up, or the file opened (or failed) and said so in the status bar.
    Done,
    /// The file to import is unlocked: the Import window comes next.
    Unlocked(PathBuf, SourceFile),
}

/// The password window and what has been typed in it.
#[derive(Debug, Clone)]
pub struct PasswordDialog {
    path: PathBuf,
    purpose: Purpose,
    /// What has been typed.
    pub password: String,
    /// The last try was wrong.
    pub again: bool,
    focused: bool,
}

impl PasswordDialog {
    /// A window for a locked file.
    pub fn new(path: PathBuf, purpose: Purpose) -> Self {
        Self {
            path,
            purpose,
            password: String::new(),
            again: false,
            focused: false,
        }
    }

    /// The file's name, as the window shows it.
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// `true` once, the first time the window is drawn after it opened or a try failed: the
    /// password field should take the keyboard.
    pub fn take_focus(&mut self) -> bool {
        !std::mem::replace(&mut self.focused, true)
    }

    /// Use what was typed: a wrong password asks again, anything else ends the window.
    pub fn try_password(&mut self, shell: &mut Shell) -> Step {
        match self.purpose {
            Purpose::Open => match shell.open_with_password(&self.path, &self.password) {
                Ok(said) => {
                    shell.say(said);
                    Step::Done
                }
                Err(OpenError::Password) => self.wrong(),
                Err(error) => {
                    shell.say(error.said(&self.path));
                    Step::Done
                }
            },
            Purpose::Import => match shell.inspect_pdf(&self.path, &self.password) {
                Ok(source) => Step::Unlocked(self.path.clone(), source),
                Err(OpenError::Password) => self.wrong(),
                Err(error) => {
                    shell.say(error.said(&self.path));
                    Step::Done
                }
            },
        }
    }

    fn wrong(&mut self) -> Step {
        self.again = true;
        self.password.clear();
        self.focused = false;
        Step::Asking
    }
}
