//! Where the documents of a session live (`docs/MCP.md`, M6a).
//!
//! The tools never hold documents themselves; they ask a [`DocStore`]. Headless (stdio), the
//! store is [`OwnedDocs`], a map the server owns. In live mode the window lends its open tabs
//! for the length of one call (`pdftouch-app`'s `LiveDocs`): the same tool code then works on
//! the documents the user sees, and a document opened by a tool becomes a new tab.

use std::any::Any;
use std::collections::BTreeMap;

use pdftouch_doc::Document;
use pdftouch_pdf::PdfWorkspace;

use crate::render::Render;

/// The documents a session works on, by their wire id (increasing, never reused).
pub trait DocStore: Any {
    /// The workspace new documents are opened in (one per process side: ids of clips and
    /// fonts are counted in it).
    fn workspace(&self) -> &PdfWorkspace;
    /// The ids of the open documents, in tab order.
    fn ids(&self) -> Vec<u64>;
    /// One document.
    fn get(&self, id: u64) -> Option<&Document<Render>>;
    /// One document, to be changed.
    fn get_mut(&mut self, id: u64) -> Option<&mut Document<Render>>;
    /// Take a new document in and say its id.
    fn insert(&mut self, document: Document<Render>) -> u64;
    /// Let a document go.
    fn remove(&mut self, id: u64) -> Option<Document<Render>>;
    /// The store itself, for the owner that lent it to take it back.
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
}

/// The headless store: the server owns its documents.
pub struct OwnedDocs {
    workspace: PdfWorkspace,
    docs: BTreeMap<u64, Document<Render>>,
    next: u64,
}

impl Default for OwnedDocs {
    fn default() -> Self {
        Self {
            workspace: PdfWorkspace::new(),
            docs: BTreeMap::new(),
            next: 1,
        }
    }
}

impl DocStore for OwnedDocs {
    fn workspace(&self) -> &PdfWorkspace {
        &self.workspace
    }

    fn ids(&self) -> Vec<u64> {
        self.docs.keys().copied().collect()
    }

    fn get(&self, id: u64) -> Option<&Document<Render>> {
        self.docs.get(&id)
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Document<Render>> {
        self.docs.get_mut(&id)
    }

    fn insert(&mut self, document: Document<Render>) -> u64 {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        self.docs.insert(id, document);
        id
    }

    fn remove(&mut self, id: u64) -> Option<Document<Render>> {
        self.docs.remove(&id)
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}
