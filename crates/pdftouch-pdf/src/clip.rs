//! A clip as a small PDF file, which is how objects travel over the Windows clipboard.
//!
//! The Python original puts the same thing on the clipboard: a file whose catalog has a
//! `/PDFTouchClip` dictionary holding the kind, the bounds, the count, the body as a stream
//! and, for each resource the body names, a deep copy of the resource. Another PDF Touch+
//! (or this one, after the document the objects came from is closed) reads it back and
//! pastes it.
//!
//! What comes in is not trusted: the file is parsed leniently and with the stream limit of
//! any other file, the body and the counts are bounded, and only resources the body really
//! names are taken.

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object, Stream};
use pdftouch_core::clipboard::{Clip, ClipResource, references};
use pdftouch_core::editor::ResourceCategory;
use pdftouch_core::kinds::Kind;

use crate::file::{FileError, MAX_STREAM, Result};
use crate::workspace::{PdfWorkspace, ResourceHandle, copy_value_into};

/// The catalog entry that marks the file as a clip.
const CLIP_KEY: &[u8] = b"PDFTouchClip";

/// The most objects one clip may claim to hold.
const MAX_COUNT: i64 = 100_000;

/// The clip as the bytes of a small PDF file. The clip itself is not changed.
pub fn clip_to_bytes(workspace: &PdfWorkspace, clip: &Clip<ResourceHandle>) -> Result<Vec<u8>> {
    let mut out = Document::with_version("1.7");
    let holder = workspace.holder();
    let holder = holder.borrow();

    let mut buckets: BTreeMap<&'static str, Dictionary> = BTreeMap::new();
    for resource in &clip.resources {
        let Some(source) = resource.source else {
            continue;
        };
        if source.document != workspace.holder_id() {
            continue; // not parked: there is nothing to carry
        }
        let value = copy_value_into(&holder, &Object::Reference(source.object), &mut out);
        buckets
            .entry(resource.category.key())
            .or_default()
            .set(resource.name.as_bytes().to_vec(), value);
    }
    let mut resources = Dictionary::new();
    for (key, bucket) in buckets {
        resources.set(key, Object::Dictionary(bucket));
    }

    let mut body_dict = Dictionary::new();
    body_dict.set("Length", Object::Integer(clip.body.len() as i64));
    let body = out.add_object(Object::Stream(Stream::new(body_dict, clip.body.clone())));

    let mut data = Dictionary::new();
    data.set("Kind", Object::Name(clip.kind.name().as_bytes().to_vec()));
    data.set(
        "Bounds",
        Object::Array(
            clip.bounds
                .iter()
                .map(|value| Object::Real(*value as f32))
                .collect(),
        ),
    );
    data.set("Count", Object::Integer(clip.count as i64));
    data.set("Body", Object::Reference(body));
    data.set("Resources", Object::Dictionary(resources));
    let data = out.add_object(Object::Dictionary(data));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set(CLIP_KEY.to_vec(), Object::Reference(data));
    let catalog = out.add_object(Object::Dictionary(catalog));
    out.trailer.set("Root", Object::Reference(catalog));

    let mut bytes = Vec::new();
    out.save_to(&mut bytes)?;
    Ok(bytes)
}

/// Read a clip back from the bytes of [`clip_to_bytes`]; its resources are parked in the
/// workspace's carrier file.
pub fn clip_from_bytes(workspace: &PdfWorkspace, data: &[u8]) -> Result<Clip<ResourceHandle>> {
    let options = lopdf::LoadOptions {
        strict: false,
        max_decompressed_size: Some(MAX_STREAM),
        ..Default::default()
    };
    let file = Document::load_mem_with_options(data, options)?;
    let bad = |what: &'static str| FileError::NotAClip(what);

    let catalog = file.catalog().map_err(|_| bad("no catalog"))?;
    let entry = catalog.get(CLIP_KEY).map_err(|_| bad("no clip in it"))?;
    let (_, entry) = file.dereference(entry).map_err(|_| bad("no clip in it"))?;
    let dict = entry
        .as_dict()
        .map_err(|_| bad("the clip is not a dictionary"))?;

    let kind = dict
        .get(b"Kind")
        .ok()
        .and_then(|kind| kind.as_name().ok())
        .and_then(|name| std::str::from_utf8(name).ok())
        .and_then(Kind::parse)
        .unwrap_or(Kind::Path);

    let bounds = dict
        .get(b"Bounds")
        .ok()
        .and_then(|bounds| bounds.as_array().ok())
        .filter(|bounds| bounds.len() == 4)
        .and_then(|bounds| {
            let mut out = [0.0_f64; 4];
            for (slot, value) in out.iter_mut().zip(bounds) {
                *slot = f64::from(value.as_float().ok()?);
            }
            out.iter().all(|value| value.is_finite()).then_some(out)
        })
        .ok_or_else(|| bad("the bounds are not four numbers"))?;

    let count = dict
        .get(b"Count")
        .ok()
        .and_then(|count| count.as_i64().ok())
        .filter(|count| (1..=MAX_COUNT).contains(count))
        .ok_or_else(|| bad("the count is out of range"))?;

    let body = {
        let (_, body) = file
            .dereference(dict.get(b"Body").map_err(|_| bad("no body"))?)
            .map_err(|_| bad("no body"))?;
        let stream = body
            .as_stream()
            .map_err(|_| bad("the body is not a stream"))?;
        stream
            .get_plain_content_with_limit(MAX_STREAM)
            .unwrap_or_else(|_| stream.content.clone())
    };

    // only what the body names, in the order it names it
    let wanted = references(&body).map_err(FileError::Content)?;
    let buckets = dict
        .get(b"Resources")
        .ok()
        .and_then(|resources| file.dereference(resources).ok())
        .and_then(|(_, resources)| resources.as_dict().ok());
    let mut resources = Vec::new();
    for (category, name) in wanted {
        let source = buckets
            .and_then(|buckets| bucket(&file, buckets, category))
            .and_then(|bucket| bucket.get(name.as_bytes()).ok())
            .map(|entry| park(workspace, &file, entry));
        resources.push(ClipResource {
            category,
            name,
            source,
        });
    }

    Ok(Clip {
        kind,
        body,
        bounds,
        count: count as usize,
        resources,
        source: None,
        pastes: 0,
    })
}

/// One `/Resources` bucket of the clip file.
fn bucket<'a>(
    file: &'a Document,
    buckets: &'a Dictionary,
    category: ResourceCategory,
) -> Option<&'a Dictionary> {
    let entry = buckets.get(category.key().as_bytes()).ok()?;
    file.dereference(entry).ok()?.1.as_dict().ok()
}

/// Move one resource of the clip file into the carrier file.
fn park(workspace: &PdfWorkspace, file: &Document, entry: &Object) -> ResourceHandle {
    match entry {
        Object::Reference(id) => workspace.park(file, *id),
        direct => {
            let holder = workspace.holder();
            let copied = {
                let mut target = holder.borrow_mut();
                let value = copy_value_into(file, direct, &mut target);
                target.add_object(value)
            };
            ResourceHandle::new(workspace.holder_id(), copied)
        }
    }
}
