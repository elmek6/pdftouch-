//! One page as the core sees it: the real [`Resources`] and [`PageModel`] behind `lopdf`.
//!
//! Everything stage A4 left at a trait boundary is answered here. The core asks about a
//! page's resources with a name and gets a dictionary the interpreter can read; it asks
//! for a resource to be added and gets back the name it ended up under; it hands back
//! edited content stream bytes and they go into the page.
//!
//! The resource dictionaries are read once, when the surface is built, and converted into
//! the core's own [`Dict`]. They are read again after anything is added, the way the
//! Python original reloads a page's fonts after inserting one (`insert.add_text`), so a
//! newly added font is editable straight away.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use pdftouch_core::clipboard::{ClipResource, DocumentId, free_clip_name};
use pdftouch_core::editor::{PageModel, ResourceCategory};
use pdftouch_core::fonts::{FontDict, FontInfo, FontTable};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::lexer::{Dict, Name, Object};

use crate::convert::{self, resolved, to_core_dict};
use crate::workspace::{
    ResourceHandle, SharedDocument, copy_foreign, remove_unreachable, same_resource,
};

/// The name a page's own `/Resources` entry has.
const RESOURCES: &[u8] = b"Resources";

/// The prefix the alpha states this program makes are named with.
const ALPHA_PREFIX: &str = "GSa";

/// The keys an `/ExtGState` may hold and still count as one of ours to reuse.
const ALPHA_KEYS: [&str; 3] = ["Type", "ca", "CA"];

/// A page of an open file, as the core's traits need it.
///
/// It keeps a handle on the whole file, because a page's resources may be inherited from
/// a parent node and an added resource becomes a new object in the file.
pub struct PageSurface {
    file: SharedDocument,
    document: DocumentId,
    page: lopdf::ObjectId,
    contents: Vec<lopdf::ObjectId>,
    cache: ResourceCache,
    /// The bucket entries added (pasted or new) since [`Self::take_pasted`] was last called.
    pasted: Vec<(ResourceCategory, String)>,
}

/// The page's resource dictionaries, converted once into what the core reads.
#[derive(Debug, Default)]
struct ResourceCache {
    fonts: FontTable,
    xobject: Vec<(String, Dict)>,
    ext_gstate: Vec<(String, Dict)>,
}

impl ResourceCache {
    fn find<'a>(bucket: &'a [(String, Dict)], name: &str) -> Option<&'a Dict> {
        bucket
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, dict)| dict)
    }
}

impl PageSurface {
    /// Build a surface over one page of a file.
    ///
    /// `document` is the identity the file is known by, so a clip can tell whether it is
    /// being pasted back where it came from.
    pub fn new(file: SharedDocument, document: DocumentId, page: lopdf::ObjectId) -> Self {
        let contents = file.borrow().get_page_contents(page);
        let mut surface = Self {
            file,
            document,
            page,
            contents,
            cache: ResourceCache::default(),
            pasted: Vec::new(),
        };
        surface.reload();
        surface
    }

    /// The page's object id in its file.
    pub fn page_id(&self) -> lopdf::ObjectId {
        self.page
    }

    /// The identity of the file this page is in.
    pub fn document(&self) -> DocumentId {
        self.document
    }

    /// The file this page is in, for the document layer.
    pub fn file(&self) -> SharedDocument {
        Rc::clone(&self.file)
    }

    /// The page's content streams, in the order they are drawn.
    pub fn contents(&self) -> &[lopdf::ObjectId] {
        &self.contents
    }

    /// The page's content streams, joined with a newline between them.
    ///
    /// The join matters: two streams may split an instruction's operands only at a
    /// white-space boundary, and the Python original joins them the same way.
    pub fn content(&self) -> Vec<u8> {
        let file = self.file.borrow();
        let mut out = Vec::new();
        for id in &self.contents {
            if !out.is_empty() {
                out.push(b'\n');
            }
            if let Ok(stream) = file.get_object(*id).and_then(lopdf::Object::as_stream) {
                // bounded, because a content stream comes from a file we did not write
                out.extend(
                    stream
                        .get_plain_content_with_limit(crate::file::MAX_STREAM)
                        .unwrap_or_default(),
                );
            }
        }
        out
    }

    /// The fonts of the page, including the ones that failed to load.
    pub fn fonts(&self) -> &FontTable {
        &self.cache.fonts
    }

    /// Read the page's resource dictionaries again.
    ///
    /// Called when the surface is built and after anything is added, so what the core
    /// reads is never behind what the file holds.
    pub fn reload(&mut self) {
        let file = self.file.borrow();
        self.cache = ResourceCache {
            fonts: FontTable::load(font_dicts(&file, self.page)),
            xobject: bucket_dicts(&file, self.page, ResourceCategory::XObject),
            ext_gstate: bucket_dicts(&file, self.page, ResourceCategory::ExtGState),
        };
    }

    /// The page's own `/Resources`, put there (from the inherited one) if it has none.
    ///
    /// This is what the Python original does before adding anything: a page that inherits
    /// its resources gets its own copy first, so adding to it cannot change a sibling page.
    fn own_resources(&mut self) -> lopdf::ObjectId {
        let inherited = {
            let file = self.file.borrow();
            match own_resources_id(&file, self.page) {
                Some(id) => return id,
                None => inherited_resources(&file, self.page).unwrap_or_default(),
            }
        };
        let mut file = self.file.borrow_mut();
        let id = file.add_object(lopdf::Object::Dictionary(inherited));
        if let Ok(page) = file.get_dictionary_mut(self.page) {
            page.set(RESOURCES, lopdf::Object::Reference(id));
        }
        id
    }

    /// The page's own resource bucket for a category, made if it is not there.
    fn own_bucket(&mut self, category: ResourceCategory) -> lopdf::ObjectId {
        let resources = self.own_resources();
        let key = category.key().as_bytes().to_vec();
        {
            let file = self.file.borrow();
            if let Ok(dict) = file.get_dictionary(resources)
                && let Ok(lopdf::Object::Reference(id)) = dict.get(&key)
            {
                return *id;
            }
        }
        // a direct bucket (or none at all) becomes an indirect one, so adding to it is a
        // single lookup from here on
        let existing = {
            let file = self.file.borrow();
            file.get_dictionary(resources)
                .ok()
                .and_then(|dict| dict.get(&key).ok())
                .and_then(|object| resolved(&*file, object))
                .and_then(|object| object.as_dict().ok())
                .cloned()
                .unwrap_or_default()
        };
        let mut file = self.file.borrow_mut();
        let id = file.add_object(lopdf::Object::Dictionary(existing));
        if let Ok(dict) = file.get_dictionary_mut(resources) {
            dict.set(key, lopdf::Object::Reference(id));
        }
        id
    }

    /// The object a handle stands for, in this page's own file.
    ///
    /// A resource this program just built is already there. A copied one waits in its
    /// holder: when a page of this file has the very same content under the same category
    /// that object is used again, otherwise it is copied in (pikepdf's `copy_foreign`).
    fn local(
        &self,
        category: ResourceCategory,
        handle: &ResourceHandle,
    ) -> Option<lopdf::ObjectId> {
        let Some(holder) = handle.holder() else {
            return (handle.document == self.document
                && self.file.borrow().has_object(handle.object))
            .then_some(handle.object);
        };
        if let Some(object) = self.find_in_file(category, holder, handle.object) {
            return Some(object);
        }
        Some(copy_foreign(
            holder,
            handle.object,
            &mut self.file.borrow_mut(),
        ))
    }

    /// An indirect resource of any page of the file with the content of a copied one.
    fn find_in_file(
        &self,
        category: ResourceCategory,
        holder: &lopdf::Document,
        object: lopdf::ObjectId,
    ) -> Option<lopdf::ObjectId> {
        let file = self.file.borrow();
        let mut seen = BTreeSet::new();
        file.get_pages().values().find_map(|page| {
            let resources = inherited_resources(&file, *page)?;
            bucket_of(&file, &resources, category)?
                .iter()
                .filter_map(|(_, entry)| entry.as_reference().ok())
                .find(|id| {
                    seen.insert(*id)
                        && same_resource(holder, object, &file, &lopdf::Object::Reference(*id))
                })
        })
    }

    /// The name a copied resource already has in a bucket, by content; `wanted` is tried
    /// first, so a paste back where it came from keeps its name.
    fn name_of_same(
        &self,
        bucket: lopdf::ObjectId,
        holder: &lopdf::Document,
        object: lopdf::ObjectId,
        wanted: &str,
    ) -> Option<String> {
        let file = self.file.borrow();
        let dict = file.get_dictionary(bucket).ok()?;
        let same = |entry: &lopdf::Object| same_resource(holder, object, &file, entry);
        if dict.get(wanted.as_bytes()).is_ok_and(same) {
            return Some(wanted.to_owned());
        }
        dict.iter()
            .filter(|(_, entry)| same(entry))
            // a name that is not text cannot be written back as it was
            .find_map(|(key, _)| String::from_utf8(key.clone()).ok())
    }

    /// The bucket entries added (pasted or new) since this was last asked.
    pub fn take_pasted(&mut self) -> Vec<(ResourceCategory, String)> {
        std::mem::take(&mut self.pasted)
    }

    /// Take an entry that was added out of its bucket again, with every object only it used,
    /// and hand back a copy to [`Self::put_back`].
    pub fn remove_pasted(
        &mut self,
        category: ResourceCategory,
        name: &str,
    ) -> Option<ResourceHandle> {
        let bucket = self.own_bucket(category);
        let parked = {
            let mut file = self.file.borrow_mut();
            let entry = file
                .get_dictionary_mut(bucket)
                .ok()?
                .remove(name.as_bytes())?;
            let parked = ResourceHandle::park(&file, &entry);
            if let lopdf::Object::Reference(id) = entry {
                remove_unreachable(&mut file, id);
            }
            parked
        };
        self.reload();
        Some(parked)
    }

    /// Put back an entry [`Self::remove_pasted`] took out, under the name it had.
    pub fn put_back(&mut self, category: ResourceCategory, name: &str, resource: &ResourceHandle) {
        if let Some(object) = self.local(category, resource) {
            self.put(category, name, object);
            self.reload();
        }
    }

    /// The name an object already has in a bucket, by object identity.
    ///
    /// The Python original compares `objgen`, which is exactly this: the same indirect
    /// object, not merely an equal one.
    fn name_of(&self, bucket: lopdf::ObjectId, object: lopdf::ObjectId) -> Option<String> {
        let file = self.file.borrow();
        let dict = file.get_dictionary(bucket).ok()?;
        dict.iter().find_map(|(key, value)| match value {
            lopdf::Object::Reference(id) if *id == object => {
                Some(String::from_utf8_lossy(key).into_owned())
            }
            _ => None,
        })
    }

    /// The first name of the form `prefix1`, `prefix2`, ... the bucket does not hold.
    fn free_name(&self, bucket: lopdf::ObjectId, prefix: &str) -> String {
        let file = self.file.borrow();
        let dict = file.get_dictionary(bucket).ok();
        (1u32..)
            .map(|n| format!("{prefix}{n}"))
            .find(|name| dict.is_none_or(|dict| !dict.has(name.as_bytes())))
            .unwrap_or_else(|| format!("{prefix}1"))
    }

    /// Put an object into a bucket under a name, making the bucket if needed.
    fn put(&mut self, category: ResourceCategory, name: &str, object: lopdf::ObjectId) {
        let bucket = self.own_bucket(category);
        let mut file = self.file.borrow_mut();
        if let Ok(dict) = file.get_dictionary_mut(bucket) {
            dict.set(name.as_bytes().to_vec(), lopdf::Object::Reference(object));
        }
    }
}

impl Resources for PageSurface {
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        ResourceCache::find(&self.cache.xobject, name)
    }

    fn ext_gstate(&self, name: &str) -> Option<&Dict> {
        ResourceCache::find(&self.cache.ext_gstate, name)
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.cache.fonts.get(name)
    }
}

impl PageModel for PageSurface {
    type Resource = ResourceHandle;

    fn add_resource(&mut self, category: ResourceCategory, resource: Self::Resource) -> Name {
        let Some(object) = self.local(category, &resource) else {
            // nothing to add: keep a name the content stream can still carry
            return Name::new(format!("{}1", category.prefix().unwrap_or("R")));
        };
        let bucket = self.own_bucket(category);
        if let Some(name) = self.name_of(bucket, object) {
            return Name::new(name);
        }
        let name = self.free_name(bucket, category.prefix().unwrap_or("R"));
        self.put(category, &name, object);
        self.pasted.push((category, name.clone()));
        self.reload();
        Name::new(name)
    }

    fn resource(&self, category: ResourceCategory, name: &str) -> Option<Self::Resource> {
        let file = self.file.borrow();
        let resources = own_resources_id(&file, self.page)
            .map(|id| file.get_dictionary(id).ok().cloned())
            .unwrap_or_else(|| inherited_resources(&file, self.page))?;
        let entry = bucket_of(&file, &resources, category)?
            .get(name.as_bytes())
            .ok()?;
        // a copy of its own, so the clip outlives the document it came from
        Some(ResourceHandle::park(&file, entry))
    }

    fn add_clip_resource(&mut self, resource: &ClipResource<Self::Resource>) -> Name {
        let Some(source) = &resource.source else {
            return Name::new(resource.name.clone());
        };
        // what the page already has keeps its name, as in the Python original
        if let Some(holder) = source.holder() {
            let bucket = self.own_bucket(resource.category);
            if let Some(name) = self.name_of_same(bucket, holder, source.object, &resource.name) {
                // another page that shares the bucket may have put it there
                self.reload();
                return Name::new(name);
            }
        }
        let Some(object) = self.local(resource.category, source) else {
            return Name::new(resource.name.clone());
        };
        let bucket = self.own_bucket(resource.category);
        if let Some(name) = self.name_of(bucket, object) {
            return Name::new(name);
        }
        let name = {
            let file = self.file.borrow();
            let dict = file.get_dictionary(bucket).ok();
            free_clip_name(&resource.name, |candidate| {
                dict.is_some_and(|dict| dict.has(candidate.as_bytes()))
            })
        };
        self.put(resource.category, &name, object);
        self.pasted.push((resource.category, name.clone()));
        self.reload();
        Name::new(name)
    }

    fn alpha_state(&mut self, fill: f64, stroke: f64) -> Name {
        let bucket = self.own_bucket(ResourceCategory::ExtGState);
        for n in 1u32.. {
            let name = format!("{ALPHA_PREFIX}{n}");
            let entry = {
                let file = self.file.borrow();
                let dict = file.get_dictionary(bucket).ok();
                dict.and_then(|dict| dict.get(name.as_bytes()).ok())
                    .map(|object| {
                        // an entry that cannot be read at all counts as a foreign one,
                        // so it is stepped over rather than overwritten
                        resolved(&*file, object)
                            .and_then(|object| to_core_dict(&*file, object))
                            .unwrap_or_default()
                    })
            };
            match entry {
                // the first free number is where a new one goes
                None => {
                    let state = alpha_dict(fill, stroke);
                    let object = self.file.borrow_mut().add_object(state);
                    self.put(ResourceCategory::ExtGState, &name, object);
                    self.reload();
                    return Name::new(name);
                }
                // one of ours with the same alphas is used again
                Some(dict) if is_reusable_alpha(&dict, fill, stroke) => return Name::new(name),
                Some(_) => {}
            }
        }
        // 4 billion names taken is not a page; the last number is reused rather than failing
        Name::new(format!("{ALPHA_PREFIX}{}", u32::MAX))
    }

    fn set_page_box(&mut self, media: Option<[f64; 4]>, crop: Option<[f64; 4]>) {
        let mut file = self.file.borrow_mut();
        let Ok(page) = file.get_dictionary_mut(self.page) else {
            return;
        };
        if let Some(values) = media {
            page.set("MediaBox", convert::box_array(values));
        }
        if let Some(values) = crop {
            page.set("CropBox", convert::box_array(values));
        }
    }

    fn write_content(&mut self, data: &[u8]) {
        let mut file = self.file.borrow_mut();
        // one stream is written in place, so the file changes as little as possible;
        // several are replaced by the single stream the editor edited as one
        if let [only] = self.contents[..]
            && let Ok(lopdf::Object::Stream(stream)) = file.get_object_mut(only)
        {
            let compressed = stream.filters().is_ok_and(|filters| !filters.is_empty());
            if compressed {
                stream.set_plain_content(data.to_vec());
                let _ = stream.compress();
            } else {
                stream.set_plain_content(data.to_vec());
            }
            return;
        }
        let stream = lopdf::Stream::new(lopdf::Dictionary::new(), data.to_vec());
        let id = file.add_object(lopdf::Object::Stream(stream));
        if let Ok(page) = file.get_dictionary_mut(self.page) {
            page.set("Contents", lopdf::Object::Reference(id));
        }
        drop(file);
        self.contents = vec![id];
    }
}

/// The `/ExtGState` this program writes for an opacity: only the three keys, so it can be
/// recognised and used again later.
fn alpha_dict(fill: f64, stroke: f64) -> lopdf::Object {
    let mut dict = lopdf::Dictionary::new();
    dict.set("Type", lopdf::Object::Name(b"ExtGState".to_vec()));
    dict.set("ca", convert::number(fill));
    dict.set("CA", convert::number(stroke));
    lopdf::Object::Dictionary(dict)
}

/// Whether an existing `/ExtGState` is one of ours with these alphas.
///
/// The Python original's rule: its keys are a subset of `/Type`, `/ca`, `/CA` and both
/// alphas match. An entry that is missing counts as `-1`, so it never matches.
fn is_reusable_alpha(dict: &Dict, fill: f64, stroke: f64) -> bool {
    let only_ours = dict
        .iter()
        .all(|(key, _)| ALPHA_KEYS.contains(&key.as_str()));
    let value = |key: &str| dict.get(key).and_then(Object::as_f64).unwrap_or(-1.0);
    only_ours && value("ca") == fill && value("CA") == stroke
}

/// The id of the page's own `/Resources`, when it has one and it is indirect.
fn own_resources_id(file: &lopdf::Document, page: lopdf::ObjectId) -> Option<lopdf::ObjectId> {
    match file.get_dictionary(page).ok()?.get(RESOURCES).ok()? {
        lopdf::Object::Reference(id) => Some(*id),
        _ => None,
    }
}

/// The resource dictionary in effect for a page, following `/Parent` the way a viewer does.
pub(crate) fn inherited_resources(
    file: &lopdf::Document,
    page: lopdf::ObjectId,
) -> Option<lopdf::Dictionary> {
    let mut node = file.get_dictionary(page).ok()?;
    for _ in 0..convert::MAX_DEPTH {
        if let Ok(object) = node.get(RESOURCES)
            && let Some(resolved) = resolved(file, object)
            && let Ok(dict) = resolved.as_dict()
        {
            return Some(dict.clone());
        }
        let parent = node.get(b"Parent").ok()?.as_reference().ok()?;
        node = file.get_dictionary(parent).ok()?;
    }
    None
}

/// One bucket of a resource dictionary.
fn bucket_of<'a>(
    file: &'a lopdf::Document,
    resources: &'a lopdf::Dictionary,
    category: ResourceCategory,
) -> Option<&'a lopdf::Dictionary> {
    let entry = resources.get(category.key().as_bytes()).ok()?;
    resolved(file, entry)?.as_dict().ok()
}

/// One resource bucket, as the core's dictionaries, keyed by resource name.
fn bucket_dicts(
    file: &lopdf::Document,
    page: lopdf::ObjectId,
    category: ResourceCategory,
) -> Vec<(String, Dict)> {
    let Some(resources) = inherited_resources(file, page) else {
        return Vec::new();
    };
    let Some(bucket) = resources
        .get(category.key().as_bytes())
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_dict().ok())
    else {
        return Vec::new();
    };
    bucket
        .iter()
        .filter_map(|(name, value)| {
            let dict = resolved(file, value).and_then(|object| to_core_dict(file, object))?;
            Some((String::from_utf8_lossy(name).into_owned(), dict))
        })
        .collect()
}

/// Every font of a page, with the entries [`FontDict`] wants already resolved.
fn font_dicts(file: &lopdf::Document, page: lopdf::ObjectId) -> Vec<(String, FontDict)> {
    let Some(resources) = inherited_resources(file, page) else {
        return Vec::new();
    };
    let Some(bucket) = resources
        .get(ResourceCategory::Font.key().as_bytes())
        .ok()
        .and_then(|object| resolved(file, object))
        .and_then(|object| object.as_dict().ok())
    else {
        return Vec::new();
    };
    bucket
        .iter()
        .filter_map(|(name, value)| {
            let font = resolved(file, value)?.as_dict().ok()?;
            let entries = to_core_dict(file, &lopdf::Object::Dictionary(font.clone()))?;
            let descendant = font
                .get(b"DescendantFonts")
                .ok()
                .and_then(|object| resolved(file, object))
                .and_then(|object| object.as_array().ok())
                .and_then(|array| array.first())
                .and_then(|object| resolved(file, object))
                .and_then(|object| to_core_dict(file, object));
            let to_unicode = font
                .get(b"ToUnicode")
                .ok()
                .and_then(|object| resolved(file, object))
                .and_then(|object| object.as_stream().ok())
                .and_then(|stream| stream.decompressed_content().ok());
            Some((
                String::from_utf8_lossy(name).into_owned(),
                FontDict {
                    entries,
                    descendant,
                    to_unicode,
                },
            ))
        })
        .collect()
}

/// A page's own editor, so a caller does not have to assemble the content itself.
pub type Editor = pdftouch_core::editor::PageEditor<PageSurface>;

/// A surface kept behind a shared handle, for the document layer.
pub type SharedSurface = Rc<RefCell<PageSurface>>;
