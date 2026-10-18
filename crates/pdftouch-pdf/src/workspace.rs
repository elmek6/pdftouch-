//! The open files, the identities they are told apart by, and the carrier file a copied
//! resource is parked in.
//!
//! The clipboard has to outlive the file it copied from: a user copies an object, closes
//! the document and pastes. The Python original solves this by copying every resource the
//! clip names into a *holder* document at copy time (`clipboard._deep` into `holder`), and
//! copying it out of there again at paste time. This module is that holder, plus the
//! document numbering the core's [`DocumentId`] stands for.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use pdftouch_core::clipboard::DocumentId;

/// A PDF object the core carries around without looking inside it.
///
/// It is [`Copy`], as [`pdftouch_core::editor::PageModel::Resource`] requires, because it
/// is only a number pair: which document holds the object, and which object it is. The
/// document is either a page's own file — a font this program just built lives there — or
/// the workspace's carrier file, which is where a copied resource waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceHandle {
    /// The document that holds the object.
    pub document: DocumentId,
    /// The object inside that document.
    pub object: lopdf::ObjectId,
}

impl ResourceHandle {
    /// A handle to one object of one document.
    pub fn new(document: DocumentId, object: lopdf::ObjectId) -> Self {
        Self { document, object }
    }
}

/// A file and the identity it is known by.
pub type SharedDocument = Rc<RefCell<lopdf::Document>>;

struct Inner {
    next: u64,
    holder: SharedDocument,
    holder_id: DocumentId,
}

/// The open documents of one program run.
///
/// Every [`crate::file::PdfFile`] takes its identity from here, so two files are never
/// confused and a clip knows whether it is being pasted back where it came from.
#[derive(Clone)]
pub struct PdfWorkspace {
    inner: Rc<RefCell<Inner>>,
}

impl PdfWorkspace {
    /// A workspace with no files open yet and an empty carrier file.
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                next: 1,
                holder: Rc::new(RefCell::new(lopdf::Document::with_version("1.7"))),
                holder_id: DocumentId(0),
            })),
        }
    }

    /// The identity the next opened file gets. The carrier file keeps [`DocumentId(0)`].
    pub fn next_id(&self) -> DocumentId {
        let mut inner = self.inner.borrow_mut();
        let id = DocumentId(inner.next);
        inner.next += 1;
        id
    }

    /// The carrier file that holds copied resources.
    pub fn holder(&self) -> SharedDocument {
        Rc::clone(&self.inner.borrow().holder)
    }

    /// The identity of the carrier file.
    pub fn holder_id(&self) -> DocumentId {
        self.inner.borrow().holder_id
    }

    /// Copy one object of `source` into the carrier file and return a handle to the copy.
    ///
    /// This is pikepdf's `copy_foreign`: the object and everything it refers to are
    /// copied, so the copy stands on its own once the source file is closed.
    pub fn park(&self, source: &lopdf::Document, object: lopdf::ObjectId) -> ResourceHandle {
        let holder = self.holder();
        let id = {
            let mut target = holder.borrow_mut();
            copy_foreign(source, object, &mut target)
        };
        ResourceHandle::new(self.holder_id(), id)
    }
}

impl Default for PdfWorkspace {
    fn default() -> Self {
        Self::new()
    }
}

/// Copy `object` and everything it refers to from `source` into `target`, and return the
/// copy's id.
///
/// A reference that is followed twice becomes one object again, so a form that names the
/// same image twice does not carry two of it; a reference that leads nowhere is copied as
/// `null`, which is what a missing object means.
pub fn copy_foreign(
    source: &lopdf::Document,
    object: lopdf::ObjectId,
    target: &mut lopdf::Document,
) -> lopdf::ObjectId {
    let mut done = BTreeMap::new();
    copy_object(source, object, target, &mut done)
}

fn copy_object(
    source: &lopdf::Document,
    id: lopdf::ObjectId,
    target: &mut lopdf::Document,
    done: &mut BTreeMap<lopdf::ObjectId, lopdf::ObjectId>,
) -> lopdf::ObjectId {
    if let Some(copy) = done.get(&id) {
        return *copy;
    }
    // reserve the id first, so an object that refers to itself ends up pointing at its copy
    let new = target.new_object_id();
    done.insert(id, new);
    let copy = match source.get_object(id) {
        Ok(object) => copy_value(source, object, target, done),
        Err(_) => lopdf::Object::Null,
    };
    target.objects.insert(new, copy);
    new
}

/// Copy one value — which may be a direct dictionary holding references — into `target`.
///
/// This is `clipboard._deep` of the Python original: a reference becomes a reference to a
/// copy, and a direct dictionary or array is rebuilt so the indirect objects inside it are
/// copied too.
pub fn copy_value_into(
    source: &lopdf::Document,
    object: &lopdf::Object,
    target: &mut lopdf::Document,
) -> lopdf::Object {
    let mut done = BTreeMap::new();
    copy_value(source, object, target, &mut done)
}

fn copy_value(
    source: &lopdf::Document,
    object: &lopdf::Object,
    target: &mut lopdf::Document,
    done: &mut BTreeMap<lopdf::ObjectId, lopdf::ObjectId>,
) -> lopdf::Object {
    match object {
        lopdf::Object::Reference(id) => {
            lopdf::Object::Reference(copy_object(source, *id, target, done))
        }
        lopdf::Object::Array(items) => lopdf::Object::Array(
            items
                .iter()
                .map(|item| copy_value(source, item, target, done))
                .collect(),
        ),
        lopdf::Object::Dictionary(dict) => {
            lopdf::Object::Dictionary(copy_dict(source, dict, target, done))
        }
        lopdf::Object::Stream(stream) => {
            let mut copy = stream.clone();
            copy.dict = copy_dict(source, &stream.dict, target, done);
            lopdf::Object::Stream(copy)
        }
        plain => plain.clone(),
    }
}

fn copy_dict(
    source: &lopdf::Document,
    dict: &lopdf::Dictionary,
    target: &mut lopdf::Document,
    done: &mut BTreeMap<lopdf::ObjectId, lopdf::ObjectId>,
) -> lopdf::Dictionary {
    let mut out = lopdf::Dictionary::new();
    for (key, value) in dict.iter() {
        out.set(key.clone(), copy_value(source, value, target, done));
    }
    out
}
