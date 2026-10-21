//! The window that asks for the password of a locked file, for Open and for Import Page(s).

use std::path::PathBuf;

use eframe::egui::{self, Id};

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
    password: String,
    /// The last try was wrong.
    again: bool,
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

    /// Draw the window and act on the answer.
    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell) -> Step {
        let name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let error_color = ctx.style().visuals.error_fg_color;
        let mut answer = None;
        let modal = egui::Modal::new(Id::new("password")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading("Password");
            ui.add_space(6.0);
            ui.label(format!("\"{name}\" is password protected."));
            if self.again {
                ui.colored_label(error_color, "Wrong password.");
            }
            ui.add_space(6.0);
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.password)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
            if !self.focused {
                field.request_focus();
                self.focused = true;
            }
            let entered =
                field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || entered {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            None => Step::Asking,
            Some(false) => Step::Done,
            Some(true) => self.try_password(shell),
        }
    }

    /// Use what was typed: a wrong password asks again, anything else ends the window.
    fn try_password(&mut self, shell: &mut Shell) -> Step {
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
