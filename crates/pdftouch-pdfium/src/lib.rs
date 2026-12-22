//! The rendering half of the document layer: PDFium behind [`pdftouch_doc::Viewer`].
//!
//! Stage B0/3 left rendering behind a trait with two methods, because the document layer
//! only needs to say *what* changed. This crate answers them with PDFium, exactly as the
//! Python original's `document.py` does:
//!
//! * **An edit of one page** is shown from that page alone in a one-page document, the
//!   *overlay* ([`pdftouch_pdf::PdfFile::single_page`]). The other pages keep the bitmaps
//!   they already have — the fourth invariant, in practice.
//! * **Anything else** reloads the whole file, and every overlay is dropped.
//!
//! Overlays are capped at [`MAX_OVERLAYS`]; past that the whole file is reloaded instead,
//! so a long editing session does not end up holding a hundred small documents.
//!
//! What this crate does **not** decide is whether a page may be edited. That is the first
//! invariant, and it is a comparison: [`PdfiumViewer::editable`] holds a page's objects to
//! be selectable only while the interpreter's kinds and PDFium's kinds are the same list,
//! in the same order. When they are not, the page is shown read-only.

use std::collections::BTreeMap;
use std::path::PathBuf;

mod search;

pub use pdfium_render::prelude::Pdfium;
pub use search::{FindOptions, FindPattern};

use pdfium_render::prelude::{
    PdfBitmapFormat, PdfColor, PdfDocument, PdfPageContentRegenerationStrategy,
    PdfPageObjectCommon, PdfPageObjectType, PdfPageObjectsCommon, PdfPoints, PdfRenderConfig,
    PdfSearchDirection, PdfSearchOptions, PdfiumError,
};

use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;
use pdftouch_doc::Viewer;
use pdftouch_pdf::{FileError, PdfFile};

/// Beyond this many separately loaded pages, the whole file is reloaded instead.
///
/// The Python original's `MAX_OVERLAYS`.
pub const MAX_OVERLAYS: usize = 40;

/// A text search gives at most this many hits on one page.
pub const MAX_HITS: usize = 500;

/// The device the page geometry is sampled on, in multiples of the page size.
///
/// PDFium answers "where does this point land" in whole pixels, so the question is asked
/// of a device this many times larger and the answer divided back down. The Python
/// original samples the same way, with the same factor.
const SAMPLE: f64 = 100.0;

/// The distance between the two sampled points, in points.
const SAMPLE_SPAN: f64 = 1000.0;

/// What a page looks like, as far as drawing and selecting go.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLayout {
    /// The displayed size in points, rotation applied.
    pub size: (f64, f64),
    /// Page space to device space, the map PDFium draws with.
    pub to_device: Matrix,
    /// The kinds of the visible objects, in PDFium order.
    pub kinds: Vec<Kind>,
    /// Each visible object's bounding box, `[left, bottom, right, top]` in page points.
    pub bounds: Vec<[f64; 4]>,
    /// Why the page could not be read, when it could not: it is shown blank and read-only.
    pub error: Option<String>,
}

/// A rendered page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    /// The pixels, three bytes each in the order red, green, blue (pdfium-render turns
    /// PDFium's BGR around; Python's pypdfium2 buffer stays BGR), `stride` bytes per row.
    pub data: Vec<u8>,
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Bytes per row.
    pub stride: usize,
}

/// Pixels with transparency, `width * height * 4` bytes, red first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Red, green, blue and alpha of every pixel, rows top to bottom.
    pub rgba: Vec<u8>,
}

/// What can go wrong on the way to a renderer.
#[derive(Debug)]
pub enum RenderError {
    /// `pdfium.dll` could not be found or loaded.
    Library(PdfiumError),
    /// The object model could not hand over the file.
    File(FileError),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Library(error) => write!(f, "pdfium could not be loaded: {error}"),
            Self::File(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<FileError> for RenderError {
    fn from(error: FileError) -> Self {
        Self::File(error)
    }
}

/// Load `pdfium.dll` from beside the program, from `vendor/`, or from the system.
///
/// The library is loaded once per process: PDFium keeps global state, and binding it twice
/// is an error. Hold the returned value for as long as anything is rendered from it.
pub fn load_library() -> Result<Pdfium, RenderError> {
    let mut tried = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
    {
        // beside the program, and in a `vendor/` of it or of a folder above it: a program
        // built in `target/release/` finds the repository's `vendor/`, and so do the tests
        // in `target/debug/build/<crate>/<hash>/out/`
        tried.push(folder.to_path_buf());
        for above in folder.ancestors().take(7) {
            tried.push(above.join("vendor"));
        }
    }
    tried.push(PathBuf::from("vendor"));
    for folder in &tried {
        let path = Pdfium::pdfium_platform_library_name_at_path(folder);
        if let Ok(bindings) = Pdfium::bind_to_library(&path) {
            return Ok(Pdfium::new(bindings));
        }
    }
    Pdfium::bind_to_system_library()
        .map(Pdfium::new)
        .map_err(RenderError::Library)
}

/// How many characters of one page [`PdfiumViewer::page_chars`] reads.
pub const MAX_CHARS: usize = 200_000;

/// One character of a page's text, as text selection reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageChar {
    /// The character.
    pub ch: char,
    /// Its box `[left, bottom, right, top]` in page points; `None` for made-up spaces.
    pub rect: Option<[f64; 4]>,
}

/// A renderer for one open document.
pub struct PdfiumViewer<'a> {
    pdfium: &'a Pdfium,
    password: String,
    /// The whole file as PDFium sees it, or `None` when PDFium would not open it.
    document: Option<PdfDocument<'a>>,
    /// Pages that were loaded on their own after an edit: page index to one-page document.
    overlays: BTreeMap<usize, PdfDocument<'a>>,
    /// The file as it goes on paper, made when it is first printed: `Some(None)` when it has no
    /// list to change. Dropped with every change of the file.
    paper: Option<Option<PdfDocument<'a>>>,
    /// What each page looks like; dropped for a page when that page changes.
    layouts: BTreeMap<usize, PageLayout>,
}

impl<'a> PdfiumViewer<'a> {
    /// Start showing a file from its bytes.
    ///
    /// A file PDFium refuses is not an error here: every page is then shown blank and
    /// read-only, which is what the Python original does.
    pub fn open(pdfium: &'a Pdfium, data: &[u8], password: &str) -> Self {
        let mut viewer = Self {
            pdfium,
            password: password.to_owned(),
            document: None,
            overlays: BTreeMap::new(),
            paper: None,
            layouts: BTreeMap::new(),
        };
        viewer.document = viewer.load(data.to_vec());
        viewer
    }

    /// How many pages are being shown on their own right now.
    pub fn overlay_count(&self) -> usize {
        self.overlays.len()
    }

    /// Whether this page is being shown from its own one-page document.
    pub fn is_overlaid(&self, page: usize) -> bool {
        self.overlays.contains_key(&page)
    }

    /// Whether PDFium opened the file at all.
    pub fn opened(&self) -> bool {
        self.document.is_some()
    }

    /// What the page looks like, read once and then remembered.
    ///
    /// `file` is asked only for what PDFium cannot answer: the page dictionary a blank,
    /// read-only page is sized from.
    pub fn layout(&mut self, page: usize, file: &PdfFile) -> &PageLayout {
        match self.layouts.entry(page) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let layout = Self::read_layout(self.document.as_ref(), &self.overlays, page)
                    .unwrap_or_else(|error| {
                        let mut fallback = fallback_layout(file, page);
                        fallback.error = Some(error);
                        fallback
                    });
                entry.insert(layout)
            }
        }
    }

    /// The displayed size of a page in points, rotation applied.
    pub fn page_size(&mut self, page: usize, file: &PdfFile) -> (f64, f64) {
        self.layout(page, file).size
    }

    /// Whether a page's objects may be selected: the first invariant, as a comparison.
    ///
    /// `kinds` is what the interpreter found, in its order. Selection is only safe while
    /// that is the same list PDFium reports, because the interface addresses an object by
    /// its index in both.
    pub fn editable(&mut self, page: usize, kinds: &[Kind], file: &PdfFile) -> bool {
        let layout = self.layout(page, file);
        layout.error.is_none() && layout.kinds == kinds
    }

    /// Render a page at `scale` pixels per point.
    ///
    /// `annotations` draws annotations and form fields; printing "document only" leaves
    /// them out. A page PDFium cannot draw comes back white, at the size the layout says,
    /// so the interface has something to show either way.
    pub fn render(&mut self, page: usize, scale: f64, annotations: bool, file: &PdfFile) -> Bitmap {
        let drawn = Self::render_page(self.pdfium_page(page), scale, annotations);
        self.or_white(drawn, page, scale, file)
    }

    /// The same for paper: a list's arrow button, which PDFium adds, stays out.
    pub fn render_for_paper(
        &mut self,
        page: usize,
        scale: f64,
        annotations: bool,
        file: &PdfFile,
    ) -> Bitmap {
        if !annotations {
            return self.render(page, scale, false, file);
        }
        if self.paper.is_none() {
            self.paper = Some(file.paper_bytes().and_then(|data| self.load(data)));
        }
        let Some(Some(paper)) = &self.paper else {
            return self.render(page, scale, true, file);
        };
        let drawn = Self::render_page(
            pdfium_page(Some(paper), &BTreeMap::new(), page),
            scale,
            true,
        );
        self.or_white(drawn, page, scale, file)
    }

    /// The picture, or a white one of the page's size when there is none.
    fn or_white(
        &mut self,
        drawn: Option<Bitmap>,
        page: usize,
        scale: f64,
        file: &PdfFile,
    ) -> Bitmap {
        let (width, height) = self.page_size(page, file);
        let pixels = |points: f64| ((points * scale).round() as usize).max(1);
        let (target_width, target_height) = (pixels(width), pixels(height));
        drawn.unwrap_or_else(|| Bitmap {
            data: vec![255; target_width * 3 * target_height],
            width: target_width,
            height: target_height,
            stride: target_width * 3,
        })
    }

    /// Search one page for `query`, ignoring letter case.
    ///
    /// Each hit is the boxes of the line pieces it covers, `[left, bottom, right, top]` in
    /// page points, so a hit that wraps onto a second line stays two thin boxes. A page
    /// PDFium cannot read, an empty query and a page without text give no hits; at most
    /// [`MAX_HITS`] are returned.
    pub fn find(&self, page: usize, query: &str) -> Vec<Vec<[f64; 4]>> {
        let Some(loaded) = self.pdfium_page(page) else {
            return Vec::new();
        };
        let Ok(text) = loaded.text() else {
            return Vec::new();
        };
        let Ok(search) = text.search(query, &PdfSearchOptions::new()) else {
            return Vec::new();
        };
        search
            .iter(PdfSearchDirection::SearchForward)
            .take(MAX_HITS)
            .map(|segments| {
                segments
                    .iter()
                    .map(|segment| {
                        let bounds = segment.bounds();
                        [
                            f64::from(bounds.left().value),
                            f64::from(bounds.bottom().value),
                            f64::from(bounds.right().value),
                            f64::from(bounds.top().value),
                        ]
                    })
                    .collect()
            })
            .collect()
    }

    /// Search one page for a pattern, with the same hit shape as [`Self::find`].
    ///
    /// The page text is read character by character and the pattern is matched against it,
    /// so a match may run over a line end. Empty matches are skipped; at most [`MAX_HITS`]
    /// are returned.
    pub fn find_pattern(&self, page: usize, pattern: &FindPattern) -> Vec<Vec<[f64; 4]>> {
        let Some(loaded) = self.pdfium_page(page) else {
            return Vec::new();
        };
        let Ok(text) = loaded.text() else {
            return Vec::new();
        };
        // the page text as one string, and for every char of it the box PDFium gives it
        let mut flat = String::new();
        let mut starts = Vec::new(); // byte offset in `flat` of each char
        let mut boxes: Vec<Option<[f64; 4]>> = Vec::new();
        for char in text.chars().iter() {
            let c = char.unicode_char().unwrap_or(' ');
            starts.push(flat.len());
            flat.push(c);
            boxes.push(if c.is_whitespace() {
                None
            } else {
                char.tight_bounds().ok().map(|b| {
                    [
                        f64::from(b.left().value),
                        f64::from(b.bottom().value),
                        f64::from(b.right().value),
                        f64::from(b.top().value),
                    ]
                })
            });
        }
        let mut hits = Vec::new();
        for found in pattern.matches(&flat, MAX_HITS) {
            let first = starts.partition_point(|&at| at < found.start);
            let last = starts.partition_point(|&at| at < found.end);
            let mut segments: Vec<[f64; 4]> = Vec::new();
            for rect in boxes.get(first..last).unwrap_or_default().iter().flatten() {
                match segments.last_mut() {
                    // the same line: the boxes overlap vertically
                    Some(open) if rect[1] < open[3] && rect[3] > open[1] => {
                        open[0] = open[0].min(rect[0]);
                        open[1] = open[1].min(rect[1]);
                        open[2] = open[2].max(rect[2]);
                        open[3] = open[3].max(rect[3]);
                    }
                    _ => segments.push(*rect),
                }
            }
            if !segments.is_empty() {
                hits.push(segments);
            }
        }
        hits
    }

    /// Every character of a page's text in reading order, with its box `[left, bottom, right,
    /// top]` in page points (`None` for spaces and line ends PDFium makes up). At most
    /// [`MAX_CHARS`] are read; a page PDFium cannot read has none.
    pub fn page_chars(&self, page: usize) -> Vec<PageChar> {
        let Some(loaded) = self.pdfium_page(page) else {
            return Vec::new();
        };
        let Ok(text) = loaded.text() else {
            return Vec::new();
        };
        text.chars()
            .iter()
            .take(MAX_CHARS)
            .map(|char| {
                let c = char.unicode_char().unwrap_or(' ');
                let rect = if c.is_whitespace() {
                    None
                } else {
                    char.loose_bounds()
                        .or_else(|_| char.tight_bounds())
                        .ok()
                        .map(|b| {
                            [
                                f64::from(b.left().value),
                                f64::from(b.bottom().value),
                                f64::from(b.right().value),
                                f64::from(b.top().value),
                            ]
                        })
                        .filter(|r| r.iter().all(|v| v.is_finite()))
                };
                PageChar { ch: c, rect }
            })
            .collect()
    }

    /// The pixels of an image object as they are stored (no transform, mask or filter), or
    /// `None` when the object is not an image or PDFium cannot decode it.
    pub fn object_pixels(&self, page: usize, index: usize) -> Option<Pixels> {
        let loaded = self.pdfium_page(page)?;
        let objects = loaded.objects();
        let object = objects.iter().nth(index)?;
        let bitmap = object.as_image_object()?.get_raw_bitmap().ok()?;
        let width = usize::try_from(bitmap.width()).ok()?;
        let height = usize::try_from(bitmap.height()).ok()?;
        let rgba = bitmap.as_rgba_bytes();
        (width > 0 && height > 0 && rgba.len() == width.checked_mul(height)?.checked_mul(4)?)
            .then_some(Pixels {
                width,
                height,
                rgba,
            })
    }

    /// The matrix of an image object, `[a, b, c, d, e, f]`: where the unit square of its
    /// picture lies on the page (the picture's top row is at `y = 1`). `None` when the object
    /// is not an image or the numbers are not finite.
    pub fn object_matrix(&self, page: usize, index: usize) -> Option<[f64; 6]> {
        let loaded = self.pdfium_page(page)?;
        let objects = loaded.objects();
        let object = objects.iter().nth(index)?;
        object.as_image_object()?;
        let m = object.matrix().ok()?;
        let all = [m.a(), m.b(), m.c(), m.d(), m.e(), m.f()].map(f64::from);
        all.iter().all(|v| v.is_finite()).then_some(all)
    }

    /// The page drawn with only the objects `keep` on a see-through ground, at `scale`
    /// pixels per point: what the objects look like by themselves, for the ghost of a drag.
    /// Drawn from a copy, so the page shown is untouched. `None` when PDFium cannot draw it.
    pub fn render_objects(
        &self,
        page: usize,
        keep: &[usize],
        scale: f64,
        file: &PdfFile,
    ) -> Option<Pixels> {
        let (data, at) = match file.single_page(page).ok().flatten() {
            Some(data) => (data, 0),
            None => (file.bytes().ok()?, i32::try_from(page).ok()?),
        };
        let copy = self.load(data)?;
        let mut loaded = copy.pages().get(at).ok()?;
        loaded.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
        let count = loaded.objects().len();
        // from the end, so that the indices still to look at stay where they were
        for index in (0..count).rev() {
            if !keep.contains(&index) {
                loaded.objects_mut().remove_object_at_index(index).ok()?;
            }
        }
        let config = PdfRenderConfig::new()
            .scale_page_by_factor(scale as f32)
            .set_format(PdfBitmapFormat::BGRA)
            .set_clear_color(PdfColor::new(0, 0, 0, 0))
            .render_annotations(false)
            .render_form_data(false);
        let bitmap = loaded.render_with_config(&config).ok()?;
        let width = usize::try_from(bitmap.width()).ok()?;
        let height = usize::try_from(bitmap.height()).ok()?;
        let rgba = bitmap.as_rgba_bytes();
        (width > 0 && height > 0 && rgba.len() == width.checked_mul(height)?.checked_mul(4)?)
            .then_some(Pixels {
                width,
                height,
                rgba,
            })
    }

    /// Load bytes as a document, or `None` when PDFium refuses them.
    fn load(&self, data: Vec<u8>) -> Option<PdfDocument<'a>> {
        let password = (!self.password.is_empty()).then_some(self.password.as_str());
        self.pdfium.load_pdf_from_byte_vec(data, password).ok()
    }

    /// The page as PDFium holds it right now: its overlay, or the page of the whole file.
    fn pdfium_page(&self, page: usize) -> Option<pdfium_render::prelude::PdfPage<'_>> {
        pdfium_page(self.document.as_ref(), &self.overlays, page)
    }

    /// Read a page's size, geometry and objects, or say why it could not be read.
    fn read_layout(
        document: Option<&PdfDocument<'a>>,
        overlays: &BTreeMap<usize, PdfDocument<'a>>,
        page: usize,
    ) -> Result<PageLayout, String> {
        let loaded = pdfium_page(document, overlays, page)
            .ok_or_else(|| String::from("the page could not be loaded"))?;
        let width = f64::from(loaded.width().value);
        let height = f64::from(loaded.height().value);
        let objects = loaded.objects();
        let mut kinds = Vec::with_capacity(objects.len());
        let mut bounds = Vec::with_capacity(objects.len());
        for object in objects.iter() {
            kinds.push(kind_of(object.object_type()));
            let box_of = object
                .bounds()
                .map(|quad| {
                    [
                        f64::from(quad.left().value),
                        f64::from(quad.bottom().value),
                        f64::from(quad.right().value),
                        f64::from(quad.top().value),
                    ]
                })
                .unwrap_or([0.0, 0.0, 0.0, 0.0]);
            bounds.push(box_of);
        }
        Ok(PageLayout {
            size: (width, height),
            to_device: device_matrix(&loaded, width, height),
            kinds,
            bounds,
            error: None,
        })
    }

    /// Render through PDFium, or `None` when it cannot draw the page.
    fn render_page(
        page: Option<pdfium_render::prelude::PdfPage<'_>>,
        scale: f64,
        annotations: bool,
    ) -> Option<Bitmap> {
        let loaded = page?;
        let config = PdfRenderConfig::new()
            .scale_page_by_factor(scale as f32)
            .set_format(PdfBitmapFormat::BGR)
            .render_annotations(annotations)
            .render_form_data(annotations);
        let bitmap = loaded.render_with_config(&config).ok()?;
        let width = usize::try_from(bitmap.width()).ok()?;
        let height = usize::try_from(bitmap.height()).ok()?;
        let data = bitmap.as_raw_bytes();
        let stride = data.len().checked_div(height).unwrap_or(0);
        Some(Bitmap {
            data,
            width,
            height,
            stride,
        })
    }

    /// Reload everything from the file and drop every overlay.
    fn reload_all(&mut self, file: &PdfFile) {
        self.overlays.clear();
        self.paper = None;
        self.layouts.clear();
        self.document = match file.bytes() {
            Ok(data) => self.load(data),
            Err(_) => None,
        };
    }
}

impl Viewer for PdfiumViewer<'_> {
    fn page_changed(&mut self, page: usize, file: &PdfFile) -> bool {
        self.paper = None;
        let room = self.overlays.contains_key(&page) || self.overlays.len() < MAX_OVERLAYS;
        let overlay = if room {
            file.single_page(page)
                .ok()
                .flatten()
                .and_then(|data| self.load(data))
        } else {
            None
        };
        match overlay {
            Some(overlay) => {
                self.overlays.insert(page, overlay);
                self.layouts.remove(&page);
                true
            }
            None => false,
        }
    }

    fn file_changed(&mut self, file: &PdfFile) {
        self.reload_all(file);
    }
}

/// The kind of a PDFium object, as the core names it.
fn kind_of(object_type: PdfPageObjectType) -> Kind {
    match object_type {
        PdfPageObjectType::Text => Kind::Text,
        PdfPageObjectType::Path => Kind::Path,
        PdfPageObjectType::Image => Kind::Image,
        PdfPageObjectType::Shading => Kind::Shading,
        PdfPageObjectType::XObjectForm => Kind::Form,
        PdfPageObjectType::Unsupported => Kind::Other,
    }
}

/// The affine map PDFium uses while rendering: `/CropBox` offset and `/Rotate` included.
///
/// PDFium is asked where three page points land on a device `SAMPLE` times the page size,
/// which gives the matrix to within a hundredth of a pixel. The Python original asks the
/// same three questions of the same device.
fn pdfium_page<'a, 'b>(
    document: Option<&'b PdfDocument<'a>>,
    overlays: &'b BTreeMap<usize, PdfDocument<'a>>,
    page: usize,
) -> Option<pdfium_render::prelude::PdfPage<'b>> {
    match overlays.get(&page) {
        Some(overlay) => overlay.pages().get(0).ok(),
        None => {
            let index = i32::try_from(page).ok()?;
            document?.pages().get(index).ok()
        }
    }
}

fn device_matrix(page: &pdfium_render::prelude::PdfPage<'_>, width: f64, height: f64) -> Matrix {
    let config = PdfRenderConfig::new().set_target_size(
        (width * SAMPLE).round() as i32,
        (height * SAMPLE).round() as i32,
    );
    let at = |x: f64, y: f64| -> Option<(f64, f64)> {
        let (device_x, device_y) = page
            .points_to_pixels(PdfPoints::new(x as f32), PdfPoints::new(y as f32), &config)
            .ok()?;
        Some((f64::from(device_x) / SAMPLE, f64::from(device_y) / SAMPLE))
    };
    let (Some(origin), Some(along_x), Some(along_y)) =
        (at(0.0, 0.0), at(SAMPLE_SPAN, 0.0), at(0.0, SAMPLE_SPAN))
    else {
        return pdftouch_core::matrix::IDENTITY;
    };
    Matrix {
        a: (along_x.0 - origin.0) / SAMPLE_SPAN,
        b: (along_x.1 - origin.1) / SAMPLE_SPAN,
        c: (along_y.0 - origin.0) / SAMPLE_SPAN,
        d: (along_y.1 - origin.1) / SAMPLE_SPAN,
        e: origin.0,
        f: origin.1,
    }
}

/// Size and orientation from the page dictionary, with no objects: a blank, read-only page.
///
/// This is the Python original's `_fallback_layout`. A page PDFium will not open still has
/// to take up the right amount of room in the interface, and the page dictionary says how
/// much: the crop box, turned by `/Rotate`.
pub fn fallback_layout(file: &PdfFile, page: usize) -> PageLayout {
    let [left, bottom, right, top] = file.page_crop_box(page).unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let width = if (right - left).abs() == 0.0 {
        612.0
    } else {
        (right - left).abs()
    };
    let height = if (top - bottom).abs() == 0.0 {
        792.0
    } else {
        (top - bottom).abs()
    };
    let rotation = file.page_rotation(page).unwrap_or(0).rem_euclid(360);
    let to_device = match rotation {
        90 => Matrix {
            a: 0.0,
            b: 1.0,
            c: 1.0,
            d: 0.0,
            e: -bottom,
            f: -left,
        },
        180 => Matrix {
            a: -1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: right,
            f: -bottom,
        },
        270 => Matrix {
            a: 0.0,
            b: -1.0,
            c: -1.0,
            d: 0.0,
            e: top,
            f: right,
        },
        _ => Matrix {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: -1.0,
            e: -left,
            f: top,
        },
    };
    let size = if rotation == 90 || rotation == 270 {
        (height, width)
    } else {
        (width, height)
    };
    PageLayout {
        size,
        to_device,
        kinds: Vec::new(),
        bounds: Vec::new(),
        error: None,
    }
}
