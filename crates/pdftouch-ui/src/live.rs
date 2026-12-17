//! Live mode (`docs/MCP.md`, M6a): the MCP server inside the window. No window library here;
//! the Slint front end passes the lines from the pipe ([`crate::pipe`]) and writes the replies.
//!
//! The tools are `pdftouch-mcp`'s own [`Server`] (the very code of the headless server): for each
//! call the window lends its open documents ([`crate::shell::LiveDocs`]) and takes them back.
//! What only the window can do is done here: `run_action` (a command of the menus) and the
//! user's answer to a write (the Allow/Deny window, [`Dialog::Approve`]).
//!
//! Undo is shared (principle 12): the tools' steps are marked `ai`, the window's `user`, on the
//! one stack of the document; Ctrl+Z and the tool `undo` both take back the newest step.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use pdftouch_doc::Author;
use pdftouch_mcp::{
    ActionRequest, Config, ErrorCode, FocusedField, Server, ToolError, ToolOutput, UiMode, UiState,
    WindowCall, handle_line_deferred, pump,
};

use crate::action::Action;
use crate::controller::{Controller, Dialog};
use crate::shell::{LiveDocs, Mode};

/// The window's MCP server.
pub struct Live {
    server: Server,
    /// Calls only the window itself can answer (pictures, virtual input), for the window.
    window_work: Vec<ActionRequest>,
}

impl Live {
    /// A server whose files are below the project folder only (user decision 2026-11-18: for
    /// now the assistant works in the folder we work in); writing is asked about in the window.
    pub fn new() -> Self {
        Self::with_roots(&[project_folder()])
    }

    /// A server whose files are below these folders (tests give their own).
    pub fn with_roots(roots: &[PathBuf]) -> Self {
        let config = Config::new(roots, false)
            .unwrap_or_default()
            .allowing_write(true)
            .living(true);
        let names = Action::all().into_iter().map(Action::mcp_name).collect();
        Self {
            server: Server::with_config(config).with_actions(names),
            window_work: Vec::new(),
        }
    }

    /// Answer one line from the assistant. Returns the reply lines (none for a notification, a
    /// parked `wait` or a write waiting for the user, which are answered later by [`Self::pump`]).
    pub fn handle(&mut self, ctl: &mut Controller, line: &str) -> Vec<String> {
        let mut replies: Vec<String> = self
            .lent(ctl, |server| handle_line_deferred(server, line))
            .into_iter()
            .collect();
        for request in self.server.take_actions() {
            match &request.call {
                WindowCall::RunAction(name) => {
                    replies.push(request.reply(run_action(ctl, name)));
                }
                _ => self.window_work.push(request),
            }
        }
        self.ask(ctl);
        replies
    }

    /// The calls the window answers itself (`screenshot`, `mouse`, `key`, `type_text`,
    /// `ui_state`), oldest first. Answer each with [`ActionRequest::reply`].
    pub fn take_window_work(&mut self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.window_work)
    }

    /// Whether [`Self::pump`] has anything to do (a job, a parked `wait`, a question).
    pub fn has_work(&self, ctl: &Controller) -> bool {
        self.server.has_work() || ctl.approval_answer.is_some()
    }

    /// Hand the user's answer to the server, move the jobs a step, and return the replies that
    /// are due.
    pub fn pump(&mut self, ctl: &mut Controller) -> Vec<String> {
        if let Some((job, allow)) = ctl.approval_answer.take() {
            self.server.answer(job, allow);
        }
        let replies = self.lent(ctl, pump);
        self.ask(ctl);
        replies
    }

    /// Runs `work` with the window's documents lent to the server.
    fn lent<T>(&mut self, ctl: &mut Controller, work: impl FnOnce(&mut Server) -> T) -> T {
        let own = self.server.lend_store(Box::new(ctl.shell.lend_docs()));
        let value = work(&mut self.server);
        let lent = self.server.lend_store(own);
        if let Some(docs) = LiveDocs::from_store(lent) {
            ctl.shell.take_back(docs);
        }
        value
    }

    /// Show the question of a write that waits for the user, unless another window is open;
    /// drop the question when its job is gone (cancelled).
    fn ask(&mut self, ctl: &mut Controller) {
        let waiting = self.server.approval();
        match (&ctl.dialog, waiting) {
            (None, Some(approval)) => ctl.dialog = Some(Dialog::Approve(approval)),
            (Some(Dialog::Approve(shown)), now) if now.as_ref() != Some(shown) => {
                ctl.dialog = now.map(Dialog::Approve);
            }
            _ => {}
        }
    }
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

fn refused(code: ErrorCode, message: impl Into<String>, hint: impl Into<String>) -> ToolError {
    ToolError::new(code, message, hint)
}

/// `run_action`: a command of the menus, as if the user had chosen it, but marked `ai` in the
/// history.
fn run_action(ctl: &mut Controller, name: &str) -> Result<ToolOutput, ToolError> {
    let Some(action) = Action::from_mcp_name(name) else {
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!("no command named {:?}", name),
            "the names are in the enum of run_action in tools/list",
        ));
    };
    if let Some(why) = action.live_refusal() {
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!("{} cannot be run by the assistant: {why}", name),
            why,
        ));
    }
    if !action.ready() {
        return Err(refused(
            ErrorCode::Unavailable,
            format!("{} is not written yet", name),
            "use the tools instead",
        ));
    }
    if ctl.dialog.is_some() {
        return Err(refused(
            ErrorCode::Unavailable,
            "a window of PDF Touch+ waits for the user",
            "status() shows waiting_for; try again when the user has answered",
        )
        .retryable());
    }
    if !ctl.enabled(action) {
        return Err(refused(
            ErrorCode::Unavailable,
            format!("{} is not possible now (it is greyed out)", name),
            "open a document, select an object, or switch to Edit mode first",
        ));
    }
    let author = |ctl: &mut Controller, by: Author| {
        if let Some(open) = ctl.shell.current_mut() {
            open.document.set_author(by);
        }
    };
    author(ctl, Author::Ai);
    ctl.perform(action);
    ctl.open_wanted_dialogs();
    author(ctl, Author::User);
    if ctl.dialog.take().is_some() {
        // a command that was not known to ask still asked: the window is not left waiting
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!("{} opens a window", name),
            "use the tools instead",
        ));
    }
    Ok(ToolOutput::Empty)
}

/// How long after the user's own mouse or keyboard use virtual input waits (`busy`), so that
/// it does not break into what the user is doing.
pub const USER_QUIET: Duration = Duration::from_secs(1);

/// Whether virtual input may go to the window now. A question to the user (Allow/Deny) is the
/// user's alone to answer; a minimized window takes nothing; a user at work is not disturbed.
pub fn input_gate(
    ctl: &Controller,
    minimized: bool,
    last_user_input: Option<Instant>,
    now: Instant,
) -> Result<(), ToolError> {
    if matches!(ctl.dialog, Some(Dialog::Approve(_))) {
        return Err(refused(
            ErrorCode::DeniedByUser,
            "a question to the user is open: only the user can answer this",
            "wait for the user's answer (status() shows waiting_for)",
        ));
    }
    if minimized {
        return Err(minimized_error());
    }
    if let Some(last) = last_user_input
        && now.saturating_duration_since(last) < USER_QUIET
    {
        return Err(refused(
            ErrorCode::Busy,
            "the user is using the window right now",
            "try again in a moment",
        )
        .retryable());
    }
    Ok(())
}

/// The error of a picture or input while the window is minimized.
pub fn minimized_error() -> ToolError {
    refused(
        ErrorCode::Unavailable,
        "the PDF Touch+ window is minimized",
        "ask the user to restore the window",
    )
}

/// `type_text`'s limit.
pub fn check_text(text: &str) -> Result<(), ToolError> {
    let count = text.chars().count();
    if count == 0 || count > pdftouch_mcp::MAX_TYPE_TEXT {
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!(
                "text has {count} characters; 1 to {} are taken",
                pdftouch_mcp::MAX_TYPE_TEXT
            ),
            "type a long text in parts",
        ));
    }
    Ok(())
}

/// What `ui_state` answers, from the controller and what only the window knows.
pub fn ui_state(ctl: &Controller, focused: Option<FocusedField>, minimized: bool) -> UiState {
    let shell = &ctl.shell;
    let open = shell.current();
    UiState {
        dialog: ctl.dialog.as_ref().map(|dialog| dialog.name().to_owned()),
        focused,
        mode: match shell.mode() {
            Mode::View => UiMode::View,
            Mode::Edit => UiMode::Edit,
        },
        tool: format!("{:?}", shell.tool()),
        current_doc: open.map(|open| open.key),
        page: open.map(|open| {
            u64::try_from(open.page)
                .unwrap_or(u64::MAX)
                .saturating_add(1)
        }),
        zoom_percent: open.map(|open| {
            let percent = (open.zoom * 100.0).round();
            if percent.is_finite() && percent >= 0.0 && percent <= f64::from(u32::MAX) {
                percent as u32
            } else {
                0
            }
        }),
        selection: shell.selection().to_vec(),
        minimized,
    }
}

/// The folder the program was built in (the workspace: two folders above this crate), the only
/// folder the assistant may read and write in live mode.
pub fn project_folder() -> PathBuf {
    let crate_folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    crate_folder
        .parent()
        .and_then(|crates| crates.parent())
        .map(PathBuf::from)
        .unwrap_or(crate_folder)
}
