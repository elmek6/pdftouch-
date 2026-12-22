//! PDF Touch+ MCP server: JSON-RPC 2.0 over stdio, one JSON message per line.
//!
//! JSON lives only at the edge: a request becomes a typed [`ToolCall`] at once, and replies are
//! built from typed structs. The tool list (`tools/list`) and the dispatch both come from
//! [`Tool::ALL`], so they cannot drift apart. A new tool is added in three places together:
//! [`Tool`] (name, description, schema), [`ToolCall`] (arguments) and [`Server::call`].
//! See `docs/MCP.md`.

mod args;
mod feedback;
pub mod http;
mod image;
mod jobs;
mod out;
pub mod render;
mod session;
mod store;
mod window;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use args::RunActionArgs;
pub use args::{
    AddImageArgs, AddLineArgs, AddRectangleArgs, AddTextArgs, Address, AnchorName, BATCH_TOOLS,
    BatchCall, CloseArgs, DEFAULT_WAIT_MS, DeleteObjectArgs, DocArgs, EditTextArgs, ExportArgs,
    ExtractImageArgs, FindArgs, GetPdfArgs, GetTextArgs, ImportPagesArgs, InfoArgs,
    InsertPagesArgs, JobArgs, KindName, LayoutArgs, ListFormFieldsArgs, ListImagesArgs,
    ListObjectsArgs, MAX_BATCH_STEPS, MAX_WAIT_MS, MoveArgs, MovePageArgs, NewArgs, ObjectField,
    OcrImageArgs, OpacityArgs, OpenArgs, PageArgs, PageSetupArgs, PagesArgs, PointPt, RectPt,
    RenderObjectArgs, RenderPageArgs, RenderPagesArgs, RotateArgs, SaveAsArgs, SetInfoArgs,
    SizeName, StyleArgs, ToolCall, TryOut, WaitArgs,
};
pub use feedback::{
    FeedbackArgs, FeedbackKind, FeedbackListArgs, FeedbackListing, FeedbackRecorded, FeedbackRow,
    FeedbackState, MAX_DETAIL, MAX_SUMMARY,
};
pub use jobs::{
    ASYNC_BATCH_STEPS, ASYNC_EXPORT_PAGES, JOB_KEEP_MS, JobState, MAX_JOBS, MAX_RENDER_PAGES,
    ManualClock,
};
pub use out::*;
pub use session::{
    Config, DEFAULT_PDF_BYTES, DEFAULT_TEXT_CHARS, MAX_FILE_BYTES, MAX_HITS_TOTAL, MAX_NEW_PAGES,
    MAX_PDF_BYTES, MAX_RENDER_PX, MAX_REPLY_BYTES, MAX_TEXT_CHARS, Session, fit_scale, page_index,
    page_number, wire_version,
};
pub use store::{DocStore, OwnedDocs};
pub use window::{
    At, Coords, FocusedField, KeyArgs, KeyChord, KeyName, MAX_TYPE_TEXT, MouseAction, MouseArgs,
    ScreenshotArgs, ShotTarget, TypeTextArgs, UiMode, UiState, WindowCall, picture,
};

/// Whether `pdfium.dll` was found, so pages can be drawn and searched.
pub fn renderer_available() -> bool {
    render::library().is_some()
}

/// The MCP protocol version this server speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// The short self-introduction sent in `initialize.instructions` (`docs/MCP.md`, section 2).
pub const INSTRUCTIONS: &str =
    "PDF Touch+ MCP: view and edit objects (text, paths, images) and pages of PDF files,
alone or together with the user in the open PDF Touch+ window.
- open_document -> doc id. Objects: {doc, page, page_version, index} from list_objects.
  Old page_version -> error \"stale\": list again.
- Success is quiet; errors always come back with a code and a hint.
- Long or user-approved work is async: returns {job}; use status / wait.
- Saving or deleting files asks the user first.
- Look at results with render_page / screenshot. Report problems with feedback.
- Editing a PDF: list_form_fields first; fields exist -> tell the user, default to fill_form.
  add_text only if no field fits.
- More: help(topic).";

/// JSON-RPC error codes used at the protocol level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcError {
    /// The line is not valid JSON.
    Parse,
    /// Valid JSON, but not a JSON-RPC request.
    InvalidRequest,
    /// The method is unknown.
    MethodNotFound,
    /// The parameters do not fit the method.
    InvalidParams,
}

impl RpcError {
    /// The numeric JSON-RPC code.
    pub fn code(self) -> i64 {
        match self {
            Self::Parse => -32700,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
        }
    }
}

/// Tool error codes (`docs/MCP.md`, section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum ErrorCode {
    InvalidArgument,
    DeniedByUser,
    NotFound,
    Stale,
    ReadOnlyPage,
    Unsaved,
    Busy,
    PathOutsideRoot,
    FileExists,
    PdfError,
    FontMissingGlyph,
    LimitExceeded,
    Unavailable,
    JobExpired,
    Cancelled,
    Internal,
}

impl ErrorCode {
    /// All codes.
    pub const ALL: &[ErrorCode] = &[
        Self::InvalidArgument,
        Self::DeniedByUser,
        Self::NotFound,
        Self::Stale,
        Self::ReadOnlyPage,
        Self::Unsaved,
        Self::Busy,
        Self::PathOutsideRoot,
        Self::FileExists,
        Self::PdfError,
        Self::FontMissingGlyph,
        Self::LimitExceeded,
        Self::Unavailable,
        Self::JobExpired,
        Self::Cancelled,
        Self::Internal,
    ];

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::InvalidArgument => "invalid_argument",
            Self::DeniedByUser => "denied_by_user",
            Self::NotFound => "not_found",
            Self::Stale => "stale",
            Self::ReadOnlyPage => "read_only_page",
            Self::Unsaved => "unsaved",
            Self::Busy => "busy",
            Self::PathOutsideRoot => "path_outside_root",
            Self::FileExists => "file_exists",
            Self::PdfError => "pdf_error",
            Self::FontMissingGlyph => "font_missing_glyph",
            Self::LimitExceeded => "limit_exceeded",
            Self::Unavailable => "unavailable",
            Self::JobExpired => "job_expired",
            Self::Cancelled => "cancelled",
            Self::Internal => "internal",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<ErrorCode> {
        Self::ALL.iter().copied().find(|code| code.name() == name)
    }
}

/// A typed tool error; sent as the text content of an `isError: true` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolError {
    /// What went wrong, as a fixed code.
    pub code: ErrorCode,
    /// A short human sentence.
    pub message: String,
    /// What to do next.
    pub hint: String,
    /// Whether the same call may succeed later.
    pub retryable: bool,
    /// For `stale`: the version the page has now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_page_version: Option<u64>,
    /// For `batch`: the step (from 1) that failed; nothing of the batch was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
}

impl ToolError {
    /// An error with its code, what happened and what to do.
    pub fn new(code: ErrorCode, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: hint.into(),
            retryable: false,
            current_page_version: None,
            step: None,
        }
    }

    pub(crate) fn at_step(mut self, step: usize) -> Self {
        self.step = Some(step);
        self
    }

    /// The same error, marked as worth trying again.
    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    pub(crate) fn at_version(mut self, version: u64) -> Self {
        self.current_page_version = Some(version);
        self
    }
}

/// Every tool the server offers. The single source of `tools/list` and dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    /// `help(topic?)`.
    Help,
    /// `status(job?)`.
    Status,
    /// `wait(job, timeout_ms?)`.
    Wait,
    /// `cancel(job)`.
    Cancel,
    /// `open_document(path, password?)`.
    OpenDocument,
    /// `new_document(size, pages)`.
    NewDocument,
    /// `list_documents()`.
    ListDocuments,
    /// `document_info(doc)`.
    DocumentInfo,
    /// `close_document(doc, discard?)`.
    CloseDocument,
    /// `list_objects(doc, page, kinds?, in_rect?)`.
    ListObjects,
    /// `get_object(doc, page, page_version, index)`.
    GetObject,
    /// `find_text(doc, query, ...)`.
    FindText,
    /// `get_text(doc, pages?, from_line?, to_line?, max_chars?, with_boxes?)`.
    GetText,
    /// `list_images(doc, pages?, offset?, limit?)`.
    ListImages,
    /// `extract_image(address, dpi?, max_px?, format?, quality?, original?)`.
    ExtractImage,
    /// `render_page(doc, page, scale?, max_px?)`.
    RenderPage,
    /// `render_object(doc, page, page_version, index, scale?)`.
    RenderObject,
    /// `render_pages(doc, pages, scale?)` (async).
    RenderPages,
    /// `edit_text(address, text)`.
    EditText,
    /// `move_object(address, dx_pt, dy_pt | matrix)`.
    MoveObject,
    /// `set_style(address, fill?, stroke?, line_width_pt?)`.
    SetStyle,
    /// `set_opacity(address, alpha)`.
    SetOpacity,
    /// `delete_object(address)`.
    DeleteObject,
    /// `ocr_image(address, invisible?, font?)`.
    OcrImage,
    /// `add_text(doc, page, x_pt, y_pt, text, font, size_pt, colour?)`.
    AddText,
    /// `add_line(doc, page, from, to, stroke?, width_pt?)`.
    AddLine,
    /// `add_rectangle(doc, page, rect, stroke?, fill?, width_pt?)`.
    AddRectangle,
    /// `add_image(doc, page, path, rect)`.
    AddImage,
    /// `insert_pages(doc, at, size, count)`.
    InsertPages,
    /// `import_pages(doc, at, path, pages?)`.
    ImportPages,
    /// `delete_pages(doc, pages)`.
    DeletePages,
    /// `duplicate_page(doc, page)`.
    DuplicatePage,
    /// `move_page(doc, page, to)`.
    MovePage,
    /// `rotate_pages(doc, pages, degrees)`.
    RotatePages,
    /// `page_setup(doc, pages, ...)`.
    PageSetup,
    /// `layout(doc, pages, media, crop?, rotation_deg?)`.
    Layout,
    /// `set_info(doc, fields)`.
    SetInfo,
    /// `list_form_fields(doc)`.
    ListFormFields,
    /// `fill_form(doc, values)`.
    FillForm,
    /// `undo(doc)`.
    Undo,
    /// `redo(doc)`.
    Redo,
    /// `history(doc)`.
    History,
    /// `save(doc)`.
    Save,
    /// `save_as(doc, path, overwrite?)`.
    SaveAs,
    /// `export_pages(doc, pages, path, overwrite?)`.
    ExportPages,
    /// `get_pdf(doc, pages?, max_bytes?)`.
    GetPdf,
    /// `batch(doc, steps, dry_run?)`.
    Batch,
    /// `feedback(kind, summary, ...)`.
    Feedback,
    /// `feedback_list(state?)`.
    FeedbackList,
    /// `run_action(action)` (live mode).
    RunAction,
    /// `screenshot(target, max_px?)` (live mode).
    Screenshot,
    /// `mouse(action, at, to?, coords?)` (live mode).
    Mouse,
    /// `key(keys)` (live mode).
    Key,
    /// `type_text(text)` (live mode).
    TypeText,
    /// `ui_state()` (live mode).
    UiState,
}

impl Tool {
    /// All tools, in the order of `tools/list`.
    pub const ALL: &[Tool] = &[
        Tool::Help,
        Tool::Status,
        Tool::Wait,
        Tool::Cancel,
        Tool::OpenDocument,
        Tool::NewDocument,
        Tool::ListDocuments,
        Tool::DocumentInfo,
        Tool::CloseDocument,
        Tool::ListObjects,
        Tool::GetObject,
        Tool::FindText,
        Tool::GetText,
        Tool::ListImages,
        Tool::ExtractImage,
        Tool::RenderPage,
        Tool::RenderObject,
        Tool::RenderPages,
        Tool::EditText,
        Tool::MoveObject,
        Tool::SetStyle,
        Tool::SetOpacity,
        Tool::DeleteObject,
        Tool::OcrImage,
        Tool::AddText,
        Tool::AddLine,
        Tool::AddRectangle,
        Tool::AddImage,
        Tool::InsertPages,
        Tool::ImportPages,
        Tool::DeletePages,
        Tool::DuplicatePage,
        Tool::MovePage,
        Tool::RotatePages,
        Tool::PageSetup,
        Tool::Layout,
        Tool::SetInfo,
        Tool::ListFormFields,
        Tool::FillForm,
        Tool::Undo,
        Tool::Redo,
        Tool::History,
        Tool::Save,
        Tool::SaveAs,
        Tool::ExportPages,
        Tool::GetPdf,
        Tool::Batch,
        Tool::Feedback,
        Tool::FeedbackList,
        Tool::RunAction,
        Tool::Screenshot,
        Tool::Mouse,
        Tool::Key,
        Tool::TypeText,
        Tool::UiState,
    ];

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Help => "help",
            Self::Status => "status",
            Self::Wait => "wait",
            Self::Cancel => "cancel",
            Self::OpenDocument => "open_document",
            Self::NewDocument => "new_document",
            Self::ListDocuments => "list_documents",
            Self::DocumentInfo => "document_info",
            Self::CloseDocument => "close_document",
            Self::ListObjects => "list_objects",
            Self::GetObject => "get_object",
            Self::FindText => "find_text",
            Self::GetText => "get_text",
            Self::ListImages => "list_images",
            Self::ExtractImage => "extract_image",
            Self::RenderPage => "render_page",
            Self::RenderObject => "render_object",
            Self::RenderPages => "render_pages",
            Self::EditText => "edit_text",
            Self::MoveObject => "move_object",
            Self::SetStyle => "set_style",
            Self::SetOpacity => "set_opacity",
            Self::DeleteObject => "delete_object",
            Self::OcrImage => "ocr_image",
            Self::AddText => "add_text",
            Self::AddLine => "add_line",
            Self::AddRectangle => "add_rectangle",
            Self::AddImage => "add_image",
            Self::InsertPages => "insert_pages",
            Self::ImportPages => "import_pages",
            Self::DeletePages => "delete_pages",
            Self::DuplicatePage => "duplicate_page",
            Self::MovePage => "move_page",
            Self::RotatePages => "rotate_pages",
            Self::PageSetup => "page_setup",
            Self::Layout => "layout",
            Self::SetInfo => "set_info",
            Self::ListFormFields => "list_form_fields",
            Self::FillForm => "fill_form",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::History => "history",
            Self::Save => "save",
            Self::SaveAs => "save_as",
            Self::ExportPages => "export_pages",
            Self::GetPdf => "get_pdf",
            Self::Batch => "batch",
            Self::Feedback => "feedback",
            Self::FeedbackList => "feedback_list",
            Self::RunAction => "run_action",
            Self::Screenshot => "screenshot",
            Self::Mouse => "mouse",
            Self::Key => "key",
            Self::TypeText => "type_text",
            Self::UiState => "ui_state",
        }
    }

    /// The description shown to the model.
    pub fn description(self) -> &'static str {
        match self {
            Self::Help => {
                "Explain the server. topic: overview (default), addressing, files, async, errors, feedback."
            }
            Self::Status => {
                "What the server is doing: busy flag, jobs, and what it waits for. With job: that job's state, progress 0..1, step of steps, eta_ms, and its result (done) or error (failed). Always answers at once."
            }
            Self::Wait => {
                "Wait until a job ends or timeout_ms passes (at most 60000, default 30000); answers like status(job), state tells which."
            }
            Self::Cancel => {
                "Stop a job; a batch is taken back completely. Quiet; a job that already ended is left as it is."
            }
            Self::OpenDocument => {
                "Open a PDF below a --root folder. Returns {doc, pages, read_only_pages[]} (pages from 1; read-only pages are shown blank and their objects cannot be addressed). Opening the same file again returns the same doc."
            }
            Self::NewDocument => {
                "Make a new document of empty portrait pages (size A3, A4, A5, B5, Letter, Legal; pages 1..1000). It counts as unsaved."
            }
            Self::ListDocuments => "List the open documents: {doc, name, path, pages, dirty}.",
            Self::DocumentInfo => {
                "Information fields, epoch, dirty flag and the size of every page (mm, as shown) of a document."
            }
            Self::CloseDocument => {
                "Close a document. Fails with unsaved when it has unsaved changes, unless discard is true."
            }
            Self::ListObjects => {
                "List the visible objects of a page in PDFium order: index, kind, bbox (page space, pt, origin bottom-left), matrix, fill/stroke [r,g,b] 0..1, opacity, font, text. Returns page_version for addressing. editable:false means the page is read-only. kinds and in_rect filter; fields picks what each object says (index and kind always); offset/limit page the list, total is the count before them."
            }
            Self::GetObject => {
                "Full detail of one object, by {doc, page, page_version, index}. A page_version that is no longer current gives stale."
            }
            Self::FindText => {
                "Find text on all pages or on pages (from 1). Returns hits {page, rects[]} in page space (pt). regex, case and whole_word change how query is read. offset/limit page the hits; total is the count before them."
            }
            Self::GetText => {
                "The text of the document (or of pages, from 1) as lines in reading order (columns of running text one after the other; table and form rows stay whole): {lines[{page, line, text}], next?}. line counts from 1 over the pages asked for; from_line/to_line pick a part. At most max_chars characters (default 200000, at most 2000000); when more follow, next is the from_line of the next call. with_boxes adds bbox_pt to each line. With --redact each line has text_sha256 instead of text."
            }
            Self::ListImages => {
                "List the pictures on pages without their data: {images[{page, page_version, index, bbox_pt?, pixel_width, pixel_height, colour_space, bits_per_component, filter, encoded_bytes?, inline?}], total}. index and page_version address the picture for extract_image. offset/limit page the list."
            }
            Self::ExtractImage => {
                "One picture (address from list_images) drawn as the page shows it, at dpi of its shown size (default 100), small enough to read: format, quality, max_px as in render_page. A clipped picture is cut to the box of its visible part (region). original:true gives instead the stored JPEG bytes (filter DCTDecode) or, for other pictures, a PNG at the picture's own pixel size; limit_exceeded when that is too big."
            }
            Self::RenderPage => {
                "Draw a page as an image. format png (default) or jpeg (quality 1-100, default 85). Size: dpi (default 100) or scale (pixels per point), not both; the longest side is at most 4096 px (or max_px): a larger request is scaled down, not refused. clip {x_pt,y_pt,width_pt,height_pt} draws only that part of the page. The text next to the picture gives width_px, height_px, bytes, dpi."
            }
            Self::RenderObject => {
                "Draw one object alone on a see-through ground (white in a jpeg), cut to its box. format, quality, dpi or scale (default 144 dpi), max_px as in render_page. Needs a current page_version."
            }
            Self::RenderPages => {
                "Draw several pages (from 1) as images; format, quality, dpi or scale, max_px as in render_page. Async: answers {job} at once; status/wait give the pictures when the job is done (all of them at most 8 MB, so use a small scale for many pages)."
            }
            Self::EditText => {
                "Replace the text of one text object (address from list_objects). Font, size, colour and place stay; the font must have every new character (else font_missing_glyph). Returns {page_version}: the address is stale afterwards, list again. dry_run:true does it, answers and takes it back; render:true adds a PNG of the page after the change."
            }
            Self::MoveObject => {
                "Move one object by dx_pt, dy_pt (page space, up is positive), or apply a page-space matrix [a,b,c,d,e,f]. Give one of the two ways. A clip that only framed the object lets go of it. Returns {page_version, index?}: index only when the object got a new one. dry_run and render as in edit_text."
            }
            Self::SetStyle => {
                "Set the fill and/or stroke colour ([r,g,b] 0..1) of a text or path object, and the line width of a path. Returns {page_version}. dry_run and render as in edit_text."
            }
            Self::SetOpacity => {
                "Set the opacity of one object, alpha 0 (invisible) to 1 (solid). Returns {page_version}. dry_run and render as in edit_text."
            }
            Self::DeleteObject => {
                "Delete one object. Later objects get a lower index: list again. Returns {page_version}. dry_run and render as in edit_text."
            }
            Self::OcrImage => {
                "Read the text in one image object with the OCR engine of Windows and write it on the page where it is, one text object per line of the image, as one undo step. invisible: true writes unpainted but searchable text (a text layer). font is an installed font name or a TrueType file below a --root folder (Arial when absent); characters the font lacks are left out. Returns {page_version, index} of the last text added; an image with no readable text changes nothing. Needs an OCR language installed in Windows (unavailable otherwise). dry_run and render as in edit_text."
            }
            Self::AddText => {
                "Add text on top of a page. x_pt, y_pt (page space) is where the baseline of the first line starts; lines are separated by newlines. font is a TrueType file below a --root folder or the name of an installed font; the file must allow embedding. Returns {page_version, index}. dry_run and render as in edit_text."
            }
            Self::AddLine => {
                "Add a straight line between two points (page space, pt). Returns {page_version, index}. dry_run and render as in edit_text."
            }
            Self::AddRectangle => {
                "Add a rectangle between two opposite corners (page space, pt). Stroke only by default (black); give fill for an interior. Returns {page_version, index}. dry_run and render as in edit_text."
            }
            Self::AddImage => {
                "Add a PNG or JPEG, given as path (a file below a --root folder) or as data (base64, at most 8 MB decoded), exactly one of them, stretched into rect (page space, pt, as the reader sees it). Returns {page_version, index}. dry_run and render as in edit_text."
            }
            Self::InsertPages => {
                "Insert count empty portrait pages of a standard size so that the first gets number at (1 to page count + 1). Page operation: returns {epoch}; every object address is stale."
            }
            Self::ImportPages => {
                "Insert pages of another PDF (below a --root folder; all pages, or pages from 1) so that the first gets number at. Page operation: returns {epoch}."
            }
            Self::DeletePages => {
                "Delete pages (from 1). At least one page must stay. Page operation: returns {epoch}."
            }
            Self::DuplicatePage => {
                "Put a copy of a page right after it. Page operation: returns {epoch}."
            }
            Self::MovePage => {
                "Move a page so that it has number to afterwards. Page operation: returns {epoch}."
            }
            Self::RotatePages => {
                "Turn pages clockwise by degrees (a multiple of 90, else invalid_argument). Page operation: returns {epoch}."
            }
            Self::PageSetup => {
                "Set the displayed size (width_mm and height_mm together) and/or the rotation of pages; anchor and fit say what happens to the content. Page operation: returns {epoch}."
            }
            Self::Layout => {
                "Set the page box (media), the content box (crop) and the rotation of pages outright, in pt. Page operation: returns {epoch}."
            }
            Self::SetInfo => {
                "Set document information fields (title, author, subject, keywords, producer, creator); an empty text removes a field. Page operation: returns {epoch}."
            }
            Self::ListFormFields => {
                "List the form fields (AcroForm) of the document: name (the one fill_form takes), kind (text, check_box, radio_button, combo_box, list_box, push_button, signature), value (empty when unset or off), options (choices of a list, on-states of a button), read_only, max_len, multiline, multi_select (list box taking several choices; fill_form then takes an array of options, value is them joined by \", \"), page (from 1) and rect (pt, origin bottom-left) of the first widget. Empty list when the file has no form. Filters: page, only_empty, only_filled, name_prefix; offset/limit page the list, total is the count before them."
            }
            Self::FillForm => {
                "Fill in form fields: values maps a field name (from list_form_fields) to a string (text box, list, or the chosen on-state of a radio button) or true/false (check box). A check box of several widgets (options such as [\"nein\",\"ja\"]) also takes one of its options as a string: that widget is ticked; \"\" or \"Off\" clears it. All or none: one bad value changes nothing and says which. Page operation: returns {epoch}. Save with save or save_as."
            }
            Self::Undo => {
                "Undo the last step of the document (yours or the user's). Returns {page, page_version, epoch} of the page the step touched. Without a step: invalid_argument. Addresses may be stale afterwards."
            }
            Self::Redo => "Do the last undone step again. Same answer as undo.",
            Self::History => {
                "The undo stack: {steps[{step, by, label}], redo[...]}; by is user or ai."
            }
            Self::Save => {
                "Write the document back to the file it was opened from. Needs the server to be started with --allow-write (else denied_by_user). Clears the unsaved flag."
            }
            Self::SaveAs => {
                "Write the document to a new file below a --root folder (.pdf); the document then belongs to that file. Needs --allow-write. An existing file needs overwrite:true, else file_exists."
            }
            Self::ExportPages => {
                "Write pages (from 1) to a new PDF below a --root folder; the document does not change. Needs --allow-write. An existing file needs overwrite:true, else file_exists. More than 20 pages: async, answers {job}."
            }
            Self::GetPdf => {
                "The PDF itself, as a base64 resource (application/pdf): the whole document with its unsaved changes, or pages (from 1) as a new file. Writes nothing. Refused above max_bytes (default 4 MB, at most 6000000) with limit_exceeded, and always when the server runs with --redact."
            }
            Self::Batch => {
                "Run several editing steps [{tool, args}] on one document, all or nothing: if a step fails nothing is kept and the error carries step (from 1). One undo step afterwards. Steps leave doc out; object addresses use the page_version from before the batch (indices as they are after the earlier steps). Answers {steps:[new data of each step]}. dry_run:true does it all and takes it back. More than 50 steps: async, answers {job}."
            }
            Self::Feedback => {
                "Report a problem for the developers (it becomes a line of their TODO file). kind: bug, wrong_result, confusing, missing_feature, slow, docs. summary: one line, at most 200 characters; detail: at most 4000. Optional tool, error_code and args of the call; text in args is stored only as a hash. The same report again raises a counter. Answers {id, duplicate_of?, hint?}."
            }
            Self::RunAction => {
                "Live mode only (the open PDF Touch+ window): run a command of the window's menus, by name (zoom_in, next_page, fit_width, select_all, duplicate_page, ...). A command that is not possible now answers unavailable with the reason; commands that open a window or write files (open, print, save_as, ...) are refused: use the tools (open_document, save_as, ...)."
            }
            Self::Screenshot => {
                "Live mode only: a PNG of the PDF Touch+ window itself (never the screen). target: window (default), dialog (the open dialog; not_found without one) or page_area. Longest side at most max_px (default and limit 4096)."
            }
            Self::Mouse => {
                "Live mode only: virtual mouse inside the window (the user's pointer does not move). action: move, click, double, right, drag (needs to). at/to {x, y}; coords window_px (default, logical pixels from the top left) or page_pt (points of the current page, y up). Outside the window: invalid_argument. busy while the user has used mouse or keyboard in the last second; refused while a question to the user is open."
            }
            Self::Key => {
                "Live mode only: press one key with modifiers in the window, e.g. {keys:{key:\"z\", ctrl:true}} for undo. Same rules as mouse."
            }
            Self::TypeText => {
                "Live mode only: type text (at most 1000 characters) into the focused text box of the window. Same rules as mouse."
            }
            Self::UiState => {
                "Live mode only: {dialog?, focused?, mode (View/Edit), tool, current_doc?, page? (from 1), zoom_percent?, selection[indices], minimized}."
            }
            Self::FeedbackList => {
                "List the feedback records: {items:[{id, kind, tool, summary, error_code, date, count, closed}]}. state: open (default), closed or all."
            }
        }
    }

    /// Whether the tool takes `estimate: true` (it answers only the size of its reply).
    pub fn estimates(self) -> bool {
        matches!(
            self,
            Self::ListObjects
                | Self::GetObject
                | Self::FindText
                | Self::GetText
                | Self::ListImages
                | Self::ExtractImage
                | Self::GetPdf
                | Self::ListFormFields
                | Self::RenderPage
                | Self::RenderObject
        )
    }

    /// The JSON schema of the arguments.
    pub fn input_schema(self) -> Value {
        let mut schema = self.own_schema();
        if self.estimates()
            && let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut)
        {
            properties.insert(
                "estimate".to_owned(),
                json!({"type": "boolean", "description": "answer only {bytes, items} of the reply, not the reply"}),
            );
        }
        schema
    }

    fn own_schema(self) -> Value {
        let doc = json!({"type": "integer", "minimum": 1, "description": "document id"});
        let page = json!({"type": "integer", "minimum": 1, "description": "page, counted from 1"});
        let version = json!({"type": "integer", "minimum": 0, "description": "page_version from list_objects"});
        let index = json!({"type": "integer", "minimum": 0, "description": "object index from list_objects"});
        let scale =
            json!({"type": "number", "exclusiveMinimum": 0, "description": "pixels per point"});
        let pages_arg = json!({
            "type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1},
            "description": "pages, counted from 1"
        });
        let colour = json!({
            "type": "array", "minItems": 3, "maxItems": 3,
            "items": {"type": "number", "minimum": 0, "maximum": 1},
            "description": "[r, g, b], each 0..1"
        });
        let number = |text: &str| json!({"type": "number", "description": text});
        let point = json!({
            "type": "object",
            "description": "page space, points, origin bottom-left",
            "properties": {"x_pt": {"type": "number"}, "y_pt": {"type": "number"}},
            "required": ["x_pt", "y_pt"],
            "additionalProperties": false
        });
        let rect = json!({
            "type": "object",
            "description": "page space, points, origin bottom-left; two opposite corners",
            "properties": {
                "left_pt": {"type": "number"}, "bottom_pt": {"type": "number"},
                "right_pt": {"type": "number"}, "top_pt": {"type": "number"}
            },
            "required": ["left_pt", "bottom_pt", "right_pt", "top_pt"],
            "additionalProperties": false
        });
        let try_out = [
            (
                "dry_run",
                json!({"type": "boolean", "description": "do it, answer, take it back"}),
            ),
            (
                "render",
                json!({"type": "boolean", "description": "answer with a PNG of the page after the change"}),
            ),
            ("scale", scale.clone()),
        ];
        let on_object = |mut more: Vec<(&'static str, Value)>, required: &[&'static str]| {
            let mut props = vec![
                ("doc", doc.clone()),
                ("page", page.clone()),
                ("page_version", version.clone()),
                ("index", index.clone()),
            ];
            props.append(&mut more);
            props.extend(try_out.iter().cloned());
            let mut all = vec!["doc", "page", "page_version", "index"];
            all.extend_from_slice(required);
            schema(props, &all)
        };
        let on_page = |mut more: Vec<(&'static str, Value)>, required: &[&'static str]| {
            let mut props = vec![("doc", doc.clone()), ("page", page.clone())];
            props.append(&mut more);
            props.extend(try_out.iter().cloned());
            let mut all = vec!["doc", "page"];
            all.extend_from_slice(required);
            schema(props, &all)
        };
        let at = json!({"type": "integer", "minimum": 1, "description": "the first new page gets this number (1 to page count + 1)"});
        let overwrite =
            json!({"type": "boolean", "description": "replace the file when it exists"});
        match self {
            Self::EditText => on_object(vec![("text", json!({"type": "string"}))], &["text"]),
            Self::MoveObject => on_object(
                vec![
                    ("dx_pt", number("move right")),
                    ("dy_pt", number("move up")),
                    (
                        "matrix",
                        json!({
                            "type": "array", "minItems": 6, "maxItems": 6, "items": {"type": "number"},
                            "description": "page-space matrix [a,b,c,d,e,f] applied to the object (instead of dx_pt, dy_pt)"
                        }),
                    ),
                ],
                &[],
            ),
            Self::SetStyle => on_object(
                vec![
                    ("fill", colour.clone()),
                    ("stroke", colour.clone()),
                    ("line_width_pt", json!({"type": "number", "minimum": 0})),
                ],
                &[],
            ),
            Self::SetOpacity => on_object(
                vec![(
                    "alpha",
                    json!({"type": "number", "minimum": 0, "maximum": 1}),
                )],
                &["alpha"],
            ),
            Self::DeleteObject => on_object(vec![], &[]),
            Self::OcrImage => on_object(
                vec![
                    ("invisible", json!({"type": "boolean"})),
                    ("font", json!({"type": "string"})),
                ],
                &[],
            ),
            Self::AddText => on_page(
                vec![
                    ("x_pt", number("baseline start, page space")),
                    ("y_pt", number("baseline start, page space")),
                    ("text", json!({"type": "string", "minLength": 1})),
                    (
                        "font",
                        json!({"type": "string", "description": "TrueType file below a --root folder, or an installed font's name"}),
                    ),
                    (
                        "font_face",
                        json!({"type": "integer", "minimum": 0, "description": "face of a .ttc collection"}),
                    ),
                    (
                        "size_pt",
                        json!({"type": "number", "minimum": 1, "maximum": 500}),
                    ),
                    ("colour", colour.clone()),
                ],
                &["x_pt", "y_pt", "text", "font", "size_pt"],
            ),
            Self::AddLine => on_page(
                vec![
                    ("from", point.clone()),
                    ("to", point.clone()),
                    ("stroke", colour.clone()),
                    ("width_pt", json!({"type": "number", "minimum": 0})),
                ],
                &["from", "to"],
            ),
            Self::AddRectangle => on_page(
                vec![
                    ("rect", rect.clone()),
                    ("stroke", colour.clone()),
                    ("fill", colour.clone()),
                    ("width_pt", json!({"type": "number", "minimum": 0})),
                ],
                &["rect"],
            ),
            Self::AddImage => on_page(
                vec![
                    (
                        "path",
                        json!({"type": "string", "description": "PNG or JPEG below a --root folder"}),
                    ),
                    (
                        "data",
                        json!({"type": "string", "description": "PNG or JPEG bytes, base64 (at most 8 MB decoded); instead of path"}),
                    ),
                    ("rect", rect.clone()),
                ],
                &["rect"],
            ),
            Self::InsertPages => schema(
                vec![
                    ("doc", doc.clone()),
                    ("at", at.clone()),
                    ("size", json!({"type": "string", "enum": SizeName::NAMES})),
                    (
                        "count",
                        json!({"type": "integer", "minimum": 1, "maximum": MAX_NEW_PAGES}),
                    ),
                ],
                &["doc", "at", "size", "count"],
            ),
            Self::ImportPages => schema(
                vec![
                    ("doc", doc.clone()),
                    ("at", at.clone()),
                    (
                        "path",
                        json!({"type": "string", "description": "PDF below a --root folder"}),
                    ),
                    ("pages", pages_arg.clone()),
                    ("password", json!({"type": "string"})),
                ],
                &["doc", "at", "path"],
            ),
            Self::DeletePages => schema(
                vec![("doc", doc.clone()), ("pages", pages_arg.clone())],
                &["doc", "pages"],
            ),
            Self::DuplicatePage => schema(
                vec![("doc", doc.clone()), ("page", page.clone())],
                &["doc", "page"],
            ),
            Self::MovePage => schema(
                vec![
                    ("doc", doc.clone()),
                    ("page", page.clone()),
                    (
                        "to",
                        json!({"type": "integer", "minimum": 1, "description": "the number the page has afterwards"}),
                    ),
                ],
                &["doc", "page", "to"],
            ),
            Self::RotatePages => schema(
                vec![
                    ("doc", doc.clone()),
                    ("pages", pages_arg.clone()),
                    (
                        "degrees",
                        json!({"type": "integer", "multipleOf": 90, "description": "clockwise, a multiple of 90"}),
                    ),
                ],
                &["doc", "pages", "degrees"],
            ),
            Self::PageSetup => schema(
                vec![
                    ("doc", doc.clone()),
                    ("pages", pages_arg.clone()),
                    ("width_mm", json!({"type": "number", "exclusiveMinimum": 0})),
                    (
                        "height_mm",
                        json!({"type": "number", "exclusiveMinimum": 0}),
                    ),
                    (
                        "rotation_deg",
                        json!({"type": "integer", "enum": [0, 90, 180, 270]}),
                    ),
                    (
                        "anchor",
                        json!({"type": "string", "enum": AnchorName::NAMES}),
                    ),
                    (
                        "fit",
                        json!({"type": "boolean", "description": "scale the old content into the new size"}),
                    ),
                ],
                &["doc", "pages"],
            ),
            Self::Layout => schema(
                vec![
                    ("doc", doc.clone()),
                    ("pages", pages_arg.clone()),
                    ("media", rect.clone()),
                    ("crop", rect.clone()),
                    (
                        "rotation_deg",
                        json!({"type": "integer", "enum": [0, 90, 180, 270]}),
                    ),
                ],
                &["doc", "pages", "media"],
            ),
            Self::SetInfo => schema(
                vec![
                    ("doc", doc.clone()),
                    (
                        "fields",
                        json!({
                            "type": "object",
                            "properties": {
                                "title": {"type": "string"}, "author": {"type": "string"},
                                "subject": {"type": "string"}, "keywords": {"type": "string"},
                                "producer": {"type": "string"}, "creator": {"type": "string"}
                            },
                            "additionalProperties": false
                        }),
                    ),
                ],
                &["doc", "fields"],
            ),
            Self::ListFormFields => schema(
                vec![
                    ("doc", doc.clone()),
                    ("page", json!({"type": "integer", "minimum": 1})),
                    ("only_empty", json!({"type": "boolean"})),
                    ("only_filled", json!({"type": "boolean"})),
                    ("name_prefix", json!({"type": "string"})),
                    ("offset", json!({"type": "integer", "minimum": 0})),
                    ("limit", json!({"type": "integer", "minimum": 0})),
                ],
                &["doc"],
            ),
            Self::FillForm => schema(
                vec![
                    ("doc", doc.clone()),
                    (
                        "values",
                        json!({
                            "type": "object",
                            "description": "field name -> text, or true/false for a check box, or an array of option texts for a multi-select list box (multi_select in list_form_fields)",
                            "additionalProperties": {"oneOf": [
                                {"type": "string"}, {"type": "boolean"},
                                {"type": "array", "items": {"type": "string"}}
                            ]}
                        }),
                    ),
                ],
                &["doc", "values"],
            ),
            Self::Undo | Self::Redo | Self::History | Self::Save => {
                schema(vec![("doc", doc.clone())], &["doc"])
            }
            Self::SaveAs => schema(
                vec![
                    ("doc", doc.clone()),
                    (
                        "path",
                        json!({"type": "string", "description": ".pdf file below a --root folder"}),
                    ),
                    ("overwrite", overwrite.clone()),
                ],
                &["doc", "path"],
            ),
            Self::ExportPages => schema(
                vec![
                    ("doc", doc.clone()),
                    ("pages", pages_arg.clone()),
                    (
                        "path",
                        json!({"type": "string", "description": ".pdf file below a --root folder"}),
                    ),
                    ("overwrite", overwrite.clone()),
                ],
                &["doc", "pages", "path"],
            ),
            Self::Feedback => json!({
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "enum": FeedbackKind::NAMES},
                    "summary": {"type": "string", "minLength": 1, "maxLength": MAX_SUMMARY},
                    "detail": {"type": "string", "maxLength": MAX_DETAIL},
                    "tool": {"type": "string", "enum": Tool::ALL.iter().map(|tool| tool.name()).collect::<Vec<_>>()},
                    "args": {"type": "object", "description": "the arguments of the call; text values are stored as hashes"},
                    "error_code": {"type": "string", "enum": ErrorCode::ALL.iter().map(|code| code.name()).collect::<Vec<_>>()}
                },
                "required": ["kind", "summary"],
                "additionalProperties": false
            }),
            Self::RunAction => schema(
                vec![(
                    "action",
                    json!({"type": "string", "description": "a command name of the window (the enum lists them in live mode)"}),
                )],
                &["action"],
            ),
            Self::Screenshot => json!({
                "type": "object",
                "properties": {
                    "target": {"type": "string", "enum": ShotTarget::NAMES},
                    "max_px": {"type": "integer", "minimum": 16, "maximum": MAX_RENDER_PX}
                },
                "additionalProperties": false
            }),
            Self::Mouse => {
                let point = json!({
                    "type": "object",
                    "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
                    "required": ["x", "y"],
                    "additionalProperties": false
                });
                json!({
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": MouseAction::NAMES},
                        "at": point,
                        "to": point,
                        "coords": {"type": "string", "enum": Coords::NAMES}
                    },
                    "required": ["action", "at"],
                    "additionalProperties": false
                })
            }
            Self::Key => json!({
                "type": "object",
                "properties": {"keys": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "enum": KeyName::ALL.iter().map(|key| key.name()).collect::<Vec<_>>()},
                        "ctrl": {"type": "boolean"},
                        "shift": {"type": "boolean"},
                        "alt": {"type": "boolean"}
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }},
                "required": ["keys"],
                "additionalProperties": false
            }),
            Self::TypeText => json!({
                "type": "object",
                "properties": {"text": {"type": "string", "minLength": 1, "maxLength": MAX_TYPE_TEXT}},
                "required": ["text"],
                "additionalProperties": false
            }),
            Self::UiState => json!({
                "type": "object", "properties": {}, "additionalProperties": false
            }),
            Self::FeedbackList => json!({
                "type": "object",
                "properties": {"state": {"type": "string", "enum": ["open", "closed", "all"]}},
                "additionalProperties": false
            }),
            Self::Help => json!({
                "type": "object",
                "properties": {"topic": {"type": "string", "enum": HelpTopic::NAMES}},
                "additionalProperties": false
            }),
            Self::Status => json!({
                "type": "object",
                "properties": {"job": {"type": "integer", "minimum": 0}},
                "additionalProperties": false
            }),
            Self::Wait => schema(
                vec![
                    ("job", json!({"type": "integer", "minimum": 1})),
                    (
                        "timeout_ms",
                        json!({"type": "integer", "minimum": 0, "maximum": MAX_WAIT_MS}),
                    ),
                ],
                &["job"],
            ),
            Self::Cancel => schema(
                vec![("job", json!({"type": "integer", "minimum": 1}))],
                &["job"],
            ),
            Self::RenderPages => schema(
                vec![
                    ("doc", doc.clone()),
                    ("pages", pages_arg.clone()),
                    ("scale", scale.clone()),
                    (
                        "dpi",
                        json!({"type": "number", "exclusiveMinimum": 0, "maximum": 2400}),
                    ),
                    ("format", json!({"type": "string", "enum": ["png", "jpeg"]})),
                    (
                        "quality",
                        json!({"type": "integer", "minimum": 1, "maximum": 100}),
                    ),
                    (
                        "max_px",
                        json!({"type": "integer", "minimum": 1, "maximum": MAX_RENDER_PX}),
                    ),
                ],
                &["doc", "pages"],
            ),
            Self::Batch => {
                let tools: Vec<&str> = BATCH_TOOLS.iter().map(|tool| tool.name()).collect();
                schema(
                    vec![
                        ("doc", doc.clone()),
                        (
                            "steps",
                            json!({
                                "type": "array", "minItems": 1, "maxItems": MAX_BATCH_STEPS,
                                "items": {
                                    "type": "object",
                                    "properties": {
                                        "tool": {"type": "string", "enum": tools},
                                        "args": {"type": "object", "description": "the tool's arguments without doc"}
                                    },
                                    "required": ["tool"],
                                    "additionalProperties": false
                                }
                            }),
                        ),
                        (
                            "dry_run",
                            json!({"type": "boolean", "description": "do it all, answer, take it all back"}),
                        ),
                    ],
                    &["doc", "steps"],
                )
            }
            Self::OpenDocument => json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "file below a --root folder; relative paths start at the first one"},
                    "password": {"type": "string"}
                },
                "required": ["path"],
                "additionalProperties": false
            }),
            Self::NewDocument => json!({
                "type": "object",
                "properties": {
                    "size": {"type": "string", "enum": SizeName::NAMES},
                    "pages": {"type": "integer", "minimum": 1, "maximum": MAX_NEW_PAGES}
                },
                "required": ["size", "pages"],
                "additionalProperties": false
            }),
            Self::ListDocuments => json!({
                "type": "object", "properties": {}, "additionalProperties": false
            }),
            Self::DocumentInfo => json!({
                "type": "object",
                "properties": {"doc": doc},
                "required": ["doc"],
                "additionalProperties": false
            }),
            Self::CloseDocument => json!({
                "type": "object",
                "properties": {"doc": doc, "discard": {"type": "boolean"}},
                "required": ["doc"],
                "additionalProperties": false
            }),
            Self::ListObjects => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "page": page,
                    "kinds": {"type": "array", "items": {"type": "string", "enum": KindName::NAMES}},
                    "in_rect": {
                        "type": "object",
                        "description": "page space, points, origin bottom-left; objects whose box touches it",
                        "properties": {
                            "left_pt": {"type": "number"}, "bottom_pt": {"type": "number"},
                            "right_pt": {"type": "number"}, "top_pt": {"type": "number"}
                        },
                        "required": ["left_pt", "bottom_pt", "right_pt", "top_pt"],
                        "additionalProperties": false
                    },
                    "fields": {"type": "array", "items": {"type": "string", "enum": ObjectField::NAMES}},
                    "offset": {"type": "integer", "minimum": 0},
                    "limit": {"type": "integer", "minimum": 0}
                },
                "required": ["doc", "page"],
                "additionalProperties": false
            }),
            Self::GetObject => json!({
                "type": "object",
                "properties": {"doc": doc, "page": page, "page_version": version, "index": index},
                "required": ["doc", "page", "page_version", "index"],
                "additionalProperties": false
            }),
            Self::FindText => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "query": {"type": "string", "minLength": 1},
                    "regex": {"type": "boolean"},
                    "case": {"type": "boolean", "description": "letter case matters"},
                    "whole_word": {"type": "boolean"},
                    "pages": {"type": "array", "items": {"type": "integer", "minimum": 1}},
                    "offset": {"type": "integer", "minimum": 0},
                    "limit": {"type": "integer", "minimum": 0}
                },
                "required": ["doc", "query"],
                "additionalProperties": false
            }),
            Self::GetPdf => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "pages": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}},
                    "max_bytes": {"type": "integer", "minimum": 1, "maximum": MAX_PDF_BYTES}
                },
                "required": ["doc"],
                "additionalProperties": false
            }),
            Self::ListImages => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "pages": {"type": "array", "items": {"type": "integer", "minimum": 1}},
                    "offset": {"type": "integer", "minimum": 0},
                    "limit": {"type": "integer", "minimum": 0}
                },
                "required": ["doc"],
                "additionalProperties": false
            }),
            Self::ExtractImage => json!({
                "type": "object",
                "properties": {
                    "doc": doc, "page": page, "page_version": version, "index": index,
                    "dpi": {"type": "number", "exclusiveMinimum": 0, "maximum": 2400, "description": "of the shown size; default 100"},
                    "format": {"type": "string", "enum": ["png", "jpeg"]},
                    "quality": {"type": "integer", "minimum": 1, "maximum": 100},
                    "max_px": {"type": "integer", "minimum": 1, "maximum": MAX_RENDER_PX},
                    "original": {"type": "boolean", "description": "the stored JPEG, or the picture at its own pixel size"}
                },
                "required": ["doc", "page", "page_version", "index"],
                "additionalProperties": false
            }),
            Self::GetText => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "pages": {"type": "array", "items": {"type": "integer", "minimum": 1}},
                    "from_line": {"type": "integer", "minimum": 1},
                    "to_line": {"type": "integer", "minimum": 1},
                    "max_chars": {"type": "integer", "minimum": 1, "maximum": 2000000},
                    "with_boxes": {"type": "boolean"}
                },
                "required": ["doc"],
                "additionalProperties": false
            }),
            Self::RenderPage => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "page": page,
                    "scale": scale,
                    "dpi": {"type": "number", "exclusiveMinimum": 0, "maximum": 2400},
                    "format": {"type": "string", "enum": ["png", "jpeg"]},
                    "quality": {"type": "integer", "minimum": 1, "maximum": 100},
                    "max_px": {"type": "integer", "minimum": 1, "maximum": MAX_RENDER_PX},
                    "clip": {
                        "type": "object",
                        "properties": {
                            "x_pt": {"type": "number"}, "y_pt": {"type": "number"},
                            "width_pt": {"type": "number", "exclusiveMinimum": 0},
                            "height_pt": {"type": "number", "exclusiveMinimum": 0}
                        },
                        "required": ["x_pt", "y_pt", "width_pt", "height_pt"],
                        "additionalProperties": false
                    }
                },
                "required": ["doc", "page"],
                "additionalProperties": false
            }),
            Self::RenderObject => json!({
                "type": "object",
                "properties": {
                    "doc": doc, "page": page, "page_version": version, "index": index,
                    "scale": scale,
                    "dpi": {"type": "number", "exclusiveMinimum": 0, "maximum": 2400},
                    "format": {"type": "string", "enum": ["png", "jpeg"]},
                    "quality": {"type": "integer", "minimum": 1, "maximum": 100},
                    "max_px": {"type": "integer", "minimum": 1, "maximum": MAX_RENDER_PX}
                },
                "required": ["doc", "page", "page_version", "index"],
                "additionalProperties": false
            }),
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Tool> {
        Self::ALL.iter().copied().find(|tool| tool.name() == name)
    }
}

/// An object schema from its properties and the names that must be given.
fn schema(properties: Vec<(&'static str, Value)>, required: &[&str]) -> Value {
    let properties: serde_json::Map<String, Value> = properties
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// The topics of `help`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum HelpTopic {
    #[default]
    Overview,
    Addressing,
    Files,
    Editing,
    Async,
    Errors,
    Feedback,
}

impl HelpTopic {
    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &[
        "overview",
        "addressing",
        "files",
        "editing",
        "async",
        "errors",
        "feedback",
    ];

    fn text(self) -> String {
        match self {
            Self::Overview => {
                // the version and the count tell an old program from a new one: a tool missing
                // from tools/list usually means an old pdftouch-mcp.exe or pdftouch.exe
                let mut text = format!(
                    "{INSTRUCTIONS}\n\npdftouch-mcp {}, {} tools:\n",
                    env!("CARGO_PKG_VERSION"),
                    Tool::ALL.len()
                );
                for tool in Tool::ALL {
                    text.push_str(&format!("- {}: {}\n", tool.name(), tool.description()));
                }
                text
            }
            Self::Addressing => "An object is addressed by {doc, page, page_version, index}. \
                Get them from list_objects. Pages count from 1. Objects are listed in PDFium order. \
                If the page changed since, the call fails with \"stale\" and carries \
                current_page_version: list again. After a page operation (insert, delete, move, \
                rotate) every address is stale. Units: positions in pt (page space: PDF user \
                space, origin bottom-left), page sizes in mm, colours [r,g,b] 0..1, angles in \
                degrees. A page with editable:false (or listed in read_only_pages) cannot be \
                edited: PDFium and the interpreter disagree about its objects."
                .to_string(),
            Self::Files => "Reading: the server reads only below the --root folders it was \
                started with (several are allowed; relative paths start at the first; links and \
                .. cannot lead out). Anything else is path_outside_root. Without --root no file \
                can be opened. Writing: only save, save_as and export_pages write files, and only \
                when the server was started with --allow-write (the operator's approval), else \
                denied_by_user. The target must be a .pdf in an existing folder below a --root \
                folder; an existing file is replaced only with overwrite:true, else file_exists; \
                export_pages cannot write over the file of the open document. export_pages of \
                more than 20 pages is a job. No tool deletes files. With --redact, document text \
                (object text, information fields) is replaced by its SHA-256 (text_sha256). \
                Pictures are PNG or JPEG, longest side at most 4096 px; replies over 8 MB give \
                limit_exceeded. Without pdfium.dll, render and find give unavailable."
                .to_string(),
            Self::Editing => "Object tools (edit_text, move_object, set_style, set_opacity, \
                delete_object, add_*) answer {page_version, index?} and nothing else: the page has \
                a new version, so list_objects again before the next object call. dry_run:true \
                does the change, answers (render:true adds a PNG) and takes it back; the document, \
                its undo stack and its unsaved flag are as before. Page tools (insert_pages, \
                import_pages, delete_pages, duplicate_page, move_page, rotate_pages, page_setup, \
                layout, set_info) answer {epoch}; every object address is stale after them. \
                undo, redo and history work on one stack shared with the user. A page with \
                editable:false gives read_only_page. Writing files (save, save_as, export_pages) \
                needs the server to be started with --allow-write, else denied_by_user; an \
                existing file needs overwrite:true, else file_exists; the path must be a .pdf \
                below a --root folder. close_document with unsaved changes gives unsaved \
                unless discard:true."
                .to_string(),
            Self::Async => "Work expected to take over a second returns {job} at once: \
                render_pages always, export_pages of more than 20 pages, batch of more than 50 \
                steps. JobState: queued, running, done, failed, cancelled. status(job) answers at \
                once with progress 0..1, step of steps and eta_ms; done carries the result \
                (render_pages: the pictures), failed the error. wait(job, timeout_ms <= 60000) \
                answers the same when the job ends or the time is up. cancel(job) stops it (a \
                batch is taken back); it is quiet for a job that already ended. status() without \
                job lists the jobs and says waiting_for: nothing, job or user. Jobs run one after \
                the other, a step at a time, between and while answering calls. Results are kept \
                10 minutes or 32 jobs, then job_expired. A call that changes a document while a \
                job works on it gives busy (retryable); reading is free. batch: steps are \
                editing tools only; all or nothing, the error has step; one undo step."
                .to_string(),
            Self::Errors => "Errors come back with isError: true and a JSON text \
                {code, message, hint, retryable}. Codes: invalid_argument, denied_by_user, \
                not_found, stale, read_only_page, unsaved, busy, path_outside_root, file_exists, \
                pdf_error, font_missing_glyph, limit_exceeded, unavailable, job_expired, \
                cancelled, internal. Success is quiet: empty or only new data."
                .to_string(),
            Self::Feedback => "feedback(kind, summary, detail?, tool?, args?, error_code?) \
                records a problem for the developers. kind: bug, wrong_result, confusing, \
                missing_feature, slow, docs. summary is one line (at most 200 characters), \
                detail at most 4000; tool, error_code and args (the call's arguments) are \
                optional. The same report (kind, tool, error_code and summary) again raises the \
                counter n× of the open record and returns duplicate_of. Text in args is stored \
                only as sha256:<12 hex>, paths relative to a --root or as a file name; keep \
                document text out of summary and detail. Records go to the file given with \
                --feedback; without it they live only in memory (the reply says so in hint). \
                Every internal error is recorded by the server itself. feedback_list(state?: \
                open|closed|all) shows them."
                .to_string(),
        }
    }
}

/// What `status()` waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum WaitingFor {
    Nothing,
    Job,
    User,
}

/// The reply of `status()` without a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerStatus {
    /// Whether any job is queued or runs.
    pub busy: bool,
    /// The jobs still kept.
    pub jobs: Vec<JobRow>,
    /// What the server waits for.
    pub waiting_for: WaitingFor,
}

/// What a successful tool returns.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolOutput {
    /// Quiet success.
    Empty,
    /// Plain text.
    Text(String),
    /// Structured data, sent as JSON text.
    Data(Value),
    /// A PNG or JPEG picture, with a JSON text next to it that says what it shows.
    Image {
        /// The PNG file.
        png: Vec<u8>,
        /// Size, scale and page version of the picture.
        meta: Value,
    },
    /// A file (a PDF), sent as an embedded resource, with a JSON text that says what it is.
    File {
        /// The file's bytes.
        bytes: Vec<u8>,
        /// Its MIME type.
        mime: &'static str,
        /// A name for it.
        uri: String,
        /// What it holds.
        meta: Value,
    },
    /// Structured data followed by several pictures, each with its JSON text.
    Pictures {
        /// The data, sent first.
        data: Value,
        /// The PNG files and what each shows.
        pictures: Vec<(Vec<u8>, Value)>,
    },
}

/// The server: its documents and what it was started with.
#[derive(Default)]
pub struct Server {
    initialized: bool,
    session: Session,
    jobs: jobs::Jobs,
    feedback: feedback::Feedback,
    /// Live mode: the window's command names, for the schema of `run_action`.
    actions: Vec<String>,
    /// Live mode: `run_action` calls the window is still to carry out.
    asked: Vec<ActionRequest>,
}

/// A `run_action` the window carries out (live mode): the server cannot, since the commands
/// belong to the window. Answered with [`ActionRequest::reply`].
#[derive(Debug, Clone, PartialEq)]
pub struct ActionRequest {
    id: Value,
    /// What the window is asked to do.
    pub call: WindowCall,
}

impl ActionRequest {
    /// The reply line to the request.
    pub fn reply(&self, outcome: Result<ToolOutput, ToolError>) -> String {
        result_reply(self.id.clone(), tool_result(outcome))
    }
}

/// A write the user is asked about in the window (live mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The job that waits for the answer.
    pub job: u64,
    /// The question, in plain English.
    pub question: String,
}

impl Server {
    /// A fresh server that may open no file (no `--root`).
    pub fn new() -> Self {
        Self::default()
    }

    /// A fresh server with its folders and redaction setting.
    pub fn with_config(config: Config) -> Self {
        Self {
            initialized: false,
            feedback: feedback::Feedback::open(config.feedback.clone(), &config.roots),
            session: Session::new(config),
            jobs: jobs::Jobs::default(),
            actions: Vec::new(),
            asked: Vec::new(),
        }
    }

    /// The same server, knowing the window's command names (live mode).
    #[must_use]
    pub fn with_actions(mut self, names: Vec<String>) -> Self {
        self.actions = names;
        self
    }

    /// Put another document store in place and give back the one that was there (live mode
    /// lends the window's tabs for one call).
    pub fn lend_store(&mut self, store: Box<dyn DocStore>) -> Box<dyn DocStore> {
        self.session.lend_store(store)
    }

    /// The `run_action` calls waiting for the window, oldest first.
    pub fn take_actions(&mut self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.asked)
    }

    /// The same server, with a clock the caller moves (for tests of job expiry).
    #[must_use]
    pub fn with_clock(mut self, clock: ManualClock) -> Self {
        self.jobs.set_clock(clock);
        self
    }

    /// Whether the client sent `notifications/initialized`.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Runs one typed call. A call that changes a document a job works on is `busy`.
    pub fn call(&mut self, call: ToolCall) -> Result<ToolOutput, ToolError> {
        self.jobs.prune();
        if let Some(doc) = call.writes_doc() {
            self.jobs.check_free(doc)?;
        }
        if self.session.live()
            && matches!(
                call,
                ToolCall::Save(_) | ToolCall::SaveAs(_) | ToolCall::ExportPages(_)
            )
        {
            return self.ask_user(call);
        }
        match call {
            ToolCall::Help { topic } => Ok(ToolOutput::Text(topic.text())),
            ToolCall::Status { job: Some(job) } => self.jobs.status_of(job),
            ToolCall::Status { job: None } => self.jobs.server_status(),
            ToolCall::Wait(args) => self.wait(args),
            ToolCall::Cancel(args) => self.cancel(args),
            ToolCall::RenderPages(args) => self.render_pages(args),
            ToolCall::Batch(call) => self.batch(call),
            ToolCall::ExportPages(args) => self.export_pages(args),
            ToolCall::Feedback(args) => self.feedback.report(args),
            ToolCall::FeedbackList(args) => self.feedback.list(&args),
            ToolCall::OpenDocument(args) => self.session.open_document(args),
            ToolCall::NewDocument(args) => self.session.new_document(args),
            ToolCall::ListDocuments => self.session.list_documents(),
            ToolCall::DocumentInfo(args) => self.session.document_info(args),
            ToolCall::CloseDocument(args) => self.session.close_document(args),
            ToolCall::ListObjects(args) => self.session.list_objects(args),
            ToolCall::GetObject(address) => self.session.get_object(address),
            ToolCall::FindText(args) => self.session.find_text(args),
            ToolCall::GetText(args) => self.session.get_text(args),
            ToolCall::ListImages(args) => self.session.list_images(args),
            ToolCall::GetPdf(args) => self.session.get_pdf(args),
            ToolCall::ExtractImage(args) => self.session.extract_image(args),
            ToolCall::RenderPage(args) => self.session.render_page(args),
            ToolCall::RenderObject(args) => self.session.render_object(args),
            ToolCall::EditText(args) => self.session.edit_text(args),
            ToolCall::MoveObject(args) => self.session.move_object(args),
            ToolCall::SetStyle(args) => self.session.set_style(args),
            ToolCall::SetOpacity(args) => self.session.set_opacity(args),
            ToolCall::DeleteObject(args) => self.session.delete_object(args),
            ToolCall::OcrImage(args) => self.session.ocr_image(args),
            ToolCall::AddText(args) => self.session.add_text(args),
            ToolCall::AddLine(args) => self.session.add_line(args),
            ToolCall::AddRectangle(args) => self.session.add_rectangle(args),
            ToolCall::AddImage(args) => self.session.add_image(args),
            ToolCall::InsertPages(args) => self.session.insert_pages(args),
            ToolCall::ImportPages(args) => self.session.import_pages(args),
            ToolCall::DeletePages(args) => self.session.delete_pages(args),
            ToolCall::DuplicatePage(args) => self.session.duplicate_page(args),
            ToolCall::MovePage(args) => self.session.move_page(args),
            ToolCall::RotatePages(args) => self.session.rotate_pages(args),
            ToolCall::PageSetup(args) => self.session.page_setup(args),
            ToolCall::Layout(args) => self.session.layout(args),
            ToolCall::SetInfo(args) => self.session.set_info(args),
            ToolCall::ListFormFields(args) => self.session.list_form_fields(args),
            ToolCall::FillForm(args) => self.session.fill_form(args),
            ToolCall::Undo(args) => self.session.undo(args),
            ToolCall::Redo(args) => self.session.redo(args),
            ToolCall::History(args) => self.session.history(args),
            ToolCall::Save(args) => self.session.save(args),
            ToolCall::SaveAs(args) => self.session.save_as(args),
            ToolCall::RunAction(_)
            | ToolCall::Screenshot(_)
            | ToolCall::Mouse(_)
            | ToolCall::Key(_)
            | ToolCall::TypeText(_)
            | ToolCall::UiState => Err(ToolError::new(
                ErrorCode::Unavailable,
                "this tool works only in live mode",
                "open PDF Touch+ and start pdftouch-mcp with --live",
            )),
        }
    }
}

/// An incoming JSON-RPC message.
#[derive(Debug, Deserialize)]
struct Incoming {
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

/// Parameters of `tools/call`.
#[derive(Debug, Deserialize)]
struct CallParams {
    name: String,
    #[serde(default)]
    arguments: Option<Value>,
}

/// The protocol methods this server knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Initialize,
    Initialized,
    ToolsList,
    ToolsCall,
    Ping,
}

impl Method {
    fn from_name(name: &str) -> Option<Method> {
        Some(match name {
            "initialize" => Self::Initialize,
            "notifications/initialized" => Self::Initialized,
            "tools/list" => Self::ToolsList,
            "tools/call" => Self::ToolsCall,
            "ping" => Self::Ping,
            _ => return None,
        })
    }
}

fn error_reply(id: Value, error: RpcError, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": error.code(), "message": message}})
        .to_string()
}

pub(crate) fn result_reply(id: Value, result: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

fn error_result(error: &ToolError) -> Value {
    let text = serde_json::to_string(error).unwrap_or_else(|_| String::from("{}"));
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

fn too_big(what: &str, bytes: usize) -> ToolError {
    ToolError::new(
        ErrorCode::LimitExceeded,
        format!("the reply would be {bytes} bytes ({what}); the limit is {MAX_REPLY_BYTES}"),
        "ask for less: fewer pages, a filter (kinds, in_rect); for pictures lower dpi or use jpeg",
    )
}

/// The MIME type of a picture the tools made (PNG or JPEG).
fn mime(picture: &[u8]) -> &'static str {
    if picture.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else {
        "image/png"
    }
}

/// The text next to a picture also says its size in bytes and, when it has a scale, its dpi.
fn with_size(mut meta: Value, picture: &[u8]) -> Value {
    if let Some(fields) = meta.as_object_mut() {
        if let Some(scale) = fields.get("scale").and_then(Value::as_f64) {
            fields.insert(
                "dpi".to_owned(),
                json!((scale * 72.0 * 10.0).round() / 10.0),
            );
        }
        fields.insert("bytes".to_owned(), json!(picture.len()));
    }
    meta
}

pub(crate) fn tool_result(outcome: Result<ToolOutput, ToolError>) -> Value {
    match outcome {
        Ok(ToolOutput::Empty) => json!({"content": []}),
        Ok(ToolOutput::Text(text)) => json!({"content": [{"type": "text", "text": text}]}),
        Ok(ToolOutput::Data(mut data)) => {
            let mut text = data.to_string();
            if text.len() > MAX_REPLY_BYTES {
                return error_result(&too_big("data", text.len()));
            }
            if text.len() >= BIG_REPLY_BYTES
                && let Some(fields) = data.as_object_mut()
                && !fields.contains_key("bytes")
            {
                fields.insert("bytes".to_owned(), json!(text.len()));
                text = data.to_string();
            }
            json!({"content": [{"type": "text", "text": text}], "structuredContent": data})
        }
        Ok(ToolOutput::Image { png, meta }) => {
            let encoded = image::base64(&png);
            if encoded.len() > MAX_REPLY_BYTES {
                return error_result(&too_big("picture", encoded.len()));
            }
            let meta = with_size(meta, &png);
            json!({"content": [
                {"type": "image", "data": encoded, "mimeType": mime(&png)},
                {"type": "text", "text": meta.to_string()}
            ]})
        }
        Ok(ToolOutput::File {
            bytes,
            mime,
            uri,
            meta,
        }) => {
            let encoded = image::base64(&bytes);
            if encoded.len() > MAX_REPLY_BYTES {
                return error_result(&too_big("file", encoded.len()));
            }
            json!({"content": [
                {"type": "resource", "resource": {"uri": uri, "mimeType": mime, "blob": encoded}},
                {"type": "text", "text": meta.to_string()}
            ]})
        }
        Ok(ToolOutput::Pictures { data, pictures }) => {
            let text = data.to_string();
            let mut size = text.len();
            let mut content = vec![json!({"type": "text", "text": text})];
            for (png, meta) in &pictures {
                let encoded = image::base64(png);
                let meta = with_size(meta.clone(), png).to_string();
                size = size
                    .saturating_add(encoded.len())
                    .saturating_add(meta.len());
                if size > MAX_REPLY_BYTES {
                    return error_result(&too_big("pictures", size));
                }
                content.push(json!({"type": "image", "data": encoded, "mimeType": mime(png)}));
                content.push(json!({"type": "text", "text": meta}));
            }
            json!({"content": content, "structuredContent": data})
        }
        Err(error) => error_result(&error),
    }
}

/// Runs a call; a panic inside (a bug, or a PDF no code was written for) becomes an
/// `internal` error and the server goes on.
fn guarded_call(
    server: &mut Server,
    tool: Option<Tool>,
    call: ToolCall,
) -> Result<ToolOutput, ToolError> {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(test)]
        feedback::maybe_panic();
        server.call(call)
    }))
    .unwrap_or_else(|_| {
        Err(ToolError::new(
            ErrorCode::Internal,
            "the tool failed unexpectedly",
            "it is recorded in the feedback list; add details with feedback, the server is still running",
        ))
    });
    // an internal error is our fault: it is recorded without anyone asking
    if let (Some(tool), Err(error)) = (tool, &outcome)
        && error.code == ErrorCode::Internal
    {
        server.feedback.record_internal(tool, error);
    }
    outcome
}

/// Takes `estimate` out of the arguments of a tool that knows it (others keep it, and then
/// fail as an unknown argument). True when it was `true`.
fn take_estimate(tool: Option<Tool>, arguments: &mut Option<Value>) -> bool {
    if !tool.is_some_and(Tool::estimates) {
        return false;
    }
    let Some(fields) = arguments.as_mut().and_then(Value::as_object_mut) else {
        return false;
    };
    match fields.get("estimate") {
        Some(Value::Bool(wanted)) => {
            let wanted = *wanted;
            fields.remove("estimate");
            wanted
        }
        // a wrong type stays, so that parsing names it
        _ => false,
    }
}

/// What `estimate: true` answers: the bytes the reply would have (as sent: pictures in
/// base64) and how many items it carries.
fn estimate_of(output: &ToolOutput) -> Value {
    let items = |data: &Value| -> usize {
        if let Some(total) = data.get("total").and_then(Value::as_u64) {
            return usize::try_from(total).unwrap_or(usize::MAX);
        }
        data.as_object()
            .and_then(|fields| fields.values().find_map(Value::as_array))
            .map_or(1, Vec::len)
    };
    match output {
        ToolOutput::Empty => json!({"bytes": 0, "items": 0}),
        ToolOutput::Text(text) => json!({"bytes": text.len(), "items": 1}),
        ToolOutput::Data(data) => json!({"bytes": data.to_string().len(), "items": items(data)}),
        ToolOutput::Image { png, meta } => {
            let mut answer = json!({"bytes": image::base64_len(png.len()), "items": 1});
            for key in ["width_px", "height_px"] {
                if let (Some(value), Some(fields)) = (meta.get(key), answer.as_object_mut()) {
                    fields.insert(key.to_owned(), value.clone());
                }
            }
            answer
        }
        ToolOutput::File { bytes, .. } => {
            json!({"bytes": image::base64_len(bytes.len()), "items": 1})
        }
        ToolOutput::Pictures { data, pictures } => {
            let bytes = pictures
                .iter()
                .fold(data.to_string().len(), |sum, (png, _)| {
                    sum.saturating_add(image::base64_len(png.len()))
                });
            json!({"bytes": bytes, "items": pictures.len()})
        }
    }
}

/// A reply this big also says its size in a `bytes` field.
pub const BIG_REPLY_BYTES: usize = 4096;

/// The tool list, with the window's command names as the enum of `run_action` when known.
fn tools_with_actions(mut tools: Vec<Value>, actions: &[String]) -> Vec<Value> {
    if actions.is_empty() {
        return tools;
    }
    for tool in &mut tools {
        if tool.get("name").and_then(Value::as_str) == Some(Tool::RunAction.name())
            && let Some(action) = tool.pointer_mut("/inputSchema/properties/action")
            && let Some(fields) = action.as_object_mut()
        {
            fields.insert("enum".to_owned(), json!(actions));
        }
    }
    tools
}

/// Handles one line of input; returns the reply line, or `None` for notifications and blanks.
/// Never panics on bad input. `wait` blocks here until the job ends or the time is up; the
/// stdio loop uses [`handle_line_deferred`] instead.
pub fn handle_line(server: &mut Server, line: &str) -> Option<String> {
    handle(server, line, false)
}

/// Like [`handle_line`], but a `wait` on a running job is parked and answered later by
/// [`pump`], so that the next lines (`status` above all) are answered at once.
pub fn handle_line_deferred(server: &mut Server, line: &str) -> Option<String> {
    handle(server, line, true)
}

/// Does one step of the oldest unfinished job, and returns the answers of parked `wait`s
/// that are due now.
pub fn pump(server: &mut Server) -> Vec<String> {
    server.tick();
    server
        .jobs
        .due_waiters()
        .into_iter()
        .map(|(id, job)| result_reply(id, tool_result(server.jobs.status_of(job))))
        .collect()
}

fn handle(server: &mut Server, line: &str, defer: bool) -> Option<String> {
    // a pipe from PowerShell may start with a byte order mark
    let line = line.trim().trim_start_matches('\u{feff}');
    if line.is_empty() {
        return None;
    }
    let value: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => {
            return Some(error_reply(
                Value::Null,
                RpcError::Parse,
                &error.to_string(),
            ));
        }
    };
    let id_hint = value.get("id").cloned().unwrap_or(Value::Null);
    let incoming: Incoming = match serde_json::from_value(value) {
        Ok(incoming) => incoming,
        Err(error) => {
            return Some(error_reply(
                id_hint,
                RpcError::InvalidRequest,
                &error.to_string(),
            ));
        }
    };
    let Some(method) = Method::from_name(&incoming.method) else {
        // Unknown notifications are ignored; unknown requests get -32601.
        return incoming.id.map(|id| {
            error_reply(
                id,
                RpcError::MethodNotFound,
                &format!("unknown method {:?}", incoming.method),
            )
        });
    };
    if method == Method::Initialized {
        server.initialized = true;
        return None;
    }
    let id = incoming.id?;
    let result = match method {
        Method::Initialize => json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "pdftouch-mcp", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS
        }),
        Method::Ping | Method::Initialized => json!({}),
        Method::ToolsList => {
            let tools: Vec<Value> = Tool::ALL
                .iter()
                .map(|tool| {
                    json!({
                        "name": tool.name(),
                        "description": tool.description(),
                        "inputSchema": tool.input_schema()
                    })
                })
                .collect();
            json!({"tools": tools_with_actions(tools, &server.actions)})
        }
        Method::ToolsCall => {
            let params: CallParams =
                match serde_json::from_value(incoming.params.unwrap_or(Value::Null)) {
                    Ok(params) => params,
                    Err(error) => {
                        return Some(error_reply(id, RpcError::InvalidParams, &error.to_string()));
                    }
                };
            let tool = Tool::from_name(&params.name);
            let mut arguments = params.arguments;
            let estimate = take_estimate(tool, &mut arguments);
            let call = match ToolCall::parse(&params.name, arguments) {
                Ok(call) => call,
                Err(error) => return Some(result_reply(id, tool_result(Err(error)))),
            };
            if server.session.live()
                && let Some(window_call) = call.window_call()
            {
                server.asked.push(ActionRequest {
                    id,
                    call: window_call,
                });
                return None;
            }
            if defer && let ToolCall::Wait(args) = &call {
                match server.jobs.park(id.clone(), args) {
                    Ok(true) => return None,
                    Ok(false) => {}
                    Err(error) => return Some(result_reply(id, tool_result(Err(error)))),
                }
            }
            let outcome = guarded_call(server, tool, call);
            if estimate {
                tool_result(outcome.map(|output| ToolOutput::Data(estimate_of(&output))))
            } else {
                tool_result(outcome)
            }
        }
    };
    Some(result_reply(id, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_rfc_vectors() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(image::base64(plain.as_bytes()), coded);
        }
    }

    #[test]
    fn a_reply_over_the_limit_is_limit_exceeded() {
        let big = Value::String("x".repeat(MAX_REPLY_BYTES + 1));
        let result = tool_result(Ok(ToolOutput::Data(big)));
        assert_eq!(result["isError"], true);
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        assert!(text.contains("limit_exceeded"));
        let image = tool_result(Ok(ToolOutput::Image {
            png: vec![0; MAX_REPLY_BYTES],
            meta: json!({}),
        }));
        assert_eq!(image["isError"], true);
    }
}
