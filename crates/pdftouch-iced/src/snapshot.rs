//! What the bars show, read from the controller after each change.
//!
//! `Controller::enabled` needs `&mut`, so the menu, toolbar and status bar cannot ask it while
//! the window is drawn: [`Snapshot::take`] asks once per change and the views read the copy.

use std::collections::HashMap;

use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{Controller, Dialog};
use pdftouch_ui::menu::{CONTEXT_MENU, EDIT_BAR, Entry, FORM_BAR, Menu, STANDARD_BAR, VIEW_BAR};
use pdftouch_ui::shell::Mode;

use crate::live::ASK_BASE;

/// What one command looks like now.
#[derive(Debug, Clone)]
pub struct Line {
    /// The name in a menu.
    pub label: String,
    /// The short name on a toolbar button that has no icon.
    pub short: String,
    /// The hover text.
    pub tip: String,
    /// The command can be carried out.
    pub enabled: bool,
    /// A switch: whether it is on.
    pub checked: Option<bool>,
    /// A toolbar button shown pressed.
    pub on: bool,
    /// The first shortcut, as text.
    pub chord: Option<String>,
}

/// One open document's tab.
#[derive(Debug, Clone)]
pub struct Tab {
    /// The file name.
    pub name: String,
    /// The path, or the name.
    pub tip: String,
    /// Unsaved changes.
    pub dirty: bool,
    /// The document shown.
    pub current: bool,
    /// A picture rather than a PDF.
    pub picture: bool,
}

/// The bars' state.
#[derive(Debug, Default)]
pub struct Snapshot {
    /// Every command a bar or menu has.
    pub lines: HashMap<Action, Line>,
    /// The recent files, newest first, as names.
    pub recent: Vec<String>,
    /// The open documents.
    pub tabs: Vec<Tab>,
    /// Edit mode (else View).
    pub edit: bool,
    /// A document is shown.
    pub has_doc: bool,
    /// The tab strip is a list down the left side.
    pub tabs_vertical: bool,
    /// The search: which hit and of how many.
    pub find: Option<(usize, usize)>,
    /// The page box.
    pub page_box: String,
    /// The zoom box.
    pub zoom: String,
    /// The number of pages.
    pub pages: usize,
    /// Continuous scrolling.
    pub continuous: bool,
    /// The AI gate: switched on, an assistant is talking, and what it says (port, token, error).
    pub ai_access: bool,
    pub ai_connected: bool,
    /// An assistant's write waits for Allow or Deny.
    pub ai_write: bool,
    pub ai_gate: String,
    /// The thumbnail panel is on.
    pub thumbs: bool,
    /// The property panel is on.
    pub props: bool,
    /// The current document is a form that can be filled in.
    pub fillable: bool,
}

/// Every command that appears in a menu or bar.
fn listed() -> Vec<Action> {
    fn collect(entries: &[Entry], out: &mut Vec<Action>) {
        for entry in entries {
            match entry {
                Entry::Command(action) => out.push(*action),
                Entry::Separator => {}
                Entry::Submenu(submenu) => collect(submenu.entries(), out),
            }
        }
    }
    let mut out = vec![
        Action::FirstPage,
        Action::PreviousPage,
        Action::NextPage,
        Action::LastPage,
        Action::FindPrevious,
        Action::FindNext,
        Action::MakeAllSelectable,
    ];
    for menu in Menu::ALL {
        collect(menu.entries(), &mut out);
    }
    for bar in [VIEW_BAR, STANDARD_BAR, EDIT_BAR, FORM_BAR, CONTEXT_MENU] {
        collect(bar, &mut out);
    }
    out
}

impl Snapshot {
    /// Read the controller.
    pub fn take(ctl: &mut Controller, typing: bool) -> Self {
        let mut lines = HashMap::new();
        for action in listed() {
            let line = Line {
                label: action.label(),
                short: action.short_label(),
                tip: action.hover_tip(),
                enabled: ctl.enabled(action),
                checked: ctl.checked(action),
                on: ctl.tool_on(action),
                chord: action.shortcuts().first().map(|chord| chord.label()),
            };
            lines.insert(action, line);
        }
        let recent = ctl
            .shell
            .recent()
            .iter()
            .map(|path| {
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                )
            })
            .collect();
        let current = ctl.shell.current_index();
        let tabs = ctl
            .shell
            .docs()
            .iter()
            .enumerate()
            .map(|(index, open)| {
                let name = open.name();
                Tab {
                    tip: open
                        .document
                        .path()
                        .map_or_else(|| name.clone(), |path| path.display().to_string()),
                    dirty: open.document.dirty(),
                    current: current == Some(index),
                    picture: open.image.is_some(),
                    name,
                }
            })
            .collect();
        if !typing {
            ctl.sync_page_box();
        }
        Self {
            lines,
            recent,
            tabs,
            edit: ctl.shell.mode() == Mode::Edit,
            has_doc: ctl.shell.current().is_some(),
            tabs_vertical: ctl.tabs_layout == pdftouch_ui::tabs::TabsLayout::Vertical,
            find: ctl.shell.find_progress(),
            page_box: ctl.page_box.clone(),
            zoom: ctl.zoom_label(),
            pages: ctl.shell.page_count(),
            continuous: ctl.continuous,
            ai_access: ctl.ai_access,
            ai_connected: ctl.ai_connected,
            // the question about a new caller is not a write
            ai_write: matches!(&ctl.dialog, Some(Dialog::Approve(ask)) if ask.job < ASK_BASE),
            ai_gate: ctl.ai_gate.clone(),
            thumbs: ctl.show_thumbs,
            props: ctl.show_props,
            fillable: ctl.shell.fillable(),
        }
    }

    /// One command's line.
    pub fn line(&self, action: Action) -> Option<&Line> {
        self.lines.get(&action)
    }

    /// Whether a command can be carried out.
    pub fn enabled(&self, action: Action) -> bool {
        self.line(action).is_some_and(|line| line.enabled)
    }
}
