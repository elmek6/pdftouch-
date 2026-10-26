//! One page alone in a new file: what the renderer is handed when only one page changed.
//!
//! The Python original calls this `Document._single_page`. After an edit of one page it
//! loads that page as a one-page document into PDFium and draws from it, so the other
//! pages keep the bitmaps they already have (the fourth invariant). The page has to look
//! exactly as it does inside the file, so the copy carries everything that affects how it
//! is drawn: the attributes it inherits from the page tree, the keys that belong to the
//! page itself, its annotations, and the document's optional-content configuration.
//!
//! Some pages cannot be shown this way. A page with form fields draws through the
//! document's `/AcroForm`, which a one-page copy does not have, so this says `None` and
//! the caller reloads the whole file instead — the Python original's fallback as well.

use crate::convert::resolved;
use crate::file::{PdfFile, Result};
use crate::pages::inherited;

/// Attributes a page inherits from the page tree; the copy gets the ones in effect.
const INHERITED: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Rotate", b"Resources"];

/// Keys that belong to the page itself and change how it is drawn.
const PAGE_KEYS: [&[u8]; 3] = [b"Contents", b"Group", b"UserUnit"];

/// Annotation keys that point back into the document the page came from.
///
/// They are left out: in a one-page copy they lead nowhere, and a destination or an
/// action pointing at a page that is not there is what makes PDFium refuse the file.
const ANNOT_LINKS: [&[u8]; 9] = [
    b"P",
    b"Dest",
    b"A",
    b"AA",
    b"Popup",
    b"IRT",
    b"Parent",
    b"StructParent",
    b"PA",
];

impl PdfFile {
    /// The page alone in a new file, as bytes, or `None` when that would not show it.
    ///
    /// `None` means "reload the whole file": the page has form fields, or something about
    /// it is unusual enough that the copy cannot be trusted (a malformed annotation, a
    /// page that is not a dictionary). The Python original treats every such case the
    /// same way, by catching the exception and reloading.
    pub fn single_page(&self, page: usize) -> Result<Option<Vec<u8>>> {
        let id = self.page_id(page)?;
        let file = self.shared();
        let file = file.borrow();
        let Ok(source) = file.get_dictionary(id) else {
            return Ok(None);
        };
        // an `/Annots` that is not an array is no annotations, as qpdf reads it for Python
        let annots = source
            .get(b"Annots")
            .ok()
            .and_then(|object| resolved(&*file, object))
            .and_then(|object| object.as_array().ok().cloned())
            .unwrap_or_default();
        let root = file
            .trailer
            .get(b"Root")
            .ok()
            .and_then(|object| resolved(&*file, object))
            .and_then(|object| object.as_dict().ok().cloned());
        let has_form = root
            .as_ref()
            .is_some_and(|root| root.get(b"AcroForm").is_ok());
        if has_form && annots.iter().any(|annot| is_widget(&file, annot)) {
            return Ok(None);
        }

        let mut out = lopdf::Document::with_version("1.7");
        let pages_id = out.new_object_id();
        let mut copy = lopdf::Dictionary::new();
        copy.set("Type", lopdf::Object::Name(b"Page".to_vec()));
        copy.set("Parent", lopdf::Object::Reference(pages_id));
        for key in INHERITED {
            if let Some(value) = inherited(&file, id, key) {
                let value = crate::workspace::copy_value_into(&file, &value, &mut out);
                copy.set(key.to_vec(), value);
            }
        }
        for key in PAGE_KEYS {
            if let Ok(value) = source.get(key) {
                let value = crate::workspace::copy_value_into(&file, value, &mut out);
                copy.set(key.to_vec(), value);
            }
        }
        if !annots.is_empty() {
            let mut copies = Vec::new();
            for annot in &annots {
                let Some(dict) = resolved(&*file, annot).and_then(|o| o.as_dict().ok().cloned())
                else {
                    return Ok(None);
                };
                let mut without = lopdf::Dictionary::new();
                for (key, value) in dict.iter() {
                    if ANNOT_LINKS.contains(&key.as_slice()) {
                        continue;
                    }
                    let value = crate::workspace::copy_value_into(&file, value, &mut out);
                    without.set(key.clone(), value);
                }
                copies.push(lopdf::Object::Reference(
                    out.add_object(lopdf::Object::Dictionary(without)),
                ));
            }
            copy.set("Annots", lopdf::Object::Array(copies));
        }

        let page_id = out.add_object(lopdf::Object::Dictionary(copy));
        let mut tree = lopdf::Dictionary::new();
        tree.set("Type", lopdf::Object::Name(b"Pages".to_vec()));
        tree.set(
            "Kids",
            lopdf::Object::Array(vec![lopdf::Object::Reference(page_id)]),
        );
        tree.set("Count", lopdf::Object::Integer(1));
        out.objects
            .insert(pages_id, lopdf::Object::Dictionary(tree));
        let mut catalog = lopdf::Dictionary::new();
        catalog.set("Type", lopdf::Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", lopdf::Object::Reference(pages_id));
        if let Some(properties) = root
            .as_ref()
            .and_then(|root| root.get(b"OCProperties").ok())
        {
            let value = crate::workspace::copy_value_into(&file, properties, &mut out);
            catalog.set("OCProperties", value);
        }
        let catalog_id = out.add_object(lopdf::Object::Dictionary(catalog));
        out.trailer
            .set("Root", lopdf::Object::Reference(catalog_id));
        let mut data = Vec::new();
        out.save_to(&mut data)?;
        Ok(Some(data))
    }
}

/// Whether an annotation is a form field, which a one-page copy cannot draw.
fn is_widget(file: &lopdf::Document, annot: &lopdf::Object) -> bool {
    resolved(file, annot)
        .and_then(|object| object.as_dict().ok())
        .and_then(|dict| dict.get(b"Subtype").ok())
        .and_then(|subtype| resolved(file, subtype))
        .is_some_and(|subtype| subtype.as_name().is_ok_and(|name| name == b"Widget"))
}
