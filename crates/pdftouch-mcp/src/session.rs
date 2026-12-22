//! The open documents and the read tools that work on them (`docs/MCP.md`, M2).
//!
//! Pages count from 1 on the wire and from 0 inside; the conversion is [`page_index`] and
//! [`page_number`], and nothing else does it. A document is a [`pdftouch_doc::Document`] with the
//! same PDFium viewer the window program uses, so object order and the "editable" judgement are
//! the program's own (invariants 1 and 4).

mod batch;
mod columns;
mod edit;
mod files;
pub use files::{DEFAULT_PDF_BYTES, MAX_PDF_BYTES};
mod images;
mod text;

pub use text::{DEFAULT_TEXT_CHARS, MAX_TEXT_CHARS};

pub(crate) use batch::BatchRun;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use pdftouch_core::editor::{PageModel, Rgb};
use pdftouch_core::interpreter::{PageObject, Resources};
use pdftouch_core::kinds::Kind;
use pdftouch_core::objinfo::{base_size, image_info};
use pdftouch_core::pagerange::InfoField;
use pdftouch_doc::{Author, Document, PageVersion};
use pdftouch_pdf::pages::BlankPage;
use pdftouch_pdf::{FileError, FormFieldKind};
use pdftouch_pdfium::{FindOptions, FindPattern, PageLayout};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::args::{
    Address, ClipPt, CloseArgs, DocArgs, FindArgs, KindName, ListFormFieldsArgs, ListObjectsArgs,
    NewArgs, ObjectField, OpenArgs, PictureFormat, RectPt, RenderObjectArgs, RenderPageArgs,
};
use crate::image::{self, Pixel};
use crate::out::{
    Colour, DocumentDetail, DocumentList, DocumentRow, FontDetail, FontView, FormFieldList,
    FormFieldView, FormKindName, Hit, Hits, ImageView, InfoFields, ObjectDetail, ObjectList,
    ObjectView, Opened, PageRow, PictureMeta, Shown,
};
use crate::render::Render;
use crate::store::{DocStore, OwnedDocs};
use crate::{ErrorCode, ToolError, ToolOutput};

/// The longest side of a rendered picture, in pixels. A larger request is scaled down.
pub const MAX_RENDER_PX: usize = 4096;
/// A file bigger than this is not opened.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// `new_document` makes at most this many pages.
pub const MAX_NEW_PAGES: u64 = 1000;
/// `find_text` returns at most this many hits in all.
pub const MAX_HITS_TOTAL: usize = 5000;
/// A reply (JSON text or base64 picture) bigger than this is refused.
pub const MAX_REPLY_BYTES: usize = 8 * 1024 * 1024;

/// 100 dpi (M-1).
pub(crate) const DEFAULT_PAGE_SCALE: f64 = 100.0 / 72.0;
/// The most dots per inch a `render_*` call may ask for.
const MAX_DPI: f64 = 2400.0;
/// JPEG quality when none is given.
const DEFAULT_QUALITY: u8 = 85;
const DEFAULT_OBJECT_SCALE: f64 = 2.0;
const MM_PER_PT: f64 = 25.4 / 72.0;

/// How the server was started.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// The only folders files may be read from (canonical paths).
    pub roots: Vec<PathBuf>,
    /// Send the SHA-256 of document text instead of the text.
    pub redact: bool,
    /// `--allow-write`: the operator lets the tools write files (`save`, `save_as`,
    /// `export_pages`). Without it they answer `denied_by_user`.
    pub allow_write: bool,
    /// Whether the server answers the open window (`--live` through the pipe): writing asks
    /// the user in the window instead of reading `allow_write`.
    pub live: bool,
    /// `--feedback <file>`: where feedback records are kept (not tied to `--root`; the one file
    /// the server may append to without `--allow-write`). Without it they stay in memory.
    pub feedback: Option<PathBuf>,
}

impl Config {
    /// A configuration from folder names; every folder must exist (it is made canonical).
    pub fn new(roots: &[PathBuf], redact: bool) -> Result<Self, String> {
        let mut canonical = Vec::new();
        for root in roots {
            let path = std::fs::canonicalize(root)
                .map_err(|error| format!("--root {}: {error}", root.display()))?;
            if !path.is_dir() {
                return Err(format!("--root {}: not a folder", root.display()));
            }
            canonical.push(path);
        }
        Ok(Self {
            roots: canonical,
            redact,
            allow_write: false,
            live: false,
            feedback: None,
        })
    }

    /// The same configuration, with writing files allowed or not.
    #[must_use]
    pub fn allowing_write(mut self, allow: bool) -> Self {
        self.allow_write = allow;
        self
    }

    /// The same configuration for live mode (the window's server).
    #[must_use]
    pub fn living(mut self, live: bool) -> Self {
        self.live = live;
        self
    }

    /// The same configuration, with the file the feedback records are kept in.
    #[must_use]
    pub fn with_feedback(mut self, file: Option<PathBuf>) -> Self {
        self.feedback = file;
        self
    }
}

/// The open documents.
pub struct Session {
    config: Config,
    docs: Box<dyn DocStore>,
    /// The fonts of the Windows font folder, read once when `add_text` first needs them.
    installed_fonts: std::cell::OnceCell<Vec<pdftouch_core::truetype::FaceInfo>>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

// ------------------------------------------------------------------ small conversions

/// A page as the caller counts it (from 1) to the index inside (from 0).
pub fn page_index(page: u64, count: usize) -> Result<usize, ToolError> {
    usize::try_from(page)
        .ok()
        .and_then(|page| page.checked_sub(1))
        .filter(|index| *index < count)
        .ok_or_else(|| {
            ToolError::new(
                ErrorCode::InvalidArgument,
                format!("page {page}: the document has {count} pages, counted from 1"),
                "use a page from 1 to the page count (document_info)",
            )
        })
}

/// A page index inside to the number the caller sees.
pub fn page_number(index: usize) -> usize {
    index.saturating_add(1)
}

/// The page version on the wire: epoch and page counter in one number.
pub fn wire_version(version: PageVersion) -> u64 {
    (version.epoch.min(u64::from(u32::MAX)) << 32) | version.page.min(u64::from(u32::MAX))
}

fn data<T: Serialize>(value: &T) -> Result<ToolOutput, ToolError> {
    serde_json::to_value(value)
        .map(ToolOutput::Data)
        .map_err(|error| internal(error.to_string()))
}

fn internal(message: impl Into<String>) -> ToolError {
    ToolError::new(ErrorCode::Internal, message, "report with feedback")
}

fn file_error(error: &FileError) -> ToolError {
    match error {
        FileError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => ToolError::new(
            ErrorCode::NotFound,
            "no such file",
            "check the path; relative paths start at the first --root",
        ),
        FileError::NoSuchPage(_) => ToolError::new(
            ErrorCode::InvalidArgument,
            error.to_string(),
            "pages count from 1",
        ),
        FileError::Content(edit) => edit::edit_error(edit),
        FileError::LastPage
        | FileError::Rotation(_)
        | FileError::Font(_)
        | FileError::Image(_)
        | FileError::Form(_) => ToolError::new(
            ErrorCode::InvalidArgument,
            error.to_string(),
            "change the arguments and try again",
        ),
        other if other.needs_password() => ToolError::new(
            ErrorCode::PdfError,
            "the file is password protected, or the password is wrong",
            "call open_document again with password",
        ),
        other => ToolError::new(
            ErrorCode::PdfError,
            other.to_string(),
            "the file may be damaged or not a PDF",
        ),
    }
}

fn unavailable() -> ToolError {
    ToolError::new(
        ErrorCode::Unavailable,
        "pdfium.dll could not be loaded, so pages cannot be drawn or searched",
        "put pdfium.dll next to the program or in vendor/; list_objects still works",
    )
}

/// Document text, or its SHA-256 when redacting.
fn shown(text: &str, redact: bool) -> Shown {
    if redact {
        Shown {
            text: None,
            text_sha256: Some(format!("{:x}", Sha256::digest(text.as_bytes()))),
        }
    } else {
        Shown {
            text: Some(text.to_owned()),
            text_sha256: None,
        }
    }
}

/// The RGB of a colour instruction (`0 0 1 rg`, `0.5 g`, `c m y k K`), when it is a plain device
/// colour. The same rule as the window program's `colour.rs`.
fn parse_colour(raw: &[u8]) -> Option<Colour> {
    let text = std::str::from_utf8(raw).ok()?;
    let parts: Vec<&str> = text.split_ascii_whitespace().collect();
    let (op, rest) = parts.split_last()?;
    let mut numbers: Vec<f64> = Vec::new();
    for part in rest.iter().rev() {
        match part.parse::<f64>() {
            Ok(value) if value.is_finite() => numbers.push(value),
            _ => break,
        }
    }
    numbers.reverse();
    let generic = matches!(*op, "sc" | "scn" | "SC" | "SCN");
    let rgb = |r: f64, g: f64, b: f64| Rgb::new(r, g, b);
    let cmyk = |c: f64, m: f64, y: f64, k: f64| {
        rgb(
            (1.0 - c) * (1.0 - k),
            (1.0 - m) * (1.0 - k),
            (1.0 - y) * (1.0 - k),
        )
    };
    let colour = match (*op, numbers.as_slice()) {
        ("g" | "G", [gray, ..]) => rgb(*gray, *gray, *gray),
        ("sc" | "scn" | "SC" | "SCN", [gray]) if generic => rgb(*gray, *gray, *gray),
        ("rg" | "RG", [r, g, b, ..]) => rgb(*r, *g, *b),
        ("sc" | "scn" | "SC" | "SCN", [r, g, b]) if generic => rgb(*r, *g, *b),
        ("k" | "K", [c, m, y, k, ..]) => cmyk(*c, *m, *y, *k),
        ("sc" | "scn" | "SC" | "SCN", [c, m, y, k]) if generic => cmyk(*c, *m, *y, *k),
        _ => return None,
    };
    Some([
        colour.r.clamp(0.0, 1.0),
        colour.g.clamp(0.0, 1.0),
        colour.b.clamp(0.0, 1.0),
    ])
}

/// What the interpreter says about one object.
fn view_of<M: PageModel>(model: &M, object: &PageObject, redact: bool) -> ObjectView {
    let kind = object.kind();
    let state = &object.state;
    let coloured = matches!(kind, Kind::Text | Kind::Path);
    let font = (kind == Kind::Text)
        .then(|| {
            state.font.as_deref().map(|name| FontView {
                name: model
                    .font(name)
                    .map_or_else(|| name.to_owned(), |font| font.base_font.clone()),
                size_pt: state.font_size,
            })
        })
        .flatten();
    ObjectView {
        index: object.index,
        kind: KindName::of(kind),
        bbox: None,
        matrix: Some(object.page_matrix().values()),
        fill: coloured
            .then(|| parse_colour(&state.fill_restore()))
            .flatten(),
        stroke: coloured
            .then(|| parse_colour(&state.stroke_restore()))
            .flatten(),
        opacity: Some(model.opacity(object).0),
        font,
        text: object.text().map(|text| shown(&text.text, redact)),
    }
}

/// How big a picture of a page may be: `scale` is reduced until the longest side fits `cap`.
pub fn fit_scale(width: f64, height: f64, scale: f64, cap: usize) -> f64 {
    let longest = width.max(height) * scale;
    let cap = cap as f64;
    if longest.is_finite() && longest > cap {
        scale * cap / longest
    } else {
        scale
    }
}

/// How a picture is drawn and written: the checked `render_*` options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Pixels per point asked for.
    pub scale: f64,
    /// Longest side at most.
    pub cap: usize,
    /// PNG or JPEG.
    pub format: PictureFormat,
    /// JPEG quality, 1 to 100.
    pub quality: u8,
}

impl Look {
    /// A PNG at `scale`, the longest side at most [`MAX_RENDER_PX`].
    pub fn png(scale: f64) -> Self {
        Self {
            scale,
            cap: MAX_RENDER_PX,
            format: PictureFormat::Png,
            quality: DEFAULT_QUALITY,
        }
    }

    /// Check the options of a `render_*` call. `scale` and `dpi` exclude each other.
    pub fn check(
        scale: Option<f64>,
        dpi: Option<f64>,
        max_px: Option<u64>,
        format: Option<PictureFormat>,
        quality: Option<u64>,
        default: f64,
    ) -> Result<Self, ToolError> {
        let invalid = |message: &str, hint: &str| {
            ToolError::new(
                ErrorCode::InvalidArgument,
                message.to_owned(),
                hint.to_owned(),
            )
        };
        let scale = match (scale, dpi) {
            (Some(_), Some(_)) => {
                return Err(invalid("give scale or dpi, not both", "dpi = scale * 72"));
            }
            (None, Some(dpi)) if dpi.is_finite() && dpi > 0.0 && dpi <= MAX_DPI => dpi / 72.0,
            (None, Some(_)) => {
                return Err(invalid("dpi must be above 0 and at most 2400", "try 100"));
            }
            (scale, None) => check_scale(scale, default)?,
        };
        let quality = match quality {
            None => DEFAULT_QUALITY,
            Some(q) => u8::try_from(q)
                .ok()
                .filter(|q| (1..=100).contains(q))
                .ok_or_else(|| invalid("quality must be 1 to 100", "try 85"))?,
        };
        Ok(Self {
            scale,
            cap: pixel_cap(max_px)?,
            format: format.unwrap_or(PictureFormat::Png),
            quality,
        })
    }

    /// Write pixels (rows `stride` bytes apart) in this format.
    pub fn write(
        &self,
        width: usize,
        height: usize,
        stride: usize,
        pixel: Pixel,
        data: &[u8],
        scale: f64,
    ) -> Result<Vec<u8>, ToolError> {
        match self.format {
            PictureFormat::Png => {
                image::encode(width, height, stride, pixel, data).map_err(internal)
            }
            PictureFormat::Jpeg => {
                let size = match pixel {
                    Pixel::Rgb => 3,
                    Pixel::Rgba => 4,
                };
                let mut rgb = Vec::with_capacity(width.saturating_mul(height).saturating_mul(3));
                for y in 0..height {
                    let start = y.saturating_mul(stride);
                    let row = start
                        .checked_add(width.saturating_mul(size))
                        .and_then(|end| data.get(start..end))
                        .ok_or_else(|| internal("pixel data shorter than the picture"))?;
                    for px in row.chunks_exact(size) {
                        let alpha = u16::from(px.get(3).copied().unwrap_or(255));
                        for channel in px.iter().take(3) {
                            // over white: no transparency in a JPEG
                            let mixed = (u16::from(*channel) * alpha + 255 * (255 - alpha)) / 255;
                            rgb.push(u8::try_from(mixed).unwrap_or(255));
                        }
                    }
                }
                let (w, h) = (
                    u32::try_from(width).map_err(|_| internal("picture too wide"))?,
                    u32::try_from(height).map_err(|_| internal("picture too high"))?,
                );
                pdftouch_pdf::encode_jpeg(w, h, &rgb, scale * 72.0, self.quality)
                    .ok_or_else(|| internal("the JPEG could not be written"))
            }
        }
    }
}

fn check_scale(scale: Option<f64>, default: f64) -> Result<f64, ToolError> {
    let scale = scale.unwrap_or(default);
    if scale.is_finite() && scale > 0.0 {
        Ok(scale)
    } else {
        Err(ToolError::new(
            ErrorCode::InvalidArgument,
            "scale must be a number above 0 (pixels per point)",
            "try 1.5",
        ))
    }
}

// ------------------------------------------------------------------ what a page is

fn page_layout(doc: &mut Document<Render>, page: usize) -> PageLayout {
    let (viewer, file) = doc.viewer_and_file();
    viewer.layout(page, file)
}

fn editor_kinds(doc: &mut Document<Render>, page: usize) -> Option<Vec<Kind>> {
    let editor = doc.editor(page).ok()?;
    Some(editor.objects().iter().map(PageObject::kind).collect())
}

/// Whether the objects of a page may be addressed: the first invariant, as a comparison.
fn page_editable(doc: &mut Document<Render>, page: usize) -> bool {
    let layout = page_layout(doc, page);
    layout.error.is_none() && editor_kinds(doc, page).as_deref() == Some(layout.kinds.as_slice())
}

impl Session {
    /// A session with no documents.
    pub fn new(config: Config) -> Self {
        Self {
            config,
            docs: Box::new(OwnedDocs::default()),
            installed_fonts: std::cell::OnceCell::new(),
        }
    }

    /// Put another store in place (live mode lends the window's tabs for one call) and give
    /// back the one that was there.
    pub fn lend_store(&mut self, store: Box<dyn DocStore>) -> Box<dyn DocStore> {
        std::mem::replace(&mut self.docs, store)
    }

    /// Whether the server answers the window (live mode).
    pub fn live(&self) -> bool {
        self.config.live
    }

    /// A document, to be read or changed by the assistant: steps it makes are marked `ai`.
    fn doc_mut(&mut self, id: u64) -> Result<&mut Document<Render>, ToolError> {
        let doc = self.docs.get_mut(id).ok_or_else(|| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("no open document {id}"),
                "call list_documents, or open_document",
            )
        })?;
        doc.set_author(Author::Ai);
        Ok(doc)
    }

    fn add(&mut self, mut document: Document<Render>) -> u64 {
        document.set_author(Author::Ai);
        self.docs.insert(document)
    }

    /// An address checked: the document, the page index inside, and the object index.
    /// Old `page_version` is `stale`, with the current one in the error.
    fn address(
        &mut self,
        address: Address,
    ) -> Result<(&mut Document<Render>, usize, usize), ToolError> {
        let doc = self.doc_mut(address.doc)?;
        let page = page_index(address.page, doc.page_count())?;
        let current = wire_version(doc.page_version(page));
        if address.page_version != current {
            return Err(ToolError::new(
                ErrorCode::Stale,
                format!(
                    "page {} changed (page_version {} is old)",
                    address.page, address.page_version
                ),
                format!(
                    "call list_objects(doc={}, page={})",
                    address.doc, address.page
                ),
            )
            .retryable()
            .at_version(current));
        }
        let index = usize::try_from(address.index).map_err(|_| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("no object {}", address.index),
                "indices come from list_objects",
            )
        })?;
        Ok((doc, page, index))
    }

    // ------------------------------------------------------------------ files

    /// A path from the caller, made canonical and held to the roots.
    fn resolve(&self, raw: &str) -> Result<PathBuf, ToolError> {
        let Some(first) = self.config.roots.first() else {
            return Err(ToolError::new(
                ErrorCode::PathOutsideRoot,
                "this server was started without --root, so it may not open any file",
                "start pdftouch-mcp with --root <folder> (it can be given more than once)",
            ));
        };
        let asked = Path::new(raw);
        let full = if asked.is_absolute() {
            asked.to_path_buf()
        } else {
            first.join(asked)
        };
        let canonical = std::fs::canonicalize(&full).map_err(|error| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("cannot open {raw:?}: {error}"),
                "check the path; relative paths start at the first --root",
            )
        })?;
        if self
            .config
            .roots
            .iter()
            .any(|root| canonical.starts_with(root))
        {
            Ok(canonical)
        } else {
            Err(ToolError::new(
                ErrorCode::PathOutsideRoot,
                format!("{raw:?} is outside the allowed folders"),
                "use a file below one of the --root folders",
            ))
        }
    }

    /// `open_document`.
    pub fn open_document(&mut self, args: OpenArgs) -> Result<ToolOutput, ToolError> {
        let path = self.resolve(&args.path)?;
        if let Some(id) = self
            .docs
            .ids()
            .into_iter()
            .find(|id| self.docs.get(*id).and_then(Document::path) == Some(path.as_path()))
        {
            return self.opened(id);
        }
        let length = std::fs::metadata(&path)
            .map_err(|error| {
                ToolError::new(ErrorCode::NotFound, error.to_string(), "check the path")
            })?
            .len();
        if length > MAX_FILE_BYTES {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!("the file is {length} bytes; the limit is {MAX_FILE_BYTES}"),
                "split the file first",
            ));
        }
        let bytes = std::fs::read(&path).map_err(|error| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("cannot read the file: {error}"),
                "check that it is a file",
            )
        })?;
        let password = args.password.unwrap_or_default();
        let document = Document::open_path_with(
            self.docs.workspace(),
            &path,
            &password,
            Render::of(&bytes, &password),
        )
        .map_err(|error| file_error(&error))?;
        let id = self.add(document);
        self.opened(id)
    }

    fn opened(&mut self, id: u64) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(id)?;
        let mut read_only_pages = Vec::new();
        for page in 0..doc.page_count() {
            if !page_editable(doc, page) {
                read_only_pages.push(page_number(page));
            }
        }
        data(&Opened {
            doc: id,
            pages: doc.page_count(),
            read_only_pages,
        })
    }

    /// `new_document`.
    pub fn new_document(&mut self, args: NewArgs) -> Result<ToolOutput, ToolError> {
        if args.pages == 0 || args.pages > MAX_NEW_PAGES {
            return Err(ToolError::new(
                if args.pages == 0 {
                    ErrorCode::InvalidArgument
                } else {
                    ErrorCode::LimitExceeded
                },
                format!("pages must be from 1 to {MAX_NEW_PAGES}"),
                "make fewer pages",
            ));
        }
        let paper = args.size.size();
        let mut document = Document::new_with(self.docs.workspace(), paper, Render::Blind)
            .map_err(|error| file_error(&error))?;
        let extra = usize::try_from(args.pages.saturating_sub(1)).unwrap_or(0);
        if extra > 0 {
            let (width, height) = paper.size();
            document
                .insert_blank(1, BlankPage::of_size(width, height), extra)
                .map_err(|error| file_error(&error))?;
        }
        let bytes = document.to_bytes().map_err(|error| file_error(&error))?;
        *document.viewer_mut() = Render::of(&bytes, "");
        let id = self.add(document);
        self.opened(id)
    }

    /// `list_documents`.
    pub fn list_documents(&mut self) -> Result<ToolOutput, ToolError> {
        let documents = self
            .docs
            .ids()
            .into_iter()
            .filter_map(|id| Some((id, self.docs.get(id)?)))
            .map(|(id, doc)| DocumentRow {
                doc: id,
                name: doc.name(),
                path: doc.path().map(|path| path.display().to_string()),
                pages: doc.page_count(),
                dirty: doc.dirty(),
            })
            .collect();
        data(&DocumentList { documents })
    }

    /// `document_info`.
    pub fn document_info(&mut self, args: DocArgs) -> Result<ToolOutput, ToolError> {
        let redact = self.config.redact;
        let doc = self.doc_mut(args.doc)?;
        let mut info = InfoFields::default();
        for (field, text) in doc.info() {
            if text.is_empty() {
                continue;
            }
            let slot = match field {
                InfoField::Title => &mut info.title,
                InfoField::Author => &mut info.author,
                InfoField::Subject => &mut info.subject,
                InfoField::Keywords => &mut info.keywords,
                InfoField::Producer => &mut info.producer,
                InfoField::Creator => &mut info.creator,
            };
            *slot = Some(shown(&text, redact));
        }
        let mut page_sizes = Vec::new();
        for page in 0..doc.page_count() {
            let (width, height) = page_layout(doc, page).size;
            page_sizes.push(PageRow {
                page: page_number(page),
                width_mm: width * MM_PER_PT,
                height_mm: height * MM_PER_PT,
                rotation_deg: doc.file().page_rotation(page).unwrap_or(0),
                editable: page_editable(doc, page),
            });
        }
        data(&DocumentDetail {
            doc: args.doc,
            name: doc.name(),
            pages: doc.page_count(),
            epoch: doc.epoch(),
            dirty: doc.dirty(),
            info,
            page_sizes,
        })
    }

    /// `close_document`.
    pub fn close_document(&mut self, args: CloseArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        if doc.dirty() && !args.discard {
            return Err(ToolError::new(
                ErrorCode::Unsaved,
                format!("document {} has unsaved changes", args.doc),
                "save it first, or call close_document with discard: true",
            ));
        }
        self.docs.remove(args.doc);
        Ok(ToolOutput::Empty)
    }

    // ------------------------------------------------------------------ reading pages

    /// `list_form_fields`.
    pub fn list_form_fields(&mut self, args: ListFormFieldsArgs) -> Result<ToolOutput, ToolError> {
        if args.only_empty && args.only_filled {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "only_empty and only_filled exclude each other",
                "give one of them",
            ));
        }
        let doc = self.doc_mut(args.doc)?;
        let on_page = match args.page {
            Some(page) => Some(page_index(page, doc.page_count())?),
            None => None,
        };
        let fields: Vec<FormFieldView> = doc
            .form_fields()
            .into_iter()
            .filter(|field| on_page.is_none_or(|page| field.page == Some(page)))
            .filter(|field| !args.only_empty || field.value.is_empty())
            .filter(|field| !args.only_filled || !field.value.is_empty())
            .filter(|field| {
                args.name_prefix
                    .as_deref()
                    .is_none_or(|prefix| field.name.starts_with(prefix))
            })
            .map(|field| FormFieldView {
                name: field.name,
                kind: match field.kind {
                    FormFieldKind::Text => FormKindName::Text,
                    FormFieldKind::CheckBox => FormKindName::CheckBox,
                    FormFieldKind::RadioButton => FormKindName::RadioButton,
                    FormFieldKind::ComboBox => FormKindName::ComboBox,
                    FormFieldKind::ListBox => FormKindName::ListBox,
                    FormFieldKind::PushButton => FormKindName::PushButton,
                    FormFieldKind::Signature => FormKindName::Signature,
                },
                value: field.value,
                options: field.options,
                read_only: field.read_only,
                max_len: field.max_len,
                multiline: field.multiline,
                multi_select: field.multi_select,
                page: field.page.map(page_number),
                rect: field.rect.map(RectPt::of),
            })
            .collect();
        let (fields, total) = window(fields, args.offset, args.limit);
        data(&FormFieldList { fields, total })
    }

    /// `list_objects`.
    pub fn list_objects(&mut self, args: ListObjectsArgs) -> Result<ToolOutput, ToolError> {
        let redact = self.config.redact;
        let doc = self.doc_mut(args.doc)?;
        let page = page_index(args.page, doc.page_count())?;
        let page_version = wire_version(doc.page_version(page));
        let mut views: Option<Vec<ObjectView>> = doc.editor(page).ok().map(|editor| {
            let model = editor.model();
            editor
                .objects()
                .iter()
                .map(|object| view_of(model, object, redact))
                .collect()
        });
        let layout = page_layout(doc, page);
        let editable = layout.error.is_none()
            && views.as_ref().map(|views| {
                views
                    .iter()
                    .map(|view| view.kind.kind())
                    .collect::<Vec<Kind>>()
            }) == Some(layout.kinds.clone());
        // a page the interpreter cannot read: PDFium's list is all there is
        if views.is_none() && layout.error.is_none() {
            views = Some(
                layout
                    .kinds
                    .iter()
                    .enumerate()
                    .map(|(index, kind)| ObjectView {
                        index,
                        kind: KindName::of(*kind),
                        bbox: None,
                        matrix: None,
                        fill: None,
                        stroke: None,
                        opacity: None,
                        font: None,
                        text: None,
                    })
                    .collect(),
            );
        }
        let mut objects = views.unwrap_or_default();
        if layout.error.is_none() && layout.bounds.len() == objects.len() {
            for (view, bounds) in objects.iter_mut().zip(&layout.bounds) {
                view.bbox = Some(RectPt::of(*bounds));
            }
        }
        if let Some(kinds) = &args.kinds {
            objects.retain(|view| kinds.contains(&view.kind));
        }
        if let Some(rect) = &args.in_rect {
            objects.retain(|view| view.bbox.is_some_and(|bbox| bbox.touches(rect)));
        }
        if let Some(fields) = &args.fields {
            let has = |field| fields.contains(&field);
            for view in &mut objects {
                if !has(ObjectField::Bbox) {
                    view.bbox = None;
                }
                if !has(ObjectField::Matrix) {
                    view.matrix = None;
                }
                if !has(ObjectField::Fill) {
                    view.fill = None;
                }
                if !has(ObjectField::Stroke) {
                    view.stroke = None;
                }
                if !has(ObjectField::Opacity) {
                    view.opacity = None;
                }
                if !has(ObjectField::Font) {
                    view.font = None;
                }
                if !has(ObjectField::Text) {
                    view.text = None;
                }
            }
        }
        let (objects, total) = window(objects, args.offset, args.limit);
        data(&ObjectList {
            page_version,
            editable,
            width_pt: layout.size.0,
            height_pt: layout.size.1,
            objects,
            total,
        })
    }

    /// `get_object`.
    pub fn get_object(&mut self, address: Address) -> Result<ToolOutput, ToolError> {
        let redact = self.config.redact;
        let (doc, page, index) = self.address(address)?;
        let page_version = wire_version(doc.page_version(page));
        let editor = doc.editor(page).map_err(|error| file_error(&error))?;
        let object = editor
            .object(index)
            .map_err(|_| {
                ToolError::new(
                    ErrorCode::NotFound,
                    format!("page {} has no object {index}", address.page),
                    "indices come from list_objects",
                )
            })?
            .clone();
        let model = editor.model();
        let mut base = view_of(model, &object, redact);
        let kind = object.kind();
        let state = &object.state;
        let font_detail = state
            .font
            .as_deref()
            .and_then(|name| model.font(name))
            .filter(|_| kind == Kind::Text)
            .map(|font| FontDetail {
                embedded: font.embedded,
                subset: font.subset,
                composite: font.is_type0,
            });
        let image = image_info(model, &object).map(|info| ImageView {
            width_px: info.width,
            height_px: info.height,
            colorspace: info.colorspace,
            bits_per_component: info.bpc,
            filter: info.filter,
            mask: info.mask,
        });
        let form_size_pt = (kind == Kind::Form)
            .then(|| base_size(model, &object))
            .flatten()
            .map(|(width, height)| [width, height]);
        let kinds: Vec<Kind> = editor.objects().iter().map(PageObject::kind).collect();
        let text = object.text().is_some();
        let path = object.path();
        let detail = ObjectDetail {
            page_version,
            paint: path.map(|path| path.paint.as_str().to_owned()),
            line_width_pt: (kind == Kind::Path).then_some(state.line_width),
            has_clip: path.map(|path| path.has_clip),
            render_mode: text.then_some(state.render_mode),
            char_space_pt: text.then_some(state.char_space),
            word_space_pt: text.then_some(state.word_space),
            hscale_percent: text.then_some(state.hscale),
            rise_pt: text.then_some(state.rise),
            font_detail,
            image,
            form_size_pt,
            clips: state.clips.len(),
            base: ObjectView {
                bbox: None,
                ..base.clone()
            },
        };
        let layout = page_layout(doc, page);
        if layout.error.is_none() && layout.kinds == kinds {
            base.bbox = layout.bounds.get(index).copied().map(RectPt::of);
        }
        data(&ObjectDetail { base, ..detail })
    }

    /// `find_text`.
    pub fn find_text(&mut self, args: FindArgs) -> Result<ToolOutput, ToolError> {
        if args.query.is_empty() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "query is empty",
                "give the text to look for",
            ));
        }
        let pattern = FindPattern::new(
            &args.query,
            FindOptions {
                regex: args.regex,
                match_case: args.case,
                whole_word: args.whole_word,
            },
        )
        .map_err(|error| {
            ToolError::new(
                ErrorCode::InvalidArgument,
                format!("the query is not a valid regular expression: {error}"),
                "fix the expression, or leave regex out to search for the text itself",
            )
        })?;
        let doc = self.doc_mut(args.doc)?;
        let count = doc.page_count();
        let pages: BTreeSet<usize> = match &args.pages {
            Some(list) => list
                .iter()
                .map(|page| page_index(*page, count))
                .collect::<Result<_, _>>()?,
            None => (0..count).collect(),
        };
        let viewer = doc.viewer_mut().pdfium().ok_or_else(unavailable)?;
        let mut hits = Vec::new();
        let mut truncated = false;
        'pages: for page in pages {
            for rects in viewer.find_pattern(page, &pattern) {
                if hits.len() >= MAX_HITS_TOTAL {
                    truncated = true;
                    break 'pages;
                }
                hits.push(Hit {
                    page: page_number(page),
                    rects: rects.into_iter().map(RectPt::of).collect(),
                });
            }
        }
        let (hits, total) = window(hits, args.offset, args.limit);
        data(&Hits {
            hits,
            total,
            truncated,
        })
    }

    /// `render_page`.
    pub fn render_page(&mut self, args: RenderPageArgs) -> Result<ToolOutput, ToolError> {
        let look = Look::check(
            args.scale,
            args.dpi,
            args.max_px,
            args.format,
            args.quality,
            DEFAULT_PAGE_SCALE,
        )?;
        let doc = self.doc_mut(args.doc)?;
        let page = page_index(args.page, doc.page_count())?;
        let (png, meta) = render_png(doc, page, &look, args.clip)?;
        picture(png, &meta)
    }

    /// The checks of `render_pages`, done before its job starts: the document, the pages
    /// (indices inside, in the order asked), the scale and the renderer.
    pub(crate) fn check_render_pages(
        &mut self,
        doc_id: u64,
        pages: &[u64],
        look: Look,
    ) -> Result<(Vec<usize>, Look), ToolError> {
        let doc = self.doc_mut(doc_id)?;
        if pages.is_empty() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "pages is empty",
                "give at least one page",
            ));
        }
        let count = doc.page_count();
        let pages = pages
            .iter()
            .map(|page| page_index(*page, count))
            .collect::<Result<Vec<usize>, _>>()?;
        if doc.viewer_mut().pdfium().is_none() {
            return Err(unavailable());
        }
        Ok((pages, look))
    }

    /// One page of `render_pages`: the PNG and what it shows.
    pub(crate) fn render_one(
        &mut self,
        doc_id: u64,
        page: usize,
        look: &Look,
    ) -> Result<(Vec<u8>, Value), ToolError> {
        let doc = self.doc_mut(doc_id)?;
        if page >= doc.page_count() {
            return Err(ToolError::new(
                ErrorCode::NotFound,
                format!("page {} is gone", page_number(page)),
                "the document changed; ask again",
            ));
        }
        let (png, mut meta) = render_png(doc, page, look, None)?;
        meta.region = None;
        let mut value = serde_json::to_value(&meta).map_err(|error| internal(error.to_string()))?;
        if let Some(fields) = value.as_object_mut() {
            fields.insert("page".to_owned(), Value::from(page_number(page)));
        }
        Ok((png, value))
    }

    /// `render_object`: the object alone on a see-through ground, cut to its box.
    pub fn render_object(&mut self, args: RenderObjectArgs) -> Result<ToolOutput, ToolError> {
        self.render_object_within(args, None)
    }

    /// [`Self::render_object`], cut further to `clip` (a page-space box) where that cuts the
    /// object. A `clip` that leaves nothing of the object is not looked at.
    fn render_object_within(
        &mut self,
        args: RenderObjectArgs,
        clip: Option<[f64; 4]>,
    ) -> Result<ToolOutput, ToolError> {
        let look = Look::check(
            args.scale,
            args.dpi,
            args.max_px,
            args.format,
            args.quality,
            DEFAULT_OBJECT_SCALE,
        )?;
        let (doc, page, index) = self.address(args.address())?;
        let page_version = wire_version(doc.page_version(page));
        if !page_editable(doc, page) {
            return Err(ToolError::new(
                ErrorCode::ReadOnlyPage,
                format!(
                    "page {} is read-only: its objects cannot be addressed",
                    args.page
                ),
                "render_page still shows the page",
            ));
        }
        let (viewer, file) = doc.viewer_and_file();
        let viewer = viewer.pdfium().ok_or_else(unavailable)?;
        let layout = viewer.layout(page, file).clone();
        let bounds = layout.bounds.get(index).copied().ok_or_else(|| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("page {} has no object {index}", args.page),
                "indices come from list_objects",
            )
        })?;
        let scale = fit_scale(layout.size.0, layout.size.1, look.scale, MAX_RENDER_PX);
        let pixels = viewer
            .render_objects(page, &[index], scale, file)
            .ok_or_else(|| {
                ToolError::new(
                    ErrorCode::PdfError,
                    "PDFium could not draw this object",
                    "render_page shows the whole page",
                )
            })?;
        // the box of the object on the device, at this scale, a little wider than the object
        let device = |area: [f64; 4]| {
            let corners = [
                (area[0], area[1]),
                (area[2], area[1]),
                (area[0], area[3]),
                (area[2], area[3]),
            ]
            .map(|(x, y)| layout.to_device.apply(x, y));
            let xs = corners.map(|p| p.0 * scale);
            let ys = corners.map(|p| p.1 * scale);
            [
                xs.into_iter().fold(f64::INFINITY, f64::min),
                ys.into_iter().fold(f64::INFINITY, f64::min),
                xs.into_iter().fold(f64::NEG_INFINITY, f64::max),
                ys.into_iter().fold(f64::NEG_INFINITY, f64::max),
            ]
        };
        // what of the box shows, when the clip cuts into it (by more than half a point)
        let shown = clip.and_then(|clip| {
            let [l, b, r, t] = bounds;
            let part = [
                l.max(clip[0]),
                b.max(clip[1]),
                r.min(clip[2]),
                t.min(clip[3]),
            ];
            let cuts =
                part[0] > l + 0.5 || part[1] > b + 0.5 || part[2] < r - 0.5 || part[3] < t - 0.5;
            (cuts && part[2] > part[0] && part[3] > part[1]).then_some(part)
        });
        let whole = device(bounds);
        let edge = |value: f64, limit: usize| {
            if value.is_finite() {
                (value.round().max(0.0) as usize).min(limit)
            } else {
                0
            }
        };
        let (mut left, mut right) = (
            edge(whole[0] - 2.0, pixels.width),
            edge(whole[2] + 2.0, pixels.width),
        );
        let (mut top, mut bottom) = (
            edge(whole[1] - 2.0, pixels.height),
            edge(whole[3] + 2.0, pixels.height),
        );
        if let Some(part) = shown.map(device) {
            // whole pixels around the part, but for the error of the arithmetic
            left = left.max(edge((part[0] + 1e-3).floor(), pixels.width));
            right = right.min(edge((part[2] - 1e-3).ceil(), pixels.width));
            top = top.max(edge((part[1] + 1e-3).floor(), pixels.height));
            bottom = bottom.min(edge((part[3] - 1e-3).ceil(), pixels.height));
        }
        if right <= left || bottom <= top {
            (left, right, top, bottom) = (0, pixels.width, 0, pixels.height);
        }
        let (width, height) = (right - left, bottom - top);
        let mut cut = Vec::with_capacity(width.saturating_mul(height).saturating_mul(4));
        for y in top..bottom {
            let start = y
                .checked_mul(pixels.width)
                .and_then(|row| row.checked_add(left))
                .and_then(|pixel| pixel.checked_mul(4))
                .ok_or_else(|| internal("picture too large"))?;
            let row = pixels
                .rgba
                .get(start..start + width * 4)
                .ok_or_else(|| internal("pixel data shorter than the picture"))?;
            cut.extend_from_slice(row);
        }
        let (width, height, cut) = shrink(width, height, &cut, look.cap);
        let png = look.write(width, height, width * 4, Pixel::Rgba, &cut, scale)?;
        picture(
            png,
            &PictureMeta {
                width_px: width,
                height_px: height,
                scale,
                page_version,
                region: Some(RectPt::of(shown.unwrap_or(bounds))),
            },
        )
    }
}

/// `offset`/`limit` of a list tool: the items asked for and how many there were.
fn window<T>(items: Vec<T>, offset: Option<u64>, limit: Option<u64>) -> (Vec<T>, usize) {
    let total = items.len();
    let skip = offset.map_or(0, |o| usize::try_from(o).unwrap_or(usize::MAX));
    let take = limit.map_or(usize::MAX, |l| usize::try_from(l).unwrap_or(usize::MAX));
    (items.into_iter().skip(skip).take(take).collect(), total)
}

/// A page (or the `clip` part of it) as a picture, with what the picture says about itself.
pub(crate) fn render_png(
    doc: &mut Document<Render>,
    page: usize,
    look: &Look,
    clip: Option<ClipPt>,
) -> Result<(Vec<u8>, PictureMeta), ToolError> {
    let page_version = wire_version(doc.page_version(page));
    let (viewer, file) = doc.viewer_and_file();
    let viewer = viewer.pdfium().ok_or_else(unavailable)?;
    let (width, height) = viewer.page_size(page, file);
    let Some(clip) = clip else {
        let scale = fit_scale(width, height, look.scale, look.cap);
        let bitmap = viewer.render(page, scale, true, file);
        let png = look.write(
            bitmap.width,
            bitmap.height,
            bitmap.stride,
            Pixel::Rgb,
            &bitmap.data,
            scale,
        )?;
        let meta = PictureMeta {
            width_px: bitmap.width,
            height_px: bitmap.height,
            scale,
            page_version,
            region: None,
        };
        return Ok((png, meta));
    };
    let values = [clip.x_pt, clip.y_pt, clip.width_pt, clip.height_pt];
    if !(values.iter().all(|v| v.is_finite() && v.abs() <= 1e6)
        && clip.width_pt > 0.0
        && clip.height_pt > 0.0)
    {
        return Err(ToolError::new(
            ErrorCode::InvalidArgument,
            "clip needs a width and a height above 0",
            "clip is {x_pt, y_pt, width_pt, height_pt} in page space",
        ));
    }
    let to_device = viewer.layout(page, file).to_device;
    // the clip on the device at scale 1, then the scale: the clip fits the cap, the whole
    // page the render limit
    let corners = [
        (clip.x_pt, clip.y_pt),
        (clip.x_pt + clip.width_pt, clip.y_pt),
        (clip.x_pt, clip.y_pt + clip.height_pt),
        (clip.x_pt + clip.width_pt, clip.y_pt + clip.height_pt),
    ]
    .map(|(x, y)| to_device.apply(x, y));
    let fold = |pick: fn(&(f64, f64)) -> f64, low: bool| {
        corners.iter().map(pick).fold(
            if low {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            },
            if low { f64::min } else { f64::max },
        )
    };
    let (x0, x1, y0, y1) = (
        fold(|p| p.0, true),
        fold(|p| p.0, false),
        fold(|p| p.1, true),
        fold(|p| p.1, false),
    );
    let scale = fit_scale(x1 - x0, y1 - y0, look.scale, look.cap).min(fit_scale(
        width,
        height,
        look.scale,
        MAX_RENDER_PX,
    ));
    let bitmap = viewer.render(page, scale, true, file);
    let edge = |value: f64, limit: usize| {
        if value.is_finite() {
            ((value * scale).round().max(0.0) as usize).min(limit)
        } else {
            0
        }
    };
    let (left, right) = (edge(x0, bitmap.width), edge(x1, bitmap.width));
    let (top, bottom) = (edge(y0, bitmap.height), edge(y1, bitmap.height));
    if right <= left || bottom <= top {
        return Err(ToolError::new(
            ErrorCode::InvalidArgument,
            "clip is outside the page",
            "page_info gives the page size",
        ));
    }
    let start = top
        .checked_mul(bitmap.stride)
        .and_then(|row| row.checked_add(left * 3))
        .ok_or_else(|| internal("picture too large"))?;
    let rest = bitmap
        .data
        .get(start..)
        .ok_or_else(|| internal("pixel data shorter than the picture"))?;
    let (w, h) = (right - left, bottom - top);
    let png = look.write(w, h, bitmap.stride, Pixel::Rgb, rest, scale)?;
    let meta = PictureMeta {
        width_px: w,
        height_px: h,
        scale,
        page_version,
        region: Some(RectPt {
            left_pt: clip.x_pt,
            bottom_pt: clip.y_pt,
            right_pt: clip.x_pt + clip.width_pt,
            top_pt: clip.y_pt + clip.height_pt,
        }),
    };
    Ok((png, meta))
}

/// RGBA pixels, made smaller (nearest pixel) until the longest side is at most `cap`.
fn shrink(width: usize, height: usize, rgba: &[u8], cap: usize) -> (usize, usize, Vec<u8>) {
    let longest = width.max(height);
    if longest <= cap || cap == 0 {
        return (width, height, rgba.to_vec());
    }
    let (w, h) = (
        (width * cap / longest).max(1),
        (height * cap / longest).max(1),
    );
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let at = ((y * height / h) * width + x * width / w) * 4;
            out.extend_from_slice(rgba.get(at..at + 4).unwrap_or(&[0, 0, 0, 0]));
        }
    }
    (w, h, out)
}

fn pixel_cap(max_px: Option<u64>) -> Result<usize, ToolError> {
    match max_px {
        None => Ok(MAX_RENDER_PX),
        Some(0) => Err(ToolError::new(
            ErrorCode::InvalidArgument,
            "max_px must be at least 1",
            "omit it for the default (4096)",
        )),
        Some(px) => Ok(usize::try_from(px).map_or(MAX_RENDER_PX, |px| px.min(MAX_RENDER_PX))),
    }
}

fn picture(png: Vec<u8>, meta: &PictureMeta) -> Result<ToolOutput, ToolError> {
    let meta: Value = serde_json::to_value(meta).map_err(|error| internal(error.to_string()))?;
    Ok(ToolOutput::Image { png, meta })
}
