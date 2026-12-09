//! Read-only facts about a page object that are not in its content-stream bytes: image
//! pixel size and encoding, form bounding box, current opacity.
//!
//! Everything here reads the page's resource dictionary through [`Resources`], so the
//! same code serves the tests today and `lopdf` from stage B0 on. The Python original
//! takes the resource dictionary itself; the trait is that argument.

use crate::interpreter::{ObjectData, Operator, PageObject, Resources};
use crate::kinds::Kind;
use crate::lexer::{Dict, Object, serialize, tokenize};

// The six entries an image is described by, each as (short key, full key): an inline
// image may abbreviate `/Width` to `/W`, an XObject never does.
const WIDTH: (&str, &str) = ("W", "Width");
const HEIGHT: (&str, &str) = ("H", "Height");
const COLORSPACE: (&str, &str) = ("CS", "ColorSpace");
const BPC: (&str, &str) = ("BPC", "BitsPerComponent");
const FILTER: (&str, &str) = ("F", "Filter");
const MASK: (&str, &str) = ("IM", "ImageMask");

/// Abbreviated colour space and filter names, spelled out for the interface.
const INLINE_NAMES: [(&str, &str); 11] = [
    ("G", "DeviceGray"),
    ("RGB", "DeviceRGB"),
    ("CMYK", "DeviceCMYK"),
    ("I", "Indexed"),
    ("AHx", "ASCIIHexDecode"),
    ("A85", "ASCII85Decode"),
    ("LZW", "LZWDecode"),
    ("Fl", "FlateDecode"),
    ("RL", "RunLengthDecode"),
    ("CCF", "CCITTFaxDecode"),
    ("DCT", "DCTDecode"),
];

/// What an image is made of, as the properties panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    /// Width in pixels.
    pub width: i64,
    /// Height in pixels.
    pub height: i64,
    /// Colour space, spelled out; `Mask` for a stencil mask, `-` when unknown.
    pub colorspace: String,
    /// Bits per component.
    pub bpc: i64,
    /// Compression, spelled out; `None` when the image is stored raw.
    pub filter: String,
    /// A stencil mask, painted in the fill colour.
    pub mask: bool,
}

/// The pixels and encoding of an image object, or `None` for anything else.
///
/// An XObject reads its own dictionary, an inline image the dictionary between `BI` and
/// `ID`, where every key may also appear abbreviated.
pub fn image_info<R: Resources + ?Sized>(resources: &R, object: &PageObject) -> Option<ImageInfo> {
    let (dict, abbreviated) = match &object.data {
        ObjectData::XObject(xobject) if xobject.kind == Kind::Image => {
            (resources.xobject_dict(&xobject.name)?, false)
        }
        ObjectData::InlineImage(image) => (&image.params, true),
        _ => return None,
    };
    let entry = |(short, full): (&str, &str)| {
        if abbreviated {
            dict.get_any(&[short, full])
        } else {
            dict.get(full)
        }
    };

    let mask = entry(MASK).is_some_and(truthy);
    let colorspace = match entry(COLORSPACE) {
        // `[/ICCBased ...]`, `[/Indexed ...]`: show the family
        Some(value @ Object::Array(items)) => display_name(items.first().unwrap_or(value)),
        Some(value) => display_name(value),
        None if mask => "Mask".to_owned(),
        None => "-".to_owned(),
    };
    Some(ImageInfo {
        width: pixels(entry(WIDTH)),
        height: pixels(entry(HEIGHT)),
        colorspace,
        bpc: match entry(BPC) {
            Some(value) => pixels(Some(value)),
            None if mask => 1,
            None => 0,
        },
        filter: match entry(FILTER) {
            Some(value) => display_name(value),
            None => "None".to_owned(),
        },
        mask,
    })
}

/// Size of the object's own unit space: an image is a 1x1 square, a form its `/BBox`.
///
/// `None` when the object has no unit space of its own, and for a form whose `/BBox` is
/// missing or unreadable. A side of length zero counts as 1, so nothing is ever scaled
/// by infinity.
pub fn base_size<R: Resources + ?Sized>(resources: &R, object: &PageObject) -> Option<(f64, f64)> {
    let name = match &object.data {
        _ if object.kind() == Kind::Image => return Some((1.0, 1.0)),
        ObjectData::XObject(xobject) if xobject.kind == Kind::Form => &xobject.name,
        _ => return None,
    };
    let Some(Object::Array(items)) = resources.xobject_dict(name)?.get("BBox") else {
        return None;
    };
    if items.len() != 4 {
        return None;
    }
    let mut corners = [0.0; 4];
    for (slot, item) in corners.iter_mut().zip(items) {
        *slot = item.as_f64()?;
    }
    let [left, bottom, right, top] = corners;
    Some((side(right - left), side(top - bottom)))
}

/// `(fill, stroke)` alpha from the `/ExtGState`s in effect, 1.0 when none sets it.
///
/// A `gs` whose name is missing from the resources, or whose `/ca` is not a number, is
/// passed over the way a viewer passes over it.
pub fn opacity<R: Resources + ?Sized>(resources: &R, object: &PageObject) -> (f64, f64) {
    let (mut fill, mut stroke) = (1.0, 1.0);
    for state_op in &object.state.state_ops {
        if state_op.op != Operator::SetExtGState {
            continue;
        }
        let Some(ext) = gs_name(&state_op.raw).and_then(|name| resources.ext_gstate(&name)) else {
            continue;
        };
        if let Some(value) = ext.get("ca").and_then(Object::as_f64) {
            fill = value;
        }
        if let Some(value) = ext.get("CA").and_then(Object::as_f64) {
            stroke = value;
        }
    }
    (fill, stroke)
}

/// The resource name a `gs` instruction names.
fn gs_name(raw: &[u8]) -> Option<String> {
    let instructions = tokenize(raw).ok()?;
    Some(text_of(instructions.first()?.operands.first()?))
}

/// A side length, with zero standing in as 1 so the object stays visible.
fn side(length: f64) -> f64 {
    let length = length.abs();
    if length == 0.0 { 1.0 } else { length }
}

/// An entry that counts pixels, truncated the way `int()` truncates.
///
/// Anything that is not a number counts as zero; the Python original raises there, which
/// only a broken file can reach.
fn pixels(value: Option<&Object>) -> i64 {
    value
        .and_then(Object::as_f64)
        .map_or(0, |number| number as i64)
}

/// Whether a value means "yes", for `/ImageMask`.
fn truthy(value: &Object) -> bool {
    match value {
        Object::Bool(flag) => *flag,
        Object::Int(number) => *number != 0,
        Object::Real(number) => *number != 0.0,
        Object::Null => false,
        Object::Str(text) => !text.data.is_empty(),
        Object::Name(name) => !name.as_str().is_empty(),
        Object::Array(items) => !items.is_empty(),
        Object::Dict(dict) => !dict.is_empty(),
    }
}

/// A colour space or filter as the interface shows it, with abbreviations spelled out.
///
/// An array is every element in turn, which is how a filter chain reads; an empty array
/// is `-`.
fn display_name(value: &Object) -> String {
    if let Object::Array(items) = value {
        let joined = items
            .iter()
            .map(display_name)
            .collect::<Vec<_>>()
            .join(", ");
        return if joined.is_empty() {
            "-".to_owned()
        } else {
            joined
        };
    }
    let text = text_of(value);
    let text = text.trim_start_matches('/');
    INLINE_NAMES
        .iter()
        .find(|(short, _)| *short == text)
        .map_or_else(|| text.to_owned(), |(_, full)| (*full).to_owned())
}

/// One value as text: a name without its slash, a number as itself.
///
/// Only names, arrays of names and the occasional integer reach here from a real
/// `/ColorSpace` or `/Filter`; anything else is written as PDF syntax, which is where
/// the two languages may word it differently (`docs/DURUM.md`).
fn text_of(value: &Object) -> String {
    match value {
        Object::Name(name) => name.as_str().to_owned(),
        Object::Int(number) => number.to_string(),
        other => serialize(other)
            .iter()
            .map(|byte| char::from(*byte))
            .collect(),
    }
}

/// A page's XObject and `/ExtGState` dictionaries, for the places that only need those.
///
/// `lopdf` fills this in stage B0; the tests and the comparison dumper fill it by hand.
#[derive(Debug, Clone, Default)]
pub struct DictResources {
    /// `/XObject`, by resource name without the slash.
    pub xobjects: Vec<(String, Dict)>,
    /// `/ExtGState`, by resource name without the slash.
    pub ext_gstates: Vec<(String, Dict)>,
}

impl Resources for DictResources {
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        lookup(&self.xobjects, name)
    }

    fn ext_gstate(&self, name: &str) -> Option<&Dict> {
        lookup(&self.ext_gstates, name)
    }
}

fn lookup<'a>(entries: &'a [(String, Dict)], name: &str) -> Option<&'a Dict> {
    entries
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, dict)| dict)
}
