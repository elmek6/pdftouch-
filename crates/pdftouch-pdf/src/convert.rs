//! Turning `lopdf`'s objects into the ones the core reads.
//!
//! The core's [`Object`] is a content-stream object: it has no reference variant and no
//! stream variant, because a content stream never holds either. Everything the core is
//! handed therefore arrives resolved: a reference is followed, and a stream becomes its
//! own dictionary, which is where `/Width`, `/Subtype` and `/BBox` live.
//!
//! Two deliberate choices, both documented in `docs/DURUM.md`:
//!
//! * A reference chain is followed at most [`MAX_DEPTH`] times. A file whose references
//!   point in a circle would otherwise never finish; a viewer gives up the same way.
//! * `lopdf` keeps a real number as `f32`. It is widened through its shortest decimal
//!   form, so `419.53` written in the file reads back as `419.53` and not as
//!   `419.5299987792969`. Numbers in the content stream never come through here — the
//!   editor splices those as bytes.

use pdftouch_core::lexer::{Dict, Name, Object, PdfString};

/// How many references deep a lookup follows before it gives up.
pub const MAX_DEPTH: usize = 32;

/// The document a conversion resolves references against.
///
/// It is a trait so a test can convert without a file, and so [`crate::page::PageSurface`]
/// can pass the document it already has borrowed.
pub trait Resolve {
    /// The object a reference stands for, or `None` when the file has no such object.
    fn object(&self, id: lopdf::ObjectId) -> Option<&lopdf::Object>;
}

impl Resolve for lopdf::Document {
    fn object(&self, id: lopdf::ObjectId) -> Option<&lopdf::Object> {
        self.get_object(id).ok()
    }
}

/// A conversion that resolves nothing, for an object that is known to be self-contained.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unresolved;

impl Resolve for Unresolved {
    fn object(&self, _id: lopdf::ObjectId) -> Option<&lopdf::Object> {
        None
    }
}

/// The object as the core reads it, with references followed and streams reduced to their
/// dictionaries.
///
/// A reference that leads nowhere, or past [`MAX_DEPTH`], becomes [`Object::Null`] — which
/// is what the PDF specification says a missing object is.
pub fn to_core(doc: &impl Resolve, object: &lopdf::Object) -> Object {
    convert(doc, object, 0, &mut Walk::default())
}

/// The dictionary of an object, for the resource buckets the core asks about.
///
/// A stream answers with its own dictionary; anything that is not a dictionary at all
/// answers `None`, and the core then treats the resource as missing.
pub fn to_core_dict(doc: &impl Resolve, object: &lopdf::Object) -> Option<Dict> {
    match to_core(doc, object) {
        Object::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// The object a reference points at, following a chain of references.
pub fn resolved<'a>(doc: &'a impl Resolve, object: &'a lopdf::Object) -> Option<&'a lopdf::Object> {
    let mut current = object;
    for _ in 0..MAX_DEPTH {
        match current {
            lopdf::Object::Reference(id) => current = doc.object(*id)?,
            other => return Some(other),
        }
    }
    None
}

/// How many objects one conversion may build; a file whose references fan out (each level
/// holding three references to the next) would otherwise grow without limit.
pub const MAX_NODES: usize = 100_000;

/// The state of one conversion: the references being followed right now, and what is left
/// of the object budget.
struct Walk {
    path: Vec<lopdf::ObjectId>,
    nodes: usize,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            path: Vec::new(),
            nodes: MAX_NODES,
        }
    }
}

fn convert(doc: &impl Resolve, object: &lopdf::Object, depth: usize, walk: &mut Walk) -> Object {
    if depth > MAX_DEPTH || walk.nodes == 0 {
        return Object::Null;
    }
    walk.nodes -= 1;
    match object {
        lopdf::Object::Null => Object::Null,
        lopdf::Object::Boolean(value) => Object::Bool(*value),
        lopdf::Object::Integer(value) => Object::Int(*value),
        lopdf::Object::Real(value) => Object::Real(widen(*value)),
        lopdf::Object::Name(bytes) => Object::Name(Name::new(text(bytes))),
        lopdf::Object::String(bytes, format) => Object::Str(match format {
            lopdf::StringFormat::Hexadecimal => PdfString::hex(bytes.clone()),
            lopdf::StringFormat::Literal => PdfString::literal(bytes.clone()),
        }),
        lopdf::Object::Array(items) => Object::Array(
            items
                .iter()
                .map(|item| convert(doc, item, depth + 1, walk))
                .collect(),
        ),
        lopdf::Object::Dictionary(dict) => Object::Dict(dictionary(doc, dict, depth, walk)),
        lopdf::Object::Stream(stream) => Object::Dict(dictionary(doc, &stream.dict, depth, walk)),
        lopdf::Object::Reference(id) => {
            // a reference already being followed is a cycle: a missing object
            if walk.path.contains(id) {
                return Object::Null;
            }
            match doc.object(*id) {
                Some(target) => {
                    walk.path.push(*id);
                    let out = convert(doc, target, depth + 1, walk);
                    walk.path.pop();
                    out
                }
                None => Object::Null,
            }
        }
    }
}

fn dictionary(doc: &impl Resolve, dict: &lopdf::Dictionary, depth: usize, walk: &mut Walk) -> Dict {
    let mut out = Dict::new();
    for (key, value) in dict.iter() {
        out.insert(Name::new(text(key)), convert(doc, value, depth + 1, walk));
    }
    out
}

/// A name or key as text. PDF names are bytes; a viewer shows them as text, and so do we.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A `f32` widened through its shortest decimal form, so a number keeps the digits the
/// file wrote.
fn widen(value: f32) -> f64 {
    if value.is_finite() {
        // `{}` on a float is the shortest text that reads back as the same f32, which is
        // the text the file most likely held.
        format!("{value}").parse().unwrap_or(f64::from(value))
    } else {
        f64::from(value)
    }
}

/// A number as `lopdf` stores it: an integer when it is one, so a box reads `0` and not
/// `0.0`, the way the Python original's `float()` values are written by pikepdf.
pub fn number(value: f64) -> lopdf::Object {
    if value.fract() == 0.0 && value.abs() < 1e9 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the guard above keeps it inside i32"
        )]
        lopdf::Object::Integer(value as i64)
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "lopdf stores a real as f32; see the module documentation"
        )]
        lopdf::Object::Real(value as f32)
    }
}

/// The four numbers of a page box as an array `lopdf` can write.
pub fn box_array(values: [f64; 4]) -> lopdf::Object {
    lopdf::Object::Array(values.into_iter().map(number).collect())
}
