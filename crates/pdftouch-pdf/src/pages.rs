//! Page operations on a whole file: adding, removing, reordering, rotating and resizing
//! pages, the document information dictionary, and writing some pages out as a new file.
//!
//! These are the operations the Python original runs through `Document.page_op`: one
//! change to the file as a whole. The undo step around them, the version counters and the
//! renderer belong to the document layer above this crate; what is here is only the
//! surgery on the object model.
//!
//! The page tree this writes is **flat**: one `/Pages` node whose `/Kids` are the pages,
//! in order. Before it is flattened, every attribute a page inherits (`/Resources`,
//! `/MediaBox`, `/CropBox`, `/Rotate`) is written into the page itself, so a page keeps
//! looking exactly as it did while the node it inherited from goes away. This is what
//! makes a page movable: a page carries everything it needs.

use std::collections::BTreeMap;

use pdftouch_core::pagerange::{Anchor, InfoField};

use crate::convert::{box_array, resolved};
use crate::file::{FileError, PdfFile, Result};

/// The attributes a page may inherit from a `/Pages` node.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Boxes a resize drops, because they would outlive the box they were cut from.
const DROPPED_BOXES: [&[u8]; 4] = [b"CropBox", b"TrimBox", b"BleedBox", b"ArtBox"];

/// The page box a page falls back to when the file names none, as a viewer does.
const DEFAULT_BOX: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

/// How many `/Parent` links are followed before a file is called broken.
const MAX_PARENTS: usize = 64;

/// A new empty page: its page box and, when the content is to be cropped, its crop box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlankPage {
    /// `/MediaBox`, as (left, bottom, right, top).
    pub media: [f64; 4],
    /// `/CropBox`, when the page has one.
    pub crop: Option<[f64; 4]>,
}

impl BlankPage {
    /// A page of a size in points, its bottom-left corner at the origin.
    pub fn of_size(width: f64, height: f64) -> Self {
        Self {
            media: [0.0, 0.0, width, height],
            crop: None,
        }
    }

    /// A page of a given box.
    pub fn of_box(media: [f64; 4]) -> Self {
        Self { media, crop: None }
    }

    /// The same page with a crop box.
    pub fn cropped(mut self, crop: [f64; 4]) -> Self {
        self.crop = Some(crop);
        self
    }
}

/// A page's own page boxes — the entries the page dictionary itself holds, not the ones
/// it inherits. This is what one undo step of a page edit puts back.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PageBoxes {
    /// The page's own `/MediaBox`, when it has one.
    pub media: Option<[f64; 4]>,
    /// The page's own `/CropBox`, when it has one.
    pub crop: Option<[f64; 4]>,
}

/// What a page's size is set to, and what happens to the content that was on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    /// The displayed size in points, as the page is viewed (after its rotation).
    pub size: Option<(f64, f64)>,
    /// The page's rotation in degrees, when it is to change.
    pub rotation: Option<i64>,
    /// Which part of the old content stays where it was.
    pub anchor: Anchor,
    /// Whether the old content is scaled into the new box instead.
    pub fit: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            size: None,
            rotation: None,
            anchor: Anchor::TopLeft,
            fit: false,
        }
    }
}

impl PdfFile {
    /// The pages of the file, in reading order.
    pub fn page_ids(&self) -> Vec<lopdf::ObjectId> {
        self.shared().borrow().get_pages().into_values().collect()
    }

    /// Add `count` empty pages before page `at`; `at` may be one past the last page.
    pub fn insert_blank(&self, at: usize, page: BlankPage, count: usize) -> Result<()> {
        let mut ids = self.flatten()?;
        if at > ids.len() {
            return Err(FileError::NoSuchPage(at));
        }
        let new: Vec<lopdf::ObjectId> = (0..count).map(|_| self.blank_page(page)).collect();
        ids.splice(at..at, new);
        self.set_page_ids(&ids)
    }

    /// Copy pages of another file in before page `at`.
    ///
    /// The pages are copied with everything they refer to, so the source file can be
    /// closed afterwards; this is pikepdf's `copy_foreign` over a page.
    pub fn insert_pages_from(&self, at: usize, source: &PdfFile, pages: &[usize]) -> Result<()> {
        let mut ids = self.flatten()?;
        if at > ids.len() {
            return Err(FileError::NoSuchPage(at));
        }
        source.flatten()?;
        let chosen = source.page_ids();
        let mut copies = Vec::new();
        {
            let from = source.shared();
            let from = from.borrow();
            let into = self.shared();
            let mut into = into.borrow_mut();
            for index in pages {
                let id = *chosen.get(*index).ok_or(FileError::NoSuchPage(*index))?;
                copies.push(crate::workspace::copy_foreign(&from, id, &mut into));
            }
        }
        ids.splice(at..at, copies);
        self.set_page_ids(&ids)
    }

    /// Remove pages. At least one page has to be left.
    pub fn delete_pages(&self, pages: &[usize]) -> Result<()> {
        let mut ids = self.flatten()?;
        let mut chosen: Vec<usize> = pages.to_vec();
        chosen.sort_unstable();
        chosen.dedup();
        if let Some(page) = chosen.iter().find(|page| **page >= ids.len()) {
            return Err(FileError::NoSuchPage(*page));
        }
        if chosen.len() >= ids.len() {
            return Err(FileError::LastPage);
        }
        for page in chosen.iter().rev() {
            ids.remove(*page);
        }
        self.set_page_ids(&ids)?;
        self.shared().borrow_mut().prune_objects();
        Ok(())
    }

    /// Put a copy of a page right after it.
    ///
    /// The copy owns its own content streams, so editing one of the two pages leaves the
    /// other alone — the Python original copies through a scratch file for the same
    /// reason, and this goes through one too.
    pub fn duplicate_page(&self, page: usize) -> Result<()> {
        let mut ids = self.flatten()?;
        let id = *ids.get(page).ok_or(FileError::NoSuchPage(page))?;
        let mut scratch = lopdf::Document::with_version("1.7");
        let parked = {
            let file = self.shared();
            let file = file.borrow();
            crate::workspace::copy_foreign(&file, id, &mut scratch)
        };
        let copy = {
            let file = self.shared();
            let mut file = file.borrow_mut();
            crate::workspace::copy_foreign(&scratch, parked, &mut file)
        };
        ids.insert(page + 1, copy);
        self.set_page_ids(&ids)
    }

    /// Move a page to another index, the pages between it and there closing the gap.
    pub fn move_page(&self, page: usize, to: usize) -> Result<()> {
        let mut ids = self.flatten()?;
        if page >= ids.len() {
            return Err(FileError::NoSuchPage(page));
        }
        if to >= ids.len() {
            return Err(FileError::NoSuchPage(to));
        }
        let id = ids.remove(page);
        ids.insert(to, id);
        self.set_page_ids(&ids)
    }

    /// Turn pages by `delta` degrees, on top of the rotation they already have.
    ///
    /// Only quarter turns: a page box is a rectangle, and the Python original's pikepdf
    /// refuses anything else as well.
    pub fn rotate_pages(&self, pages: &[usize], delta: i64) -> Result<()> {
        if delta % 90 != 0 {
            return Err(FileError::Rotation(delta));
        }
        let ids = self.flatten()?;
        for page in pages {
            let id = *ids.get(*page).ok_or(FileError::NoSuchPage(*page))?;
            let file = self.shared();
            let mut file = file.borrow_mut();
            // both reduced first: a hostile /Rotate near i64::MAX must not overflow
            let turned = turn(rotation(&file, id)) + turn(delta);
            if let Ok(dict) = file.get_dictionary_mut(id) {
                dict.set("Rotate", lopdf::Object::Integer(turn(turned)));
            }
        }
        Ok(())
    }

    /// Set the size and rotation of pages, and say what happens to the content.
    pub fn set_page_setup(&self, pages: &[usize], setup: &PageSetup) -> Result<()> {
        let ids = self.flatten()?;
        for page in pages {
            let id = *ids.get(*page).ok_or(FileError::NoSuchPage(*page))?;
            if let Some(degrees) = setup.rotation {
                let file = self.shared();
                let mut file = file.borrow_mut();
                if turn(rotation(&file, id)) != turn(degrees)
                    && let Ok(dict) = file.get_dictionary_mut(id)
                {
                    dict.set("Rotate", lopdf::Object::Integer(turn(degrees)));
                }
            }
            if let Some(size) = setup.size {
                self.resize_page(id, size, setup.anchor, setup.fit);
            }
        }
        Ok(())
    }

    /// Set the page box, the content box and the rotation of pages outright.
    pub fn set_layout(
        &self,
        pages: &[usize],
        media: [f64; 4],
        crop: Option<[f64; 4]>,
        rotation: i64,
    ) -> Result<()> {
        let ids = self.flatten()?;
        for page in pages {
            let id = *ids.get(*page).ok_or(FileError::NoSuchPage(*page))?;
            let file = self.shared();
            let mut file = file.borrow_mut();
            let Ok(dict) = file.get_dictionary_mut(id) else {
                continue;
            };
            dict.set("MediaBox", box_array(rounded(media)));
            match crop {
                Some(values) => dict.set("CropBox", box_array(rounded(values))),
                None => {
                    dict.remove(b"CropBox");
                }
            }
            dict.set("Rotate", lopdf::Object::Integer(turn(rotation)));
        }
        Ok(())
    }

    /// The document information dictionary, every field as text (missing ones empty).
    pub fn info(&self) -> BTreeMap<InfoField, String> {
        let file = self.shared();
        let file = file.borrow();
        let dict = file
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|object| resolved(&*file, object))
            .and_then(|object| object.as_dict().ok());
        InfoField::ALL
            .into_iter()
            .map(|field| {
                let value = dict
                    .and_then(|dict| dict.get(key_of(field)).ok())
                    .and_then(|object| resolved(&*file, object))
                    .and_then(|object| object.as_str().ok())
                    .map(text_of)
                    .unwrap_or_default();
                (field, value)
            })
            .collect()
    }

    /// Change information fields. An empty value removes the field.
    pub fn set_info(&self, values: &[(InfoField, String)]) -> Result<()> {
        let id = self.info_id();
        let file = self.shared();
        let mut file = file.borrow_mut();
        let Ok(dict) = file.get_dictionary_mut(id) else {
            return Ok(());
        };
        for (field, value) in values {
            if value.is_empty() {
                dict.remove(key_of(*field));
            } else {
                dict.set(key_of(*field).to_vec(), text_string(value));
            }
        }
        Ok(())
    }

    /// The given pages as a new file, which the caller saves. This file is not changed.
    pub fn extract_pages(&self, pages: &[usize]) -> Result<lopdf::Document> {
        self.flatten()?;
        let ids = self.page_ids();
        let mut out = lopdf::Document::with_version("1.7");
        let pages_id = out.new_object_id();
        let mut kids = Vec::new();
        {
            let file = self.shared();
            let file = file.borrow();
            for page in pages {
                let id = *ids.get(*page).ok_or(FileError::NoSuchPage(*page))?;
                let copy = crate::workspace::copy_foreign(&file, id, &mut out);
                if let Ok(dict) = out.get_dictionary_mut(copy) {
                    dict.set("Parent", lopdf::Object::Reference(pages_id));
                }
                kids.push(lopdf::Object::Reference(copy));
            }
        }
        let count = kids.len() as i64;
        let mut tree = lopdf::Dictionary::new();
        tree.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
        tree.set("Kids", lopdf::Object::Array(kids));
        tree.set("Count", lopdf::Object::Integer(count));
        out.objects
            .insert(pages_id, lopdf::Object::Dictionary(tree));
        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", lopdf::Object::Reference(pages_id));
        let catalog_id = out.add_object(lopdf::Object::Dictionary(catalog));
        out.trailer
            .set("Root", lopdf::Object::Reference(catalog_id));
        Ok(out)
    }

    /// The box a page's content is cut to: its `/CropBox`, else its `/MediaBox`.
    ///
    /// Inherited, and brought into `[left, bottom, right, top]` order. A renderer that
    /// cannot open the page sizes a blank one from this.
    pub fn page_crop_box(&self, page: usize) -> Result<[f64; 4]> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let file = file.borrow();
        Ok(crop_box(&file, id))
    }

    /// A page's `/Rotate`, inherited, in `0..360`.
    pub fn page_rotation(&self, page: usize) -> Result<i64> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let file = file.borrow();
        Ok(turn(rotation(&file, id)))
    }

    /// A page's own page boxes, inherited ones left out.
    pub fn page_boxes(&self, page: usize) -> Result<PageBoxes> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let file = file.borrow();
        let dict = file.get_dictionary(id)?;
        Ok(PageBoxes {
            media: own_box(&file, dict, b"MediaBox"),
            crop: own_box(&file, dict, b"CropBox"),
        })
    }

    /// The page boxes in effect for a page, inherited ones included.
    ///
    /// This is the box a viewer draws the page in. The Python original's pikepdf writes
    /// every inherited attribute into the page as soon as the file is opened, so there it
    /// is the same thing as [`PdfFile::page_boxes`]; here a page keeps inheriting until
    /// an operation flattens the tree, and this is the question that has the same answer
    /// either way.
    pub fn page_boxes_effective(&self, page: usize) -> Result<PageBoxes> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let file = file.borrow();
        let one = |key: &[u8]| {
            inherited(&file, id, key)
                .as_ref()
                .and_then(|object| resolved(&*file, object))
                .and_then(|object| object.as_array().ok())
                .and_then(|array| four_numbers(&file, array))
        };
        Ok(PageBoxes {
            media: one(b"MediaBox"),
            crop: one(b"CropBox"),
        })
    }

    /// Put a page's own page boxes back. A box of `None` is removed from the page.
    pub fn set_page_boxes(&self, page: usize, boxes: &PageBoxes) -> Result<()> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let mut file = file.borrow_mut();
        let dict = file.get_dictionary_mut(id)?;
        for (key, values) in [
            (b"MediaBox".as_slice(), boxes.media),
            (b"CropBox".as_slice(), boxes.crop),
        ] {
            match values {
                Some(values) => dict.set(key.to_vec(), box_array(values)),
                None => {
                    dict.remove(key);
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ the page tree

    /// Write every inherited attribute into the pages themselves and return them in order.
    ///
    /// Every operation here starts with this, so a page carries what it needs and the
    /// node it inherited from can be rewritten or dropped.
    fn flatten(&self) -> Result<Vec<lopdf::ObjectId>> {
        let ids = self.page_ids();
        if ids.is_empty() {
            return Err(FileError::NoSuchPage(0));
        }
        let file = self.shared();
        let mut file = file.borrow_mut();
        for id in &ids {
            for key in INHERITED {
                if file.get_dictionary(*id).is_ok_and(|dict| dict.has(key)) {
                    continue;
                }
                if let Some(value) = inherited(&file, *id, key)
                    && let Ok(dict) = file.get_dictionary_mut(*id)
                {
                    dict.set(key.to_vec(), value);
                }
            }
        }
        Ok(ids)
    }

    /// Make the file's page tree one node with these pages as its kids, in this order.
    fn set_page_ids(&self, ids: &[lopdf::ObjectId]) -> Result<()> {
        let file = self.shared();
        let mut file = file.borrow_mut();
        let pages_id = file
            .catalog()
            .and_then(|catalog| catalog.get(b"Pages"))
            .and_then(lopdf::Object::as_reference)?;
        for id in ids {
            if let Ok(dict) = file.get_dictionary_mut(*id) {
                dict.set("Parent", lopdf::Object::Reference(pages_id));
            }
        }
        let kids = ids
            .iter()
            .map(|id| lopdf::Object::Reference(*id))
            .collect::<Vec<_>>();
        let count = kids.len() as i64;
        if let Ok(tree) = file.get_dictionary_mut(pages_id) {
            tree.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
            tree.set("Kids", lopdf::Object::Array(kids));
            tree.set("Count", lopdf::Object::Integer(count));
            tree.remove(b"Parent");
        }
        Ok(())
    }

    /// An empty page with its own (empty) resources and content stream.
    fn blank_page(&self, page: BlankPage) -> lopdf::ObjectId {
        let file = self.shared();
        let mut file = file.borrow_mut();
        let content = file.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            Vec::new(),
        )));
        let mut dict = lopdf::Dictionary::new();
        dict.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        dict.set("MediaBox", box_array(page.media));
        if let Some(crop) = page.crop {
            dict.set("CropBox", box_array(crop));
        }
        dict.set(
            "Resources",
            lopdf::Object::Dictionary(lopdf::Dictionary::new()),
        );
        dict.set("Contents", lopdf::Object::Reference(content));
        file.add_object(lopdf::Object::Dictionary(dict))
    }

    /// The `/Info` dictionary, made (and hung off the trailer) when the file has none.
    fn info_id(&self) -> lopdf::ObjectId {
        let file = self.shared();
        let mut file = file.borrow_mut();
        if let Ok(lopdf::Object::Reference(id)) = file.trailer.get(b"Info")
            && file.has_object(*id)
        {
            return *id;
        }
        let existing = file
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|object| object.as_dict().ok())
            .cloned()
            .unwrap_or_default();
        let id = file.add_object(lopdf::Object::Dictionary(existing));
        file.trailer.set("Info", lopdf::Object::Reference(id));
        id
    }

    /// Give a page a new size, keeping the part of the old content the anchor names, or
    /// scaling all of it into the new box.
    fn resize_page(&self, id: lopdf::ObjectId, size: (f64, f64), anchor: Anchor, fit: bool) {
        let (left, bottom, right, top) = {
            let file = self.shared();
            let file = file.borrow();
            let values = crop_box(&file, id);
            (values[0], values[1], values[2], values[3])
        };
        let (old_width, old_height) = (right - left, top - bottom);
        let (mut width, mut height) = size;
        {
            let file = self.shared();
            let file = file.borrow();
            if turn(rotation(&file, id)) % 180 != 0 {
                // the box is stored sideways, so the size given for the view has to turn too
                std::mem::swap(&mut width, &mut height);
            }
        }
        let media = if fit && old_width > 0.0 && old_height > 0.0 {
            let scale = (width / old_width).min(height / old_height);
            let dx = (width - old_width * scale) / 2.0 - left * scale;
            let dy = (height - old_height * scale) / 2.0 - bottom * scale;
            self.wrap_content(id, scale, dx, dy);
            [0.0, 0.0, width, height]
        } else {
            match anchor {
                Anchor::Center => {
                    let (cx, cy) = ((left + right) / 2.0, (bottom + top) / 2.0);
                    [
                        cx - width / 2.0,
                        cy - height / 2.0,
                        cx + width / 2.0,
                        cy + height / 2.0,
                    ]
                }
                Anchor::BottomLeft => [left, bottom, left + width, bottom + height],
                Anchor::TopLeft => [left, top - height, left + width, top],
            }
        };
        let file = self.shared();
        let mut file = file.borrow_mut();
        if let Ok(dict) = file.get_dictionary_mut(id) {
            dict.set("MediaBox", box_array(rounded(media)));
            for key in DROPPED_BOXES {
                dict.remove(key);
            }
        }
    }

    /// Put the page's content inside `q <scale> cm` ... `Q`, so all of it is scaled.
    ///
    /// The old streams are left as they are and two short ones are put around them: the
    /// bytes a page editor produced stay the bytes they were (the Python original adds
    /// streams the same way).
    fn wrap_content(&self, id: lopdf::ObjectId, scale: f64, dx: f64, dy: f64) {
        let file = self.shared();
        let mut file = file.borrow_mut();
        let existing: Vec<lopdf::Object> =
            match file.get_dictionary(id).and_then(|d| d.get(b"Contents")) {
                Ok(lopdf::Object::Array(items)) => items.clone(),
                Ok(object @ lopdf::Object::Reference(_)) => vec![object.clone()],
                Ok(lopdf::Object::Stream(_)) | Ok(_) | Err(_) => Vec::new(),
            };
        let before = format!("q {scale:.6} 0 0 {scale:.6} {dx:.4} {dy:.4} cm\n");
        let head = file.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            before.into_bytes(),
        )));
        let tail = file.add_object(lopdf::Object::Stream(lopdf::Stream::new(
            lopdf::Dictionary::new(),
            b"\nQ".to_vec(),
        )));
        let mut contents = vec![lopdf::Object::Reference(head)];
        contents.extend(existing);
        contents.push(lopdf::Object::Reference(tail));
        if let Ok(dict) = file.get_dictionary_mut(id) {
            dict.set("Contents", lopdf::Object::Array(contents));
        }
    }
}

/// The value of an inherited attribute, found by following `/Parent`.
pub(crate) fn inherited(
    file: &lopdf::Document,
    page: lopdf::ObjectId,
    key: &[u8],
) -> Option<lopdf::Object> {
    let mut node = file.get_dictionary(page).ok()?;
    for _ in 0..MAX_PARENTS {
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        let parent = node.get(b"Parent").ok()?.as_reference().ok()?;
        node = file.get_dictionary(parent).ok()?;
    }
    None
}

/// One box of a page dictionary, as four numbers, when the page itself holds it.
fn own_box(file: &lopdf::Document, dict: &lopdf::Dictionary, key: &[u8]) -> Option<[f64; 4]> {
    let array = dict
        .get(key)
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_array().ok())?;
    four_numbers(file, array)
}

/// An array of exactly four numbers, references resolved.
fn four_numbers(file: &lopdf::Document, array: &[lopdf::Object]) -> Option<[f64; 4]> {
    let numbers: Vec<f64> = array
        .iter()
        .filter_map(|item| resolved(file, item))
        .filter_map(|item| item.as_float().ok())
        .map(f64::from)
        .collect();
    match numbers[..] {
        [left, bottom, right, top] => Some([left, bottom, right, top]),
        _ => None,
    }
}

/// A page's `/Rotate`, inherited if the page itself has none.
fn rotation(file: &lopdf::Document, page: lopdf::ObjectId) -> i64 {
    inherited(file, page, b"Rotate")
        .as_ref()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_i64().ok())
        .unwrap_or(0)
}

/// A rotation brought into `0..360`, the way a viewer reads it.
fn turn(degrees: i64) -> i64 {
    degrees.rem_euclid(360)
}

/// The box a page's content is cut to: its `/CropBox`, else its `/MediaBox`.
fn crop_box(file: &lopdf::Document, page: lopdf::ObjectId) -> [f64; 4] {
    for key in [b"CropBox".as_slice(), b"MediaBox".as_slice()] {
        let Some(value) = inherited(file, page, key) else {
            continue;
        };
        let Some(array) = resolved(file, &value).and_then(|object| object.as_array().ok()) else {
            continue;
        };
        let numbers: Vec<f64> = array
            .iter()
            .filter_map(|item| resolved(file, item))
            .filter_map(|item| item.as_float().ok())
            .map(f64::from)
            .collect();
        if let [left, bottom, right, top] = numbers[..] {
            return [
                left.min(right),
                bottom.min(top),
                left.max(right),
                bottom.max(top),
            ];
        }
    }
    DEFAULT_BOX
}

/// Box numbers rounded the way the Python original rounds them before writing.
fn rounded(values: [f64; 4]) -> [f64; 4] {
    values.map(|value| (value * 10_000.0).round() / 10_000.0)
}

fn key_of(field: InfoField) -> &'static [u8] {
    field.pdf_key().as_bytes().split_at(1).1
}

/// A PDF text string's text: UTF-16 when it carries the byte order mark, else Latin-1,
/// which is what PDFDocEncoding is for every byte a viewer shows.
pub(crate) fn text_of(bytes: &[u8]) -> String {
    if let [0xFE, 0xFF, rest @ ..] = bytes {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Text as a PDF string: plain bytes while every character fits in one, else UTF-16.
pub(crate) fn text_string(text: &str) -> lopdf::Object {
    if text.len() == text.chars().count() && text.chars().all(|c| (c as u32) < 0x100) {
        return lopdf::Object::string_literal(text.as_bytes().to_vec());
    }
    let mut bytes = vec![0xFE, 0xFF];
    for unit in text.encode_utf16() {
        bytes.extend(unit.to_be_bytes());
    }
    lopdf::Object::String(bytes, lopdf::StringFormat::Hexadecimal)
}
