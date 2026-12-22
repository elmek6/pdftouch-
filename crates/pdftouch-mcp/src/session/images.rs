//! `list_images` and `extract_image` (M-2): the pictures a page shows, listed without their
//! data, and one of them drawn small by PDFium (masks, rotation and colour spaces as the page
//! shows them) or, with `original`, its JPEG bytes as they are stored.

use pdftouch_core::clipboard::clip_bounds;
use pdftouch_core::interpreter::ObjectData;
use serde_json::json;

use super::*;
use crate::args::{ExtractImageArgs, ListImagesArgs};
use crate::out::{ImageList, ImageRow};

impl Session {
    /// `list_images`.
    pub fn list_images(&mut self, args: ListImagesArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        let count = doc.page_count();
        let pages: BTreeSet<usize> = match &args.pages {
            Some(list) => list
                .iter()
                .map(|page| page_index(*page, count))
                .collect::<Result<_, _>>()?,
            None => (0..count).collect(),
        };
        let mut rows = Vec::new();
        let mut unread = Vec::new();
        for page in pages {
            let page_version = wire_version(doc.page_version(page));
            let found: Option<Vec<(usize, Option<String>, ImageRow)>> =
                doc.editor(page).ok().map(|editor| {
                    let model = editor.model();
                    editor
                        .objects()
                        .iter()
                        .filter_map(|object| {
                            let info = image_info(model, object)?;
                            let name = match &object.data {
                                ObjectData::XObject(xobject) => Some(xobject.name.clone()),
                                _ => None,
                            };
                            let inline_bytes = match &object.data {
                                ObjectData::InlineImage(image) => Some(image.data.len()),
                                _ => None,
                            };
                            Some((
                                object.index,
                                name.clone(),
                                ImageRow {
                                    page: page_number(page),
                                    page_version,
                                    index: object.index,
                                    bbox_pt: None,
                                    pixel_width: info.width,
                                    pixel_height: info.height,
                                    colour_space: info.colorspace,
                                    bits_per_component: info.bpc,
                                    filter: info.filter,
                                    encoded_bytes: inline_bytes,
                                    inline: name.is_none(),
                                },
                            ))
                        })
                        .collect()
                });
            let Some(found) = found else {
                unread.push(page_number(page));
                continue;
            };
            let kinds = editor_kinds(doc, page);
            let layout = page_layout(doc, page);
            let boxes = (layout.error.is_none()
                && kinds.as_deref() == Some(layout.kinds.as_slice()))
            .then_some(layout.bounds);
            for (index, name, mut row) in found {
                row.bbox_pt = boxes
                    .as_ref()
                    .and_then(|boxes| boxes.get(index).copied())
                    .map(RectPt::of);
                if let Some(name) = name {
                    row.encoded_bytes = doc.file().xobject_len(page, &name);
                }
                rows.push(row);
            }
        }
        let (images, total) = window(rows, args.offset, args.limit);
        data(&ImageList {
            images,
            total,
            unread_pages: unread,
        })
    }

    /// `extract_image`.
    pub fn extract_image(&mut self, args: ExtractImageArgs) -> Result<ToolOutput, ToolError> {
        let invalid = |message: &str, hint: &str| {
            ToolError::new(
                ErrorCode::InvalidArgument,
                message.to_owned(),
                hint.to_owned(),
            )
        };
        let (doc, page, index) = self.address(args.address())?;
        let page_version = wire_version(doc.page_version(page));
        let (info, name, clip) = {
            let editor = doc.editor(page).map_err(|error| file_error(&error))?;
            let object = editor.object(index).map_err(|_| {
                ToolError::new(
                    ErrorCode::NotFound,
                    format!("page {} has no object {index}", args.page),
                    "indices come from list_objects or list_images",
                )
            })?;
            let info = image_info(editor.model(), object).ok_or_else(|| {
                invalid(
                    "this object is not an image",
                    "list_images names the images",
                )
            })?;
            let name = match &object.data {
                ObjectData::XObject(xobject) => Some(xobject.name.clone()),
                _ => None,
            };
            // the box of everything the clipping paths around it let through
            let clip = object
                .state
                .clips
                .iter()
                .filter_map(clip_bounds)
                .reduce(|a, b| {
                    [
                        a[0].max(b[0]),
                        a[1].max(b[1]),
                        a[2].min(b[2]),
                        a[3].min(b[3]),
                    ]
                });
            (info, name, clip)
        };
        let render = |scale: Option<f64>, dpi: Option<f64>| RenderObjectArgs {
            doc: args.doc,
            page: args.page,
            page_version: args.page_version,
            index: args.index,
            scale,
            max_px: args.max_px,
            dpi,
            format: args.format,
            quality: args.quality,
        };
        if !args.original {
            return self.render_object_within(render(None, Some(args.dpi.unwrap_or(100.0))), clip);
        }
        if args.dpi.is_some() || args.format.is_some() || args.quality.is_some() {
            return Err(invalid(
                "original takes no dpi, format or quality",
                "leave original out to get a smaller picture",
            ));
        }
        // a JPEG stored as it is: its bytes are the file
        let stored = (info.filter == "DCTDecode")
            .then(|| {
                name.as_deref()
                    .and_then(|name| doc.file().xobject_bytes(page, name))
            })
            .flatten()
            .filter(|bytes| bytes.starts_with(&[0xFF, 0xD8]));
        if let Some(jpeg) = stored {
            if image::base64_len(jpeg.len()) > crate::MAX_REPLY_BYTES {
                return Err(ToolError::new(
                    ErrorCode::LimitExceeded,
                    format!(
                        "the stored JPEG is {} bytes; the limit is about 6 MB",
                        jpeg.len()
                    ),
                    "leave original out: the picture comes at 100 dpi",
                ));
            }
            return Ok(ToolOutput::Image {
                png: jpeg,
                meta: json!({
                    "page_version": page_version,
                    "width_px": info.width,
                    "height_px": info.height,
                    "original": true
                }),
            });
        }
        // anything else: drawn at its own pixel size (PNG), within the render limits
        let layout = page_layout(doc, page);
        let bounds = layout.bounds.get(index).copied().ok_or_else(unavailable)?;
        let (width_pt, height_pt) = ((bounds[2] - bounds[0]).abs(), (bounds[3] - bounds[1]).abs());
        let per_pt = |px: i64, pt: f64| {
            let value = px as f64 / pt;
            (value.is_finite() && value > 0.0).then_some(value)
        };
        let scale = per_pt(info.width, width_pt)
            .into_iter()
            .chain(per_pt(info.height, height_pt))
            .fold(None, |best: Option<f64>, value| {
                Some(best.map_or(value, |b| b.max(value)))
            })
            .unwrap_or(DEFAULT_PAGE_SCALE);
        self.render_object_within(render(Some(scale), None), clip)
    }
}
