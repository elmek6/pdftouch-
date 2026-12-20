//! Live mode (`docs/MCP.md`, M6a): the window lends its open documents to the MCP tools for the
//! length of one call, and takes them back afterwards.
//!
//! The documents move out of the shell into a [`LiveDocs`] (the tools' [`DocStore`]) and back:
//! no copy, no second list to keep in step. A document a tool opens becomes a new tab; one it
//! closes is a tab gone. Taking back marks every document's next steps as the user's again,
//! drops the selection of a document that changed (its object indices may have moved) and
//! keeps the page in range; the page pictures are keyed by `page_version` (Invariant 4) and the
//! document layer rebuilds its editors itself (Invariant 5).

use std::any::Any;

use pdftouch_doc::{Author, Document};
use pdftouch_mcp::DocStore;
use pdftouch_pdf::PdfWorkspace;

use super::{Mode, OpenDoc, Shell};
use crate::render::Render;

/// The window's documents while a tool works on them.
pub struct LiveDocs {
    workspace: PdfWorkspace,
    docs: Vec<OpenDoc>,
    /// The key of the document that was shown.
    shown: Option<u64>,
    /// Each document's key and version when lent.
    versions: Vec<(u64, u64)>,
    /// The mode a document made meanwhile gets.
    fresh: Mode,
}

impl DocStore for LiveDocs {
    fn workspace(&self) -> &PdfWorkspace {
        &self.workspace
    }

    fn ids(&self) -> Vec<u64> {
        self.docs.iter().map(|open| open.key).collect()
    }

    fn get(&self, id: u64) -> Option<&Document<Render>> {
        self.docs
            .iter()
            .find(|open| open.key == id)
            .map(|open| &open.document)
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Document<Render>> {
        self.docs
            .iter_mut()
            .find(|open| open.key == id)
            .map(|open| &mut open.document)
    }

    fn insert(&mut self, document: Document<Render>) -> u64 {
        let open = OpenDoc::start(document, self.fresh);
        let key = open.key;
        self.docs.push(open);
        key
    }

    fn remove(&mut self, id: u64) -> Option<Document<Render>> {
        let index = self.docs.iter().position(|open| open.key == id)?;
        Some(self.docs.remove(index).document)
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

impl Shell {
    /// Lend the open documents to the MCP tools (live mode). Until [`Self::take_back`] the
    /// shell shows nothing.
    pub fn lend_docs(&mut self) -> LiveDocs {
        let shown = self.current().map(|open| open.key);
        let docs = std::mem::take(&mut self.docs);
        self.current = None;
        LiveDocs {
            workspace: self.workspace.clone(),
            versions: docs
                .iter()
                .map(|open| (open.key, open.document.version()))
                .collect(),
            docs,
            shown,
            fresh: self.mode,
        }
    }

    /// Take the documents back from the tools: a new one is shown, otherwise the one that was.
    pub fn take_back(&mut self, live: LiveDocs) {
        let LiveDocs {
            mut docs,
            shown,
            versions,
            ..
        } = live;
        let mut newest = None;
        for (index, open) in docs.iter_mut().enumerate() {
            open.document.set_author(Author::User);
            match versions.iter().find(|(key, _)| *key == open.key) {
                Some((_, version)) if *version == open.document.version() => {}
                Some(_) => open.selection.clear(),
                None => newest = Some(index),
            }
            open.page = open.page.min(open.document.page_count().saturating_sub(1));
        }
        self.current = newest
            .or_else(|| docs.iter().position(|open| Some(open.key) == shown))
            .or(if docs.is_empty() { None } else { Some(0) });
        // anything the shell gained while the documents were lent stays (nothing should)
        docs.append(&mut self.docs);
        self.docs = docs;
    }
}

impl LiveDocs {
    /// Take a lent store back from the server: `None` when it is not one of the window's.
    pub fn from_store(store: Box<dyn DocStore>) -> Option<LiveDocs> {
        store
            .into_any()
            .downcast::<LiveDocs>()
            .ok()
            .map(|live| *live)
    }
}
