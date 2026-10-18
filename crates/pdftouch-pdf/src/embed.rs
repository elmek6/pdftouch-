//! Writing a whole TrueType font into a file as a Type0 (Identity-H) font.
//!
//! [`pdftouch_core::truetype::embedding`] already decided every number in these
//! dictionaries; what is left is to write them as `lopdf` objects and to recognise an
//! embedding this program made earlier, so a second insertion of the same font reuses the
//! first one instead of carrying the font program twice.
//!
//! The recognition rule itself lives in the core
//! ([`Type0Embedding::matches`](pdftouch_core::truetype::Type0Embedding::matches));
//! walking the pages for candidates needs the object model, and that is this module.

use pdftouch_core::truetype::{EMBED_MARKERS, FontCandidate, Type0Embedding};

use crate::convert::{number, resolved};
use crate::page::inherited_resources;

/// The key this program writes into a font descriptor to know its own embedding again.
///
/// It is the first of [`EMBED_MARKERS`]; the other two are names earlier versions used and
/// are only ever read.
const MARKER: &str = EMBED_MARKERS[0];

/// The Type0 font object for a font, written into the file or found there already.
///
/// The returned object is the `/Font` resource a page entry points at — an indirect
/// object, as the Python original makes it, because the same font may be named from
/// several pages.
pub fn embed(file: &mut lopdf::Document, embedding: &Type0Embedding) -> lopdf::ObjectId {
    if let Some(found) = find_embedded(file, embedding) {
        return found;
    }
    let descriptor = descriptor(file, embedding);
    let cid_font = cid_font(file, embedding, descriptor);
    let to_unicode = stream(file, embedding.to_unicode.clone(), lopdf::Dictionary::new());
    let mut font = lopdf::Dictionary::new();
    font.set("Type", name("Font"));
    font.set("Subtype", name("Type0"));
    font.set("BaseFont", name(&embedding.ps_name));
    font.set("Encoding", name("Identity-H"));
    font.set(
        "DescendantFonts",
        lopdf::Object::Array(vec![lopdf::Object::Reference(cid_font)]),
    );
    font.set("ToUnicode", lopdf::Object::Reference(to_unicode));
    file.add_object(lopdf::Object::Dictionary(font))
}

/// A Type0 font this program embedded earlier for the same font, to be used again.
///
/// Every page's `/Font` bucket is asked, in page order, and the first entry the core's
/// rule accepts wins — which is the Python original's search.
pub fn find_embedded(
    file: &lopdf::Document,
    embedding: &Type0Embedding,
) -> Option<lopdf::ObjectId> {
    for (_, page) in file.get_pages() {
        for candidate in page_fonts(file, page) {
            if embedding.matches(&describe(file, candidate).as_core()) {
                return Some(candidate);
            }
        }
    }
    None
}

/// The indirect `/Font` entries of one page, in the order the bucket holds them.
///
/// A direct font dictionary is skipped: an embedding of ours is always indirect, and a
/// direct one could not be handed back as a resource anyway.
fn page_fonts(file: &lopdf::Document, page: lopdf::ObjectId) -> Vec<lopdf::ObjectId> {
    let Some(resources) = inherited_resources(file, page) else {
        return Vec::new();
    };
    let Some(bucket) = resources
        .get(b"Font")
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_dict().ok())
    else {
        return Vec::new();
    };
    bucket
        .iter()
        .filter_map(|(_, value)| value.as_reference().ok())
        .collect()
}

/// What the core's rule needs to know about one `/Font` entry.
///
/// Anything that cannot be read stays `None`, which is what a font that is not ours looks
/// like; the Python original reaches the same end by catching the lookup's error.
fn describe(file: &lopdf::Document, font: lopdf::ObjectId) -> Candidate {
    let Ok(dict) = file.get_dictionary(font) else {
        return Candidate::default();
    };
    let descendant = dict
        .get(b"DescendantFonts")
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_array().ok())
        .and_then(|array| array.first())
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_dict().ok());
    let descriptor = descendant
        .and_then(|dict| dict.get(b"FontDescriptor").ok())
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_dict().ok());
    Candidate {
        subtype: text(dict.get(b"Subtype").ok()),
        base_font: text(dict.get(b"BaseFont").ok()),
        ours: descriptor
            .is_some_and(|dict| EMBED_MARKERS.iter().any(|key| dict.has(key.as_bytes()))),
        length1: descriptor
            .and_then(|dict| dict.get(b"FontFile2").ok())
            .and_then(|object| resolved(file, object))
            .and_then(|object| object.as_stream().ok())
            .and_then(|stream| stream.dict.get(b"Length1").ok())
            .and_then(|object| resolved(file, object))
            .and_then(|object| object.as_i64().ok()),
    }
}

/// [`FontCandidate`] with its names owned, because they are read out of the file.
#[derive(Debug, Default)]
struct Candidate {
    subtype: Option<String>,
    base_font: Option<String>,
    ours: bool,
    length1: Option<i64>,
}

impl Candidate {
    /// The same values as the core's rule wants them, borrowed from here.
    fn as_core(&self) -> FontCandidate<'_> {
        FontCandidate {
            subtype: self.subtype.as_deref(),
            base_font: self.base_font.as_deref(),
            ours: self.ours,
            length1: self.length1,
        }
    }
}

/// A name object's text, without the slash; anything else is no name at all.
fn text(object: Option<&lopdf::Object>) -> Option<String> {
    match object? {
        lopdf::Object::Name(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        _ => None,
    }
}

/// The font descriptor, with the font program in `/FontFile2` and this program's marker.
fn descriptor(file: &mut lopdf::Document, embedding: &Type0Embedding) -> lopdf::ObjectId {
    let mut program = lopdf::Dictionary::new();
    program.set(
        "Length1",
        lopdf::Object::Integer(embedding.program.len() as i64),
    );
    let font_file = stream(file, embedding.program.clone(), program);
    let mut dict = lopdf::Dictionary::new();
    dict.set("Type", name("FontDescriptor"));
    dict.set("FontName", name(&embedding.ps_name));
    dict.set("Flags", lopdf::Object::Integer(embedding.flags));
    dict.set(
        "FontBBox",
        lopdf::Object::Array(
            embedding
                .font_bbox
                .iter()
                .map(|value| lopdf::Object::Integer(*value))
                .collect(),
        ),
    );
    dict.set("ItalicAngle", number(embedding.italic_angle));
    dict.set("Ascent", lopdf::Object::Integer(embedding.ascent));
    dict.set("Descent", lopdf::Object::Integer(embedding.descent));
    dict.set("CapHeight", lopdf::Object::Integer(embedding.cap_height));
    dict.set("StemV", lopdf::Object::Integer(embedding.stem_v));
    dict.set("FontFile2", lopdf::Object::Reference(font_file));
    dict.set(MARKER, lopdf::Object::Boolean(true));
    file.add_object(lopdf::Object::Dictionary(dict))
}

/// The CIDFontType2 font the Type0 font descends from: the widths and the descriptor.
fn cid_font(
    file: &mut lopdf::Document,
    embedding: &Type0Embedding,
    descriptor: lopdf::ObjectId,
) -> lopdf::ObjectId {
    let mut system = lopdf::Dictionary::new();
    system.set("Registry", lopdf::Object::string_literal("Adobe"));
    system.set("Ordering", lopdf::Object::string_literal("Identity"));
    system.set("Supplement", lopdf::Object::Integer(0));
    let widths = lopdf::Object::Array(
        embedding
            .widths
            .iter()
            .map(|value| lopdf::Object::Integer(*value))
            .collect(),
    );
    let mut dict = lopdf::Dictionary::new();
    dict.set("Type", name("Font"));
    dict.set("Subtype", name("CIDFontType2"));
    dict.set("BaseFont", name(&embedding.ps_name));
    dict.set("CIDSystemInfo", lopdf::Object::Dictionary(system));
    dict.set("FontDescriptor", lopdf::Object::Reference(descriptor));
    dict.set("DW", lopdf::Object::Integer(embedding.default_width));
    dict.set(
        "W",
        lopdf::Object::Array(vec![lopdf::Object::Integer(0), widths]),
    );
    dict.set("CIDToGIDMap", name("Identity"));
    file.add_object(lopdf::Object::Dictionary(dict))
}

/// A compressed stream object. The font program and the `/ToUnicode` map are both large
/// and both compress well; `/Length1` is the program's length before compression, which is
/// what `/FontFile2` means by it.
fn stream(file: &mut lopdf::Document, data: Vec<u8>, dict: lopdf::Dictionary) -> lopdf::ObjectId {
    let mut stream = lopdf::Stream::new(dict, data);
    let _ = stream.compress();
    file.add_object(lopdf::Object::Stream(stream))
}

/// A `/Name` object from text that has no slash.
fn name(text: &str) -> lopdf::Object {
    lopdf::Object::Name(text.as_bytes().to_vec())
}
