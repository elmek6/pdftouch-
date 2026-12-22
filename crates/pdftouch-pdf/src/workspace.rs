//! The open files, the identities they are told apart by, and what a copied resource
//! travels in.
//!
//! The clipboard has to outlive the file it copied from: a user copies an object, closes
//! the document and pastes. The Python original solves this by copying every resource the
//! clip names into a *holder* document at copy time (`clipboard._deep` into `holder`), and
//! copying it out of there again at paste time. Here each copied resource has a small
//! holder of its own that its handles share, so dropping the last clip that names it frees
//! it. This module is that, plus the document numbering the core's [`DocumentId`] stands for.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use lopdf::Object;
use pdftouch_core::clipboard::DocumentId;

/// The identity every holder has; an open file never gets it.
const HOLDER: DocumentId = DocumentId(0);

/// A PDF object the core carries around without looking inside it.
///
/// The object is either in a page's own file — a font this program just built lives
/// there — or in a holder the handle keeps alive, which is where a copied resource waits.
#[derive(Clone)]
pub struct ResourceHandle {
    /// The document that holds the object.
    pub document: DocumentId,
    /// The object inside that document.
    pub object: lopdf::ObjectId,
    /// The holder of a copied resource; `None` for an object of an open file.
    holder: Option<Rc<lopdf::Document>>,
}

impl ResourceHandle {
    /// A handle to one object of one open file.
    pub fn new(document: DocumentId, object: lopdf::ObjectId) -> Self {
        Self {
            document,
            object,
            holder: None,
        }
    }

    /// Copy one resource of `source` — a reference or a direct value — into a holder of its
    /// own.
    ///
    /// This is pikepdf's `copy_foreign`: the object and everything it refers to are
    /// copied, so the copy stands on its own once the source file is closed.
    pub fn park(source: &lopdf::Document, resource: &Object) -> Self {
        let mut holder = lopdf::Document::with_version("1.7");
        let object = match resource {
            Object::Reference(id) => copy_foreign(source, *id, &mut holder),
            direct => {
                let value = copy_value_into(source, direct, &mut holder);
                holder.add_object(value)
            }
        };
        Self {
            document: HOLDER,
            object,
            holder: Some(Rc::new(holder)),
        }
    }

    /// The holder of a copied resource; `None` for an object of an open file.
    pub fn holder(&self) -> Option<&Rc<lopdf::Document>> {
        self.holder.as_ref()
    }
}

/// The same object of the same document (not merely an equal one).
impl PartialEq for ResourceHandle {
    fn eq(&self, other: &Self) -> bool {
        self.document == other.document
            && self.object == other.object
            && match (&self.holder, &other.holder) {
                (Some(one), Some(two)) => Rc::ptr_eq(one, two),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Eq for ResourceHandle {}

/// Only the numbers: the holder is a copy of the user's data.
impl std::fmt::Debug for ResourceHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResourceHandle")
            .field("document", &self.document)
            .field("object", &self.object)
            .finish_non_exhaustive()
    }
}

/// A file and the identity it is known by.
pub type SharedDocument = Rc<RefCell<lopdf::Document>>;

/// The open documents of one program run.
///
/// Every [`crate::file::PdfFile`] takes its identity from here, so two files are never
/// confused and a clip knows whether it is being pasted back where it came from.
#[derive(Clone)]
pub struct PdfWorkspace {
    next: Rc<Cell<u64>>,
}

impl PdfWorkspace {
    /// A workspace with no files open yet.
    pub fn new() -> Self {
        Self {
            next: Rc::new(Cell::new(HOLDER.0 + 1)),
        }
    }

    /// The identity the next opened file gets.
    pub fn next_id(&self) -> DocumentId {
        let id = self.next.get();
        self.next.set(id + 1);
        DocumentId(id)
    }
}

impl Default for PdfWorkspace {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a resource of `right` — a reference or a direct value — has the very content of
/// the object `left_id` of `left`: every value, every stream byte and everything they refer
/// to. Object numbers do not count, because a copy has numbers of its own.
///
/// When in doubt the answer is no, which costs a copy and never shows the wrong object.
pub(crate) fn same_resource(
    left: &lopdf::Document,
    left_id: lopdf::ObjectId,
    right: &lopdf::Document,
    resource: &Object,
) -> bool {
    let mut pairs = Pairs::default();
    let started = match resource {
        Object::Reference(id) => pairs.add(left_id, *id),
        direct => same_value(object_or_null(left, left_id), direct, &mut pairs),
    };
    if !started {
        return false;
    }
    while let Some((one, two)) = pairs.waiting.pop() {
        let (one, two) = (object_or_null(left, one), object_or_null(right, two));
        if !same_value(one, two, &mut pairs) {
            return false;
        }
    }
    true
}

/// The objects a comparison has matched up so far, and those it still has to look at.
#[derive(Default)]
struct Pairs {
    known: BTreeMap<lopdf::ObjectId, lopdf::ObjectId>,
    waiting: Vec<(lopdf::ObjectId, lopdf::ObjectId)>,
}

impl Pairs {
    /// Match two objects up; `false` when the left one already belongs to another.
    fn add(&mut self, left: lopdf::ObjectId, right: lopdf::ObjectId) -> bool {
        match self.known.get(&left) {
            Some(known) => *known == right,
            None => {
                self.known.insert(left, right);
                self.waiting.push((left, right));
                true
            }
        }
    }
}

/// An object, or `null` for one that is missing, which is what it means and how it is copied.
fn object_or_null(file: &lopdf::Document, id: lopdf::ObjectId) -> &Object {
    file.get_object(id).unwrap_or(&Object::Null)
}

fn same_value(left: &Object, right: &Object, pairs: &mut Pairs) -> bool {
    match (left, right) {
        (Object::Reference(one), Object::Reference(two)) => pairs.add(*one, *two),
        (Object::Array(one), Object::Array(two)) => {
            one.len() == two.len()
                && one
                    .iter()
                    .zip(two)
                    .all(|(one, two)| same_value(one, two, pairs))
        }
        (Object::Dictionary(one), Object::Dictionary(two)) => same_dict(one, two, pairs),
        (Object::Stream(one), Object::Stream(two)) => {
            one.content == two.content && same_dict(&one.dict, &two.dict, pairs)
        }
        (one, two) => one == two,
    }
}

fn same_dict(left: &lopdf::Dictionary, right: &lopdf::Dictionary, pairs: &mut Pairs) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .all(|(key, one)| right.get(key).is_ok_and(|two| same_value(one, two, pairs)))
}

/// Remove `object` and what it refers to from the file, except whatever can still be
/// reached from the trailer.
pub(crate) fn remove_unreachable(file: &mut lopdf::Document, object: lopdf::ObjectId) {
    let used = reachable(file, file.trailer.iter().map(|(_, value)| value).collect());
    let gone = reachable(file, vec![&Object::Reference(object)]);
    for id in gone.difference(&used) {
        file.objects.remove(id);
    }
}

/// The ids of every object the given values lead to.
fn reachable<'a>(
    file: &'a lopdf::Document,
    mut waiting: Vec<&'a Object>,
) -> BTreeSet<lopdf::ObjectId> {
    let mut found = BTreeSet::new();
    while let Some(value) = waiting.pop() {
        match value {
            Object::Reference(id) => {
                if found.insert(*id) {
                    waiting.extend(file.objects.get(id));
                }
            }
            Object::Array(items) => waiting.extend(items),
            Object::Dictionary(dict) => waiting.extend(dict.iter().map(|(_, value)| value)),
            Object::Stream(stream) => {
                waiting.extend(stream.dict.iter().map(|(_, value)| value));
            }
            _ => {}
        }
    }
    found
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
