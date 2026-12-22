//! The editing tools (`docs/MCP.md`, M3): objects, pages, undo and redo.
//!
//! Every tool calls the same core functions the window program's `shell` calls (the Edit Object
//! window, the Text, Line and Rectangle tools, the page dialogs), so the saved result is the
//! program's own. What is copied from the program, because it lives in `pdftouch-ui` (which this
//! crate must not depend on), is only small decisions: the size limits of new text and the way a
//! picture is placed (see `docs/DURUM.md`).

use pdftouch_core::clipboard::transform_out_of_clips;
use pdftouch_core::editor::{EditError, PageEditor, PathStyle, Rgb, TextEdit};
use pdftouch_core::fonts::MissingGlyphs;
use pdftouch_core::insert::{self, Placement, Point, RectStyle, Stroke};
use pdftouch_core::kinds::Kind;
use pdftouch_core::matrix::Matrix;
use pdftouch_core::pagerange::InfoField;
use pdftouch_core::truetype::{self, TrueTypeFont};
use pdftouch_pdf::pages::{BlankPage, PageSetup};
use pdftouch_pdf::{FileError, FormValue, PageSurface, load_image};

/// How many fields one `fill_form` call may name.
const MAX_FORM_VALUES: usize = 500;

use super::*;
use crate::Tool;
use crate::args::{
    AddImageArgs, AddLineArgs, AddRectangleArgs, AddTextArgs, ColourArg, DeleteObjectArgs,
    EditTextArgs, FieldAnswer, FillFormArgs, ImportPagesArgs, InsertPagesArgs, LayoutArgs,
    MoveArgs, MovePageArgs, OcrImageArgs, OpacityArgs, PageArgs, PageSetupArgs, PagesArgs,
    RotateArgs, SetInfoArgs, StyleArgs, TryOut,
};
use crate::out::{Author, Edited, EditedPicture, Epoch, History, HistoryStep, Undone};

/// New text may have a size from the first to the second, in points (the Add Text dialog's range).
const TEXT_SIZES: (f64, f64) = (1.0, 500.0);
/// A text longer than this is refused.
const MAX_TEXT_BYTES: usize = 1_000_000;
/// A font file bigger than this is not read.
const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;
/// A page can be turned, or a matrix moved, by at most this much; beyond it only nonsense lives.
const MAX_TURN_DEG: i64 = 3600;
const MAX_COORD: f64 = 1.0e7;
/// The largest page a page tool may make, in points (the PDF limit of 200 inches).
const MAX_PAGE_PT: f64 = 14_400.0;

// ------------------------------------------------------------------ errors

/// A failed text recognition as a tool error.
fn ocr_error(error: &pdftouch_ocr::OcrError) -> ToolError {
    use pdftouch_ocr::OcrError;
    match error {
        OcrError::BadPicture(_) => ToolError::new(
            ErrorCode::InvalidArgument,
            error.to_string(),
            "give an image object with pixels",
        ),
        OcrError::TooLarge { .. } => ToolError::new(
            ErrorCode::LimitExceeded,
            error.to_string(),
            "the engine takes at most 10000 pixels on a side",
        ),
        OcrError::NoLanguage | OcrError::Unsupported => ToolError::new(
            ErrorCode::Unavailable,
            error.to_string(),
            "install an OCR language in Windows Settings > Time & language",
        ),
        OcrError::Engine(_) => ToolError::new(ErrorCode::Internal, error.to_string(), "try again"),
    }
}

/// A failed edit as a tool error.
pub(super) fn edit_error(error: &EditError) -> ToolError {
    let message = error.to_string();
    match error {
        EditError::NoSuchObject(_) => ToolError::new(
            ErrorCode::NotFound,
            message,
            "indices come from list_objects",
        ),
        EditError::Glyphs(MissingGlyphs { chars, .. }) => ToolError::new(
            ErrorCode::FontMissingGlyph,
            format!("{message} (missing: {chars})"),
            "use only characters the font has; a subset font has only the characters already in the document",
        ),
        EditError::Syntax(_) => ToolError::new(
            ErrorCode::PdfError,
            message,
            "the content of this page is damaged; render_page still shows it",
        ),
        EditError::NotText { .. }
        | EditError::NotPath { .. }
        | EditError::ClippingPath { .. }
        | EditError::ClippingPathMove { .. }
        | EditError::NonPositiveSize(_)
        | EditError::NoText => ToolError::new(
            ErrorCode::InvalidArgument,
            message,
            "see get_object for what this object is; the page is unchanged",
        ),
        _ => ToolError::new(
            ErrorCode::PdfError,
            message,
            "this change cannot be made to this object; the page is unchanged",
        ),
    }
}

fn invalid(message: impl Into<String>, hint: impl Into<String>) -> ToolError {
    ToolError::new(ErrorCode::InvalidArgument, message, hint)
}

/// The most picture bytes `add_image` takes as `data` (after base64; user decision: 8 MB).
pub const MAX_IMAGE_DATA_BYTES: usize = 8 * 1024 * 1024;

/// The bytes of a base64 PNG or JPEG: size and magic bytes checked before any decoding of
/// pixels (the pixel count is checked by `load_image` from the header).
fn picture_from_base64(text: &str) -> Result<Vec<u8>, ToolError> {
    // four letters make three bytes; white space may make the text a little longer
    if text.len() / 4 > MAX_IMAGE_DATA_BYTES / 3 + 1024 * 1024 {
        return Err(too_big_data());
    }
    let bytes = crate::image::base64_decode(text, MAX_IMAGE_DATA_BYTES).ok_or_else(|| {
        if text.len() / 4 * 3 > MAX_IMAGE_DATA_BYTES {
            too_big_data()
        } else {
            invalid(
                "data is not base64",
                "give the file bytes as standard base64",
            )
        }
    })?;
    let png = bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    let jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
    if !(png || jpeg) {
        return Err(invalid(
            "data is not a PNG or JPEG picture",
            "give the bytes of a PNG or JPEG file",
        ));
    }
    Ok(bytes)
}

fn too_big_data() -> ToolError {
    ToolError::new(
        ErrorCode::LimitExceeded,
        format!("data is longer than {MAX_IMAGE_DATA_BYTES} bytes after base64"),
        "use a smaller picture",
    )
}

fn finite(value: f64, what: &str) -> Result<f64, ToolError> {
    if value.is_finite() && value.abs() <= MAX_COORD {
        Ok(value)
    } else {
        Err(invalid(
            format!("{what} must be a number between -{MAX_COORD} and {MAX_COORD}"),
            "give plain numbers",
        ))
    }
}

fn colour(value: ColourArg, what: &str) -> Result<Rgb, ToolError> {
    if value
        .iter()
        .all(|part| part.is_finite() && (0.0..=1.0).contains(part))
    {
        Ok(Rgb::new(value[0], value[1], value[2]))
    } else {
        Err(invalid(
            format!("{what} must be [r, g, b] with each part from 0 to 1"),
            "for example [1, 0, 0] is red",
        ))
    }
}

fn width_pt(value: Option<f64>) -> Result<f64, ToolError> {
    let width = value.unwrap_or(1.0);
    if width.is_finite() && (0.0..=MAX_COORD).contains(&width) {
        Ok(width)
    } else {
        Err(invalid("width_pt must be 0 or more", "1 is the default"))
    }
}

fn check_text(text: &str) -> Result<(), ToolError> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(ToolError::new(
            ErrorCode::LimitExceeded,
            format!(
                "the text is {} bytes; the limit is {MAX_TEXT_BYTES}",
                text.len()
            ),
            "use less text",
        ));
    }
    Ok(())
}

fn turn_ok(degrees: i64) -> Result<(), ToolError> {
    if degrees % 90 == 0 && degrees.abs() <= MAX_TURN_DEG {
        Ok(())
    } else {
        Err(invalid(
            format!("{degrees} degrees: a page turns by a multiple of 90"),
            "use 90, 180, 270, -90 ...",
        ))
    }
}

/// `[left, bottom, right, top]` from a rectangle given by any two opposite corners.
fn corners(rect: &RectPt, what: &str) -> Result<[f64; 4], ToolError> {
    let values = [rect.left_pt, rect.bottom_pt, rect.right_pt, rect.top_pt];
    for value in values {
        finite(value, what)?;
    }
    Ok([
        rect.left_pt.min(rect.right_pt),
        rect.bottom_pt.min(rect.top_pt),
        rect.left_pt.max(rect.right_pt),
        rect.bottom_pt.max(rect.top_pt),
    ])
}

/// Page numbers from the caller (from 1) as sorted, distinct indices inside.
pub(super) fn page_list(pages: &[u64], count: usize) -> Result<Vec<usize>, ToolError> {
    if pages.is_empty() {
        return Err(invalid("pages is empty", "give at least one page"));
    }
    let mut chosen = pages
        .iter()
        .map(|page| page_index(*page, count))
        .collect::<Result<Vec<usize>, _>>()?;
    chosen.sort_unstable();
    chosen.dedup();
    Ok(chosen)
}

/// A page position `at` (from 1, up to count + 1) as the index to insert before.
fn insert_at(at: u64, count: usize) -> Result<usize, ToolError> {
    usize::try_from(at)
        .ok()
        .and_then(|at| at.checked_sub(1))
        .filter(|at| *at <= count)
        .ok_or_else(|| {
            invalid(
                format!(
                    "at = {at}: the document has {count} pages, so at is from 1 to {}",
                    count + 1
                ),
                "the first new page gets this number",
            )
        })
}

fn read_only(page: u64) -> ToolError {
    ToolError::new(
        ErrorCode::ReadOnlyPage,
        format!("page {page} is read-only: PDFium and the interpreter disagree about its objects"),
        "render_page still shows the page; page tools (rotate, delete ...) still work",
    )
}

impl Session {
    // ------------------------------------------------------------------ the common run

    /// Runs one change to one page: a trial when asked (taken back afterwards), a picture when
    /// asked, and the step is noted for `history`.
    fn run(
        &mut self,
        tool: Tool,
        doc_id: u64,
        page: usize,
        switches: TryOut,
        change: impl FnOnce(&mut Document<Render>) -> Result<Option<usize>, ToolError>,
    ) -> Result<ToolOutput, ToolError> {
        let look = Look::png(check_scale(switches.scale, DEFAULT_PAGE_SCALE)?);
        let doc = self.doc_mut(doc_id)?;
        if switches.render && doc.viewer_mut().pdfium().is_none() {
            return Err(unavailable());
        }
        let trial = if switches.dry_run {
            Some(doc.begin_trial().map_err(|error| file_error(&error))?)
        } else {
            None
        };
        let outcome = change(doc);
        let page_version = wire_version(doc.page_version(page));
        let picture = if switches.render && outcome.is_ok() {
            Some(render_png(doc, page, &look, None))
        } else {
            None
        };
        if let Some(trial) = trial {
            doc.end_trial(trial).map_err(|error| file_error(&error))?;
        }
        let index = outcome?;
        if !switches.dry_run {
            self.note(tool, doc_id, Some(page));
        }
        let edited = Edited {
            page_version,
            index,
            dry_run: switches.dry_run,
        };
        match picture {
            Some(picture) => {
                let (png, picture) = picture?;
                let meta = serde_json::to_value(EditedPicture { edited, picture })
                    .map_err(|error| internal(error.to_string()))?;
                Ok(ToolOutput::Image { png, meta })
            }
            None => data(&edited),
        }
    }

    /// Names the step the tool just made after the tool (a step made by the assistant that has
    /// only its default label; a call that made no step leaves the stack alone).
    fn note(&mut self, tool: Tool, doc_id: u64, page: Option<usize>) {
        let Some(doc) = self.docs.get_mut(doc_id) else {
            return;
        };
        if doc
            .last_step()
            .is_some_and(|note| note.by == pdftouch_doc::Author::Ai && !note.named)
        {
            let label = match page {
                Some(page) => format!("{} page {}", tool.name(), page_number(page)),
                None => tool.name().to_owned(),
            };
            doc.name_last_step(label);
        }
    }

    /// An address checked for an edit: the page and the object, on a page that may be edited.
    fn editable_address(&mut self, address: Address) -> Result<(usize, usize), ToolError> {
        let (doc, page, index) = self.address(address)?;
        if !page_editable(doc, page) {
            return Err(read_only(address.page));
        }
        Ok((page, index))
    }

    /// A page of a document checked for adding to: its index, and the map to the screen.
    fn editable_page(&mut self, doc_id: u64, page: u64) -> Result<(usize, Matrix), ToolError> {
        let doc = self.doc_mut(doc_id)?;
        let index = page_index(page, doc.page_count())?;
        if !page_editable(doc, index) {
            return Err(read_only(page));
        }
        Ok((index, page_layout(doc, index).to_device))
    }

    fn edit_object(
        &mut self,
        tool: Tool,
        address: Address,
        switches: TryOut,
        change: impl FnOnce(&mut PageEditor<PageSurface>, usize) -> Result<(), EditError>,
    ) -> Result<ToolOutput, ToolError> {
        let (page, index) = self.editable_address(address)?;
        self.run(tool, address.doc, page, switches, |doc| {
            doc.edit(page, |editor| change(editor, index))
                .map_err(|error| file_error(&error))?;
            Ok(None)
        })
    }

    // ------------------------------------------------------------------ objects

    /// `edit_text`.
    pub fn edit_text(&mut self, args: EditTextArgs) -> Result<ToolOutput, ToolError> {
        check_text(&args.text)?;
        let edit = TextEdit::new().with_text(args.text.clone());
        self.edit_object(
            Tool::EditText,
            args.address(),
            args.trial(),
            |editor, index| editor.edit_text(index, &edit),
        )
    }

    /// `move_object`.
    pub fn move_object(&mut self, args: MoveArgs) -> Result<ToolOutput, ToolError> {
        let matrix = match (args.dx_pt, args.dy_pt, args.matrix) {
            (None, None, Some(values)) => {
                for value in values {
                    finite(value, "matrix")?;
                }
                Matrix::from_values(values)
            }
            (dx, dy, None) if dx.is_some() || dy.is_some() => Matrix::translate(
                finite(dx.unwrap_or(0.0), "dx_pt")?,
                finite(dy.unwrap_or(0.0), "dy_pt")?,
            ),
            _ => {
                return Err(invalid(
                    "give dx_pt and/or dy_pt, or a matrix, but not both ways",
                    "for example dx_pt: 10, dy_pt: -5",
                ));
            }
        };
        let (page, index) = self.editable_address(args.address())?;
        self.run(Tool::MoveObject, args.doc, page, args.trial(), |doc| {
            let bounds = page_layout(doc, page).bounds;
            let (now, _) = doc
                .edit(page, |editor| {
                    transform_out_of_clips(editor, &[index], &bounds, matrix)
                })
                .map_err(|error| file_error(&error))?;
            // only an object that lost its place in the stacking order has a new index
            Ok(now.first().copied().filter(|now| *now != index))
        })
    }

    /// `set_style`.
    pub fn set_style(&mut self, args: StyleArgs) -> Result<ToolOutput, ToolError> {
        let fill = args.fill.map(|value| colour(value, "fill")).transpose()?;
        let stroke = args
            .stroke
            .map(|value| colour(value, "stroke"))
            .transpose()?;
        let line_width = match args.line_width_pt {
            Some(width) => Some(width_pt(Some(width))?),
            None => None,
        };
        if fill.is_none() && stroke.is_none() && line_width.is_none() {
            return Err(invalid(
                "nothing to set",
                "give fill, stroke and/or line_width_pt",
            ));
        }
        let (page, index) = self.editable_address(args.address())?;
        let kind = {
            let doc = self.doc_mut(args.doc)?;
            let editor = doc.editor(page).map_err(|error| file_error(&error))?;
            editor
                .object(index)
                .map_err(|error| edit_error(&error))?
                .kind()
        };
        match kind {
            Kind::Text if line_width.is_some() => {
                return Err(invalid(
                    "line_width_pt is for paths, and this object is text",
                    "set fill and stroke only",
                ));
            }
            Kind::Text | Kind::Path => {}
            other => {
                return Err(invalid(
                    format!("a {} object has no fill or stroke to set", other.label()),
                    "only text and paths have a style",
                ));
            }
        }
        self.edit_object(
            Tool::SetStyle,
            args.address(),
            args.trial(),
            move |editor, index| {
                if kind == Kind::Text {
                    editor.edit_text(
                        index,
                        &TextEdit {
                            fill_rgb: fill,
                            stroke_rgb: stroke,
                            ..TextEdit::new()
                        },
                    )
                } else {
                    editor.set_path_style(
                        index,
                        &PathStyle {
                            fill_rgb: fill,
                            stroke_rgb: stroke,
                            line_width,
                        },
                    )
                }
            },
        )
    }

    /// `set_opacity`.
    pub fn set_opacity(&mut self, args: OpacityArgs) -> Result<ToolOutput, ToolError> {
        if !(args.alpha.is_finite() && (0.0..=1.0).contains(&args.alpha)) {
            return Err(invalid("alpha must be from 0 to 1", "1 is solid"));
        }
        let alpha = args.alpha;
        self.edit_object(
            Tool::SetOpacity,
            args.address(),
            args.trial(),
            |editor, index| editor.set_opacity(index, alpha),
        )
    }

    /// `delete_object`.
    pub fn delete_object(&mut self, args: DeleteObjectArgs) -> Result<ToolOutput, ToolError> {
        self.edit_object(
            Tool::DeleteObject,
            args.address(),
            args.trial(),
            |editor, index| editor.delete_object(index),
        )
    }

    /// `ocr_image`: the text of one image object, written where its pixels are.
    pub fn ocr_image(&mut self, args: OcrImageArgs) -> Result<ToolOutput, ToolError> {
        let (page, index) = self.editable_address(args.address())?;
        let font = self.load_font(args.font.as_deref().unwrap_or("Arial"), None)?;
        let (pixels, matrix) = {
            let doc = self.doc_mut(args.doc)?;
            let kind = doc
                .editor(page)
                .map_err(|error| file_error(&error))?
                .object(index)
                .map_err(|error| edit_error(&error))?
                .kind();
            if kind != Kind::Image {
                return Err(invalid(
                    format!("a {} object is not an image", kind.label()),
                    "give the index of an image from list_objects",
                ));
            }
            let viewer = doc.viewer_mut().pdfium().ok_or_else(unavailable)?;
            let pixels = viewer.object_pixels(page, index).ok_or_else(|| {
                ToolError::new(
                    ErrorCode::PdfError,
                    "the image cannot be decoded",
                    "PDFium could not read its pixels",
                )
            })?;
            let matrix = viewer.object_matrix(page, index).ok_or_else(|| {
                ToolError::new(
                    ErrorCode::PdfError,
                    "the image has no position on the page",
                    "its matrix is broken",
                )
            })?;
            (pixels, matrix)
        };
        let lines = pdftouch_ocr::recognize(
            &pixels.rgba,
            pixels.width,
            pixels.height,
            pdftouch_ocr::PixelFormat::Rgba,
        )
        .map_err(|error| ocr_error(&error))?;
        let placed: Vec<_> = pdftouch_ocr::plan::place(&lines, pixels.width, pixels.height, matrix)
            .into_iter()
            .filter_map(|line| {
                let text = font.supported_part(&line.text);
                (!text.trim().is_empty()).then_some((text, line))
            })
            .collect();
        let mode = if args.invisible {
            insert::TextMode::Invisible
        } else {
            insert::TextMode::Visible
        };
        self.run(Tool::OcrImage, args.doc, page, args.trial(), move |doc| {
            if placed.is_empty() {
                return Ok(None);
            }
            let handle = doc
                .file()
                .embed_font(&font)
                .map_err(|error| file_error(&error))?;
            let (last, _) = doc
                .edit(page, |editor| {
                    let mut last = 0..0;
                    for (text, line) in &placed {
                        let at = Placement {
                            origin: Point::new(line.origin.0, line.origin.1),
                            right: Point::new(line.right.0, line.right.1),
                            up: Point::new(line.up.0, line.up.1),
                        };
                        last = insert::add_text_as(
                            editor,
                            handle.clone(),
                            text,
                            line.size,
                            Rgb::new(0.0, 0.0, 0.0),
                            &at,
                            mode,
                        )?;
                    }
                    Ok(last)
                })
                .map_err(|error| file_error(&error))?;
            Ok(Some(last.start))
        })
    }

    // ------------------------------------------------------------------ adding

    /// The font of `add_text`: a file below a root, else an installed font by name.
    fn load_font(&self, name: &str, face: Option<u64>) -> Result<TrueTypeFont, ToolError> {
        let index = usize::try_from(face.unwrap_or(0))
            .map_err(|_| invalid("font_face is too big", "0 is the first"))?;
        let path = match self.resolve(name) {
            Ok(path) => path,
            Err(error) if error.code == ErrorCode::NotFound => self.installed_font(name)?,
            Err(error) => return Err(error),
        };
        let length = std::fs::metadata(&path)
            .map_err(|error| {
                ToolError::new(
                    ErrorCode::NotFound,
                    error.to_string(),
                    "check the font path",
                )
            })?
            .len();
        if length > MAX_FONT_BYTES {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!("the font file is {length} bytes; the limit is {MAX_FONT_BYTES}"),
                "use a smaller font",
            ));
        }
        let font = TrueTypeFont::from_file(&path, index).map_err(|error| {
            invalid(
                format!("the font cannot be read: {error}"),
                "use a TrueType font (.ttf, .ttc)",
            )
        })?;
        if !font.embeddable() {
            return Err(invalid(
                "the licence of this font does not allow embedding it",
                "use another font",
            ));
        }
        Ok(font)
    }

    /// The file of an installed font by its name, the way the Add Text window lists them. The
    /// font folder is read once per session.
    fn installed_font(&self, name: &str) -> Result<std::path::PathBuf, ToolError> {
        let wanted = name.trim().to_lowercase();
        let installed = self.installed_fonts.get_or_init(|| {
            let folder = std::env::var_os("WINDIR")
                .map_or_else(
                    || std::path::PathBuf::from("C:\\Windows"),
                    std::path::PathBuf::from,
                )
                .join("Fonts");
            truetype::scan_folder(&folder)
        });
        let found = installed.iter().find(|face| {
            face.label().to_lowercase() == wanted
                || (face.family.to_lowercase() == wanted
                    && face.style.eq_ignore_ascii_case("regular"))
        });
        match found {
            Some(face) => Ok(face.path.clone()),
            None => Err(ToolError::new(
                ErrorCode::NotFound,
                format!(
                    "no font file {name:?} below the --root folders and no installed font of that name"
                ),
                "give a .ttf file below a --root folder",
            )),
        }
    }

    /// `add_text`.
    pub fn add_text(&mut self, args: AddTextArgs) -> Result<ToolOutput, ToolError> {
        check_text(&args.text)?;
        if args.text.trim().is_empty() {
            return Err(invalid("there is no text to add", "give some text"));
        }
        if !(args.size_pt.is_finite() && (TEXT_SIZES.0..=TEXT_SIZES.1).contains(&args.size_pt)) {
            return Err(invalid(
                format!("size_pt must be from {} to {}", TEXT_SIZES.0, TEXT_SIZES.1),
                "12 is a usual size",
            ));
        }
        let origin = Point::new(finite(args.x_pt, "x_pt")?, finite(args.y_pt, "y_pt")?);
        let paint = args
            .colour
            .map_or(Ok(Rgb::new(0.0, 0.0, 0.0)), |value| colour(value, "colour"))?;
        let font = self.load_font(&args.font, args.font_face)?;
        let mut missing: Vec<char> = args
            .text
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n') && !font.cmap.contains_key(&u32::from(*c)))
            .collect();
        missing.sort_unstable();
        missing.dedup();
        if !missing.is_empty() {
            let chars: String = missing.into_iter().collect();
            return Err(ToolError::new(
                ErrorCode::FontMissingGlyph,
                format!("the font has no glyph for: {chars}"),
                "use another font, or other characters",
            ));
        }
        let (page, to_device) = self.editable_page(args.doc, args.page)?;
        let placement = Placement::upright_on(origin, to_device)
            .ok_or_else(|| invalid("this page cannot be placed on", "its page matrix is broken"))?;
        let (text, size) = (args.text.clone(), args.size_pt);
        self.run(Tool::AddText, args.doc, page, args.trial(), move |doc| {
            let handle = doc
                .file()
                .embed_font(&font)
                .map_err(|error| file_error(&error))?;
            let (added, _) = doc
                .edit(page, |editor| {
                    insert::add_text(editor, handle, &text, size, paint, &placement)
                })
                .map_err(|error| file_error(&error))?;
            Ok(Some(added.start))
        })
    }

    /// `add_line`.
    pub fn add_line(&mut self, args: AddLineArgs) -> Result<ToolOutput, ToolError> {
        let from = Point::new(
            finite(args.from.x_pt, "from.x_pt")?,
            finite(args.from.y_pt, "from.y_pt")?,
        );
        let to = Point::new(
            finite(args.to.x_pt, "to.x_pt")?,
            finite(args.to.y_pt, "to.y_pt")?,
        );
        if from == to {
            return Err(invalid(
                "a line needs two different points",
                "a one-point path is not an object (invariant 2)",
            ));
        }
        let stroke = Stroke {
            color: args
                .stroke
                .map_or(Ok(Rgb::new(0.0, 0.0, 0.0)), |value| colour(value, "stroke"))?,
            width: width_pt(args.width_pt)?,
        };
        let (page, _) = self.editable_page(args.doc, args.page)?;
        self.run(Tool::AddLine, args.doc, page, args.trial(), move |doc| {
            let (added, _) = doc
                .edit(page, |editor| insert::add_line(editor, from, to, stroke))
                .map_err(|error| file_error(&error))?;
            Ok(Some(added))
        })
    }

    /// `add_rectangle`.
    pub fn add_rectangle(&mut self, args: AddRectangleArgs) -> Result<ToolOutput, ToolError> {
        let [left, bottom, right, top] = corners(&args.rect, "rect")?;
        let fill = args.fill.map(|value| colour(value, "fill")).transpose()?;
        let line = width_pt(args.width_pt)?;
        let stroke = match (args.stroke, fill) {
            (Some(value), _) => Some(colour(value, "stroke")?),
            (None, None) => Some(Rgb::new(0.0, 0.0, 0.0)),
            (None, Some(_)) => None,
        };
        let style = RectStyle {
            stroke: stroke.map(|color| Stroke { color, width: line }),
            fill,
        };
        let (page, _) = self.editable_page(args.doc, args.page)?;
        self.run(
            Tool::AddRectangle,
            args.doc,
            page,
            args.trial(),
            move |doc| {
                let (added, _) = doc
                    .edit(page, |editor| {
                        insert::add_rect(
                            editor,
                            Point::new(left, bottom),
                            Point::new(right, top),
                            &style,
                        )
                    })
                    .map_err(|error| file_error(&error))?;
                Ok(Some(added))
            },
        )
    }

    /// `add_image`.
    pub fn add_image(&mut self, args: AddImageArgs) -> Result<ToolOutput, ToolError> {
        let [left, bottom, right, top] = corners(&args.rect, "rect")?;
        let bytes = match (&args.path, &args.data) {
            (Some(path), None) => self.read_picture(path)?,
            (None, Some(text)) => picture_from_base64(text)?,
            _ => {
                return Err(invalid(
                    "give exactly one of path and data",
                    "path is a file below a --root folder; data is base64 PNG or JPEG",
                ));
            }
        };
        let image = load_image(&bytes).map_err(|error| {
            invalid(
                format!("the picture cannot be used: {error}"),
                "use a PNG or JPEG file",
            )
        })?;
        let (page, to_device) = self.editable_page(args.doc, args.page)?;
        // the box as the reader sees it: two corners on the device, the bottom-left of them
        let broken = || invalid("this page cannot be placed on", "its page matrix is broken");
        let inverse = to_device.inverse().ok_or_else(broken)?;
        let (right_dir, up_dir) = insert::upright(to_device).ok_or_else(broken)?;
        let (x1, y1) = to_device.apply(left, bottom);
        let (x2, y2) = to_device.apply(right, top);
        let (width, height) = ((x2 - x1).abs(), (y2 - y1).abs());
        if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
            return Err(invalid(
                "rect has no width or no height",
                "give two different corners",
            ));
        }
        let (cx, cy) = inverse.apply(x1.min(x2), y1.max(y2));
        let seen = Placement {
            origin: Point::new(cx, cy),
            right: right_dir,
            up: up_dir,
        };
        let (placement, stored_w, stored_h) =
            pdftouch_core::imagefile::oriented(&seen, image.orientation, width, height);
        self.run(Tool::AddImage, args.doc, page, args.trial(), move |doc| {
            let handle = doc
                .file()
                .embed_image(&image)
                .map_err(|error| file_error(&error))?;
            let (added, _) = doc
                .edit(page, |editor| {
                    insert::add_image(editor, handle, &placement, stored_w, stored_h)
                })
                .map_err(|error| file_error(&error))?;
            Ok(Some(added))
        })
    }

    /// The bytes of a picture file below a `--root` folder.
    fn read_picture(&self, path: &str) -> Result<Vec<u8>, ToolError> {
        let path = self.resolve(path)?;
        let length = std::fs::metadata(&path)
            .map_err(|error| {
                ToolError::new(ErrorCode::NotFound, error.to_string(), "check the path")
            })?
            .len();
        if length > MAX_FILE_BYTES {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!("the picture is {length} bytes; the limit is {MAX_FILE_BYTES}"),
                "use a smaller picture",
            ));
        }
        std::fs::read(&path).map_err(|error| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("cannot read the picture: {error}"),
                "check that it is a file",
            )
        })
    }

    // ------------------------------------------------------------------ pages

    /// Runs one page operation: one undo step, every editor dropped, the epoch up.
    fn run_page_op(
        &mut self,
        tool: Tool,
        doc_id: u64,
        change: impl FnOnce(&mut Document<Render>) -> Result<usize, FileError>,
    ) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(doc_id)?;
        change(doc).map_err(|error| file_error(&error))?;
        let epoch = doc.epoch();
        self.note(tool, doc_id, None);
        data(&Epoch { epoch })
    }

    /// `insert_pages`.
    pub fn insert_pages(&mut self, args: InsertPagesArgs) -> Result<ToolOutput, ToolError> {
        if args.count == 0 || args.count > MAX_NEW_PAGES {
            return Err(ToolError::new(
                if args.count == 0 {
                    ErrorCode::InvalidArgument
                } else {
                    ErrorCode::LimitExceeded
                },
                format!("count must be from 1 to {MAX_NEW_PAGES}"),
                "insert fewer pages",
            ));
        }
        let count = usize::try_from(args.count).unwrap_or(1);
        let (width, height) = args.size.size().size();
        let doc = self.doc_mut(args.doc)?;
        let at = insert_at(args.at, doc.page_count())?;
        self.run_page_op(Tool::InsertPages, args.doc, |doc| {
            doc.insert_blank(at, BlankPage::of_size(width, height), count)
        })
    }

    /// `import_pages`.
    pub fn import_pages(&mut self, args: ImportPagesArgs) -> Result<ToolOutput, ToolError> {
        let path = self.resolve(&args.path)?;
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
        let pages: Option<Vec<usize>> = match &args.pages {
            Some(list) => Some(
                list.iter()
                    .map(|page| {
                        usize::try_from(*page)
                            .ok()
                            .and_then(|page| page.checked_sub(1))
                            .ok_or_else(|| {
                                invalid(
                                    format!("page {page} of the file: pages count from 1"),
                                    "pages count from 1",
                                )
                            })
                    })
                    .collect::<Result<_, _>>()?,
            ),
            None => None,
        };
        let password = args.password.clone().unwrap_or_default();
        let doc = self.doc_mut(args.doc)?;
        let at = insert_at(args.at, doc.page_count())?;
        self.run_page_op(Tool::ImportPages, args.doc, |doc| {
            doc.insert_file(at, &path, pages.as_deref(), &password)
        })
    }

    /// `delete_pages`.
    pub fn delete_pages(&mut self, args: PagesArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        let pages = page_list(&args.pages, doc.page_count())?;
        self.run_page_op(Tool::DeletePages, args.doc, |doc| doc.delete_pages(&pages))
    }

    /// `duplicate_page`.
    pub fn duplicate_page(&mut self, args: PageArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        let page = page_index(args.page, doc.page_count())?;
        self.run_page_op(Tool::DuplicatePage, args.doc, |doc| {
            doc.duplicate_page(page)
        })
    }

    /// `move_page`.
    pub fn move_page(&mut self, args: MovePageArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        let count = doc.page_count();
        let page = page_index(args.page, count)?;
        let to = page_index(args.to, count)?;
        self.run_page_op(Tool::MovePage, args.doc, |doc| doc.move_page(page, to))
    }

    /// `rotate_pages`.
    pub fn rotate_pages(&mut self, args: RotateArgs) -> Result<ToolOutput, ToolError> {
        turn_ok(args.degrees)?;
        let doc = self.doc_mut(args.doc)?;
        let pages = page_list(&args.pages, doc.page_count())?;
        self.run_page_op(Tool::RotatePages, args.doc, |doc| {
            doc.rotate_pages(&pages, args.degrees)
        })
    }

    /// `page_setup`.
    pub fn page_setup(&mut self, args: PageSetupArgs) -> Result<ToolOutput, ToolError> {
        let size = match (args.width_mm, args.height_mm) {
            (None, None) => None,
            (Some(width), Some(height)) => {
                let (width, height) = (width / MM_PER_PT, height / MM_PER_PT);
                for side in [width, height] {
                    if !(side.is_finite() && side > 0.0 && side <= MAX_PAGE_PT) {
                        return Err(invalid(
                            "width_mm and height_mm must be positive and at most 5080",
                            "an A4 page is 210 x 297",
                        ));
                    }
                }
                Some((width, height))
            }
            _ => {
                return Err(invalid(
                    "give width_mm and height_mm together",
                    "or leave both out to change only the rotation",
                ));
            }
        };
        if let Some(degrees) = args.rotation_deg {
            turn_ok(degrees)?;
        }
        if size.is_none() && args.rotation_deg.is_none() {
            return Err(invalid("nothing to set", "give a size and/or rotation_deg"));
        }
        let setup = PageSetup {
            size,
            rotation: args.rotation_deg,
            anchor: args.anchor.anchor(),
            fit: args.fit,
        };
        let doc = self.doc_mut(args.doc)?;
        let pages = page_list(&args.pages, doc.page_count())?;
        self.run_page_op(Tool::PageSetup, args.doc, |doc| {
            doc.set_page_setup(&pages, setup)
        })
    }

    /// `layout`.
    pub fn layout(&mut self, args: LayoutArgs) -> Result<ToolOutput, ToolError> {
        turn_ok(args.rotation_deg)?;
        let sized = |rect: [f64; 4], what: &str| {
            if rect[2] > rect[0] && rect[3] > rect[1] {
                Ok(rect)
            } else {
                Err(invalid(
                    format!("{what} needs a width and a height"),
                    "give two different corners",
                ))
            }
        };
        let media = sized(corners(&args.media, "media")?, "media")?;
        let crop = match &args.crop {
            Some(rect) => Some(sized(corners(rect, "crop")?, "crop")?),
            None => None,
        };
        let doc = self.doc_mut(args.doc)?;
        let pages = page_list(&args.pages, doc.page_count())?;
        self.run_page_op(Tool::Layout, args.doc, |doc| {
            doc.set_layout(&pages, media, crop, args.rotation_deg)
        })
    }

    /// `set_info`.
    pub fn set_info(&mut self, args: SetInfoArgs) -> Result<ToolOutput, ToolError> {
        let fields = args.fields;
        let mut values = Vec::new();
        for (field, text) in [
            (InfoField::Title, fields.title),
            (InfoField::Author, fields.author),
            (InfoField::Subject, fields.subject),
            (InfoField::Keywords, fields.keywords),
            (InfoField::Producer, fields.producer),
            (InfoField::Creator, fields.creator),
        ] {
            if let Some(text) = text {
                check_text(&text)?;
                values.push((field, text));
            }
        }
        if values.is_empty() {
            return Err(invalid(
                "no field given",
                "give title, author, subject, keywords, producer or creator",
            ));
        }
        self.run_page_op(Tool::SetInfo, args.doc, |doc| {
            doc.set_info(&values).map(|_| 0)
        })
    }

    /// `fill_form`.
    pub fn fill_form(&mut self, args: FillFormArgs) -> Result<ToolOutput, ToolError> {
        if args.values.is_empty() {
            return Err(invalid(
                "values is empty",
                "give field names from list_form_fields and their answers",
            ));
        }
        if args.values.len() > MAX_FORM_VALUES {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!(
                    "{} values; at most {MAX_FORM_VALUES} per call",
                    args.values.len()
                ),
                "split the work into several calls",
            ));
        }
        let mut values = Vec::new();
        for (name, answer) in args.values {
            let value = match answer {
                FieldAnswer::Checked(on) => FormValue::Checked(on),
                FieldAnswer::List(items) => {
                    for item in &items {
                        check_text(item)?;
                    }
                    FormValue::List(items)
                }
                FieldAnswer::Text(text) => {
                    check_text(&text)?;
                    FormValue::Text(text)
                }
            };
            values.push((name, value));
        }
        self.run_page_op(Tool::FillForm, args.doc, |doc| {
            doc.fill_form(&values).map(|_| 0)
        })
    }

    // ------------------------------------------------------------------ undo, redo, history

    fn step(&mut self, doc_id: u64, undo: bool) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(doc_id)?;
        let moved =
            if undo { doc.undo() } else { doc.redo() }.map_err(|error| file_error(&error))?;
        let Some(page) = moved else {
            return Err(invalid(
                if undo {
                    "nothing to undo"
                } else {
                    "nothing to redo"
                },
                "history shows the steps",
            ));
        };
        let page = page.min(doc.page_count().saturating_sub(1));
        let reply = Undone {
            page: page_number(page),
            page_version: wire_version(doc.page_version(page)),
            epoch: doc.epoch(),
        };
        data(&reply)
    }

    /// `undo`.
    pub fn undo(&mut self, args: DocArgs) -> Result<ToolOutput, ToolError> {
        self.step(args.doc, true)
    }

    /// `redo`.
    pub fn redo(&mut self, args: DocArgs) -> Result<ToolOutput, ToolError> {
        self.step(args.doc, false)
    }

    /// `history`: the one undo stack of the document, the user's steps and the assistant's.
    pub fn history(&mut self, args: DocArgs) -> Result<ToolOutput, ToolError> {
        let doc = self.doc_mut(args.doc)?;
        let (done, undone) = doc.history();
        let step = |index: usize, note: &pdftouch_doc::Note| HistoryStep {
            step: index + 1,
            by: match note.by {
                pdftouch_doc::Author::User => Author::User,
                pdftouch_doc::Author::Ai => Author::Ai,
            },
            label: note.label.clone(),
        };
        let steps: Vec<HistoryStep> = done.iter().enumerate().map(|(i, n)| step(i, n)).collect();
        let redo = undone
            .iter()
            .enumerate()
            .map(|(i, n)| step(steps.len() + i, n))
            .collect();
        data(&History { steps, redo })
    }
}
