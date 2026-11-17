//! Live mode (`docs/MCP.md`, M6a): the MCP server inside the window. No window library here;
//! [`crate::slintapp`] passes the lines from the pipe ([`crate::pipe`]) and writes the replies.
//!
//! The tools are `pdftouch-mcp`'s own [`Server`] (the very code of the headless server): for each
//! call the window lends its open documents ([`crate::shell::LiveDocs`]) and takes them back.
//! What only the window can do is done here: `run_action` (a command of the menus) and the
//! user's answer to a write (the Allow/Deny window, [`Dialog::Approve`]).
//!
//! Undo is shared (principle 12): the tools' steps are marked `ai`, the window's `user`, on the
//! one stack of the document; Ctrl+Z and the tool `undo` both take back the newest step.

use std::path::PathBuf;

use pdftouch_doc::Author;
use pdftouch_mcp::{
    ActionRequest, Config, ErrorCode, Server, ToolError, ToolOutput, handle_line_deferred, pump,
};

use crate::action::Action;
use crate::controller::{Controller, Dialog};
use crate::shell::LiveDocs;

/// The window's MCP server.
pub struct Live {
    server: Server,
}

impl Live {
    /// A server whose files are below the user's own folder (`USERPROFILE`); writing is asked
    /// about in the window.
    pub fn new() -> Self {
        let roots: Vec<PathBuf> = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .into_iter()
            .collect();
        Self::with_roots(&roots)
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
            replies.push(request.reply(run_action(ctl, &request)));
        }
        self.ask(ctl);
        replies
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
fn run_action(ctl: &mut Controller, request: &ActionRequest) -> Result<ToolOutput, ToolError> {
    let Some(action) = Action::from_mcp_name(&request.action) else {
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!("no command named {:?}", request.action),
            "the names are in the enum of run_action in tools/list",
        ));
    };
    if let Some(why) = action.live_refusal() {
        return Err(refused(
            ErrorCode::InvalidArgument,
            format!("{} cannot be run by the assistant: {why}", request.action),
            why,
        ));
    }
    if !action.ready() {
        return Err(refused(
            ErrorCode::Unavailable,
            format!("{} is not written yet", request.action),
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
            format!("{} is not possible now (it is greyed out)", request.action),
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
            format!("{} opens a window", request.action),
            "use the tools instead",
        ));
    }
    Ok(ToolOutput::Empty)
}
