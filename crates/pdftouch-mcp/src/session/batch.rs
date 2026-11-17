//! `batch` (`docs/MCP.md`, principle 13): several editing steps, all or nothing, one undo step.
//!
//! The whole document is remembered before the first step ([`Document::begin_trial`]). A failed
//! step, a cancel or a dry run puts it back ([`Document::end_trial`]); success folds every step
//! into one undo step ([`Document::keep_trial`]). The steps run one at a time, so a long batch
//! can be a job that moves a step forward between calls.

use pdftouch_doc::Trial;

use super::edit::Journal;
use super::*;
use crate::args::{BatchCall, ToolCall};
use crate::out::BatchDone;

/// A batch on its way: what is left to do and how to take it all back.
pub(crate) struct BatchRun {
    doc: u64,
    steps: Vec<ToolCall>,
    next: usize,
    outputs: Vec<Value>,
    trial: Option<Trial>,
    journal: Journal,
    dry_run: bool,
    /// The epoch and page versions before the first step: an address that names them is
    /// brought up to date, as long as no page operation came in between.
    epoch: u64,
    versions: Vec<u64>,
}

impl BatchRun {
    /// The document it works on.
    pub(crate) fn doc(&self) -> u64 {
        self.doc
    }
}

impl Session {
    /// Remembers the document and gets the batch ready; no step is run yet.
    pub(crate) fn begin_batch(&mut self, call: BatchCall) -> Result<BatchRun, ToolError> {
        let doc = self.doc_mut(call.doc)?;
        let versions = (0..doc.page_count())
            .map(|page| wire_version(doc.page_version(page)))
            .collect();
        let epoch = doc.epoch();
        let trial = doc.begin_trial().map_err(|error| file_error(&error))?;
        let journal = self.journals.get(&call.doc).cloned().unwrap_or_default();
        Ok(BatchRun {
            doc: call.doc,
            outputs: Vec::with_capacity(call.steps.len()),
            steps: call.steps,
            next: 0,
            trial: Some(trial),
            journal,
            dry_run: call.dry_run,
            epoch,
            versions,
        })
    }

    /// Runs the next step. `Ok(true)` when every step is done. A failed step puts the
    /// document back as it was before the batch; the error says which step it was.
    pub(crate) fn batch_step(&mut self, run: &mut BatchRun) -> Result<bool, ToolError> {
        let Some(mut call) = run.steps.get(run.next).cloned() else {
            return Ok(true);
        };
        let number = run.next.saturating_add(1);
        let outcome = self
            .refresh_address(run, &mut call)
            .and_then(|()| self.edit_call(call));
        match outcome {
            Ok(output) => {
                run.outputs.push(match output {
                    ToolOutput::Data(value) => value,
                    _ => Value::Object(serde_json::Map::new()),
                });
                run.next = number;
                Ok(run.next >= run.steps.len())
            }
            Err(error) => {
                self.abandon_batch(run);
                let message = format!("step {number}: {}", error.message);
                Err(ToolError {
                    message,
                    ..error.at_step(number)
                })
            }
        }
    }

    /// An object address that names the page version from before the batch gets the current
    /// one, so that later steps can work on a page an earlier step changed.
    fn refresh_address(&mut self, run: &BatchRun, call: &mut ToolCall) -> Result<(), ToolError> {
        let Some((doc_id, page, version)) = call.address_mut() else {
            return Ok(());
        };
        let doc = self.doc_mut(doc_id)?;
        if doc.epoch() != run.epoch {
            return Ok(());
        }
        let Ok(index) = page_index(page, doc.page_count()) else {
            return Ok(());
        };
        if run.versions.get(index) == Some(version) {
            *version = wire_version(doc.page_version(index));
        }
        Ok(())
    }

    /// Puts the document, its undo stack and its history back as before the batch.
    pub(crate) fn abandon_batch(&mut self, run: &mut BatchRun) {
        if let Some(trial) = run.trial.take()
            && let Some(doc) = self.docs.get_mut(&run.doc)
        {
            // a document that cannot be reloaded from its own bytes stays as it is
            let _ = doc.end_trial(trial);
        }
        self.journals.insert(run.doc, run.journal.clone());
    }

    /// Ends a batch whose steps are all done: a dry run is taken back, a real one becomes one
    /// undo step labelled "batch: n steps".
    pub(crate) fn finish_batch(&mut self, run: &mut BatchRun) -> Result<ToolOutput, ToolError> {
        if run.dry_run {
            self.abandon_batch(run);
        } else if let Some(trial) = run.trial.take() {
            let doc = self.doc_mut(run.doc)?;
            let kept = doc.keep_trial(trial).map_err(|error| file_error(&error))?;
            let mut journal = run.journal.clone();
            if kept {
                journal
                    .done
                    .push(format!("batch: {} steps", run.steps.len()));
                journal.undone.clear();
            }
            self.journals.insert(run.doc, journal);
        }
        data(&BatchDone {
            steps: std::mem::take(&mut run.outputs),
            dry_run: run.dry_run,
        })
    }

    /// Runs one editing call (a step of a batch).
    pub(crate) fn edit_call(&mut self, call: ToolCall) -> Result<ToolOutput, ToolError> {
        match call {
            ToolCall::EditText(args) => self.edit_text(args),
            ToolCall::MoveObject(args) => self.move_object(args),
            ToolCall::SetStyle(args) => self.set_style(args),
            ToolCall::SetOpacity(args) => self.set_opacity(args),
            ToolCall::DeleteObject(args) => self.delete_object(args),
            ToolCall::AddText(args) => self.add_text(args),
            ToolCall::AddLine(args) => self.add_line(args),
            ToolCall::AddRectangle(args) => self.add_rectangle(args),
            ToolCall::AddImage(args) => self.add_image(args),
            ToolCall::InsertPages(args) => self.insert_pages(args),
            ToolCall::ImportPages(args) => self.import_pages(args),
            ToolCall::DeletePages(args) => self.delete_pages(args),
            ToolCall::DuplicatePage(args) => self.duplicate_page(args),
            ToolCall::MovePage(args) => self.move_page(args),
            ToolCall::RotatePages(args) => self.rotate_pages(args),
            ToolCall::PageSetup(args) => self.page_setup(args),
            ToolCall::Layout(args) => self.layout(args),
            ToolCall::SetInfo(args) => self.set_info(args),
            _ => Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "this tool cannot be a step of a batch",
                "only editing tools can be steps",
            )),
        }
    }
}
