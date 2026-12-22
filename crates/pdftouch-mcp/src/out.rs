//! What the read tools answer: typed structs, turned into JSON only at the edge.
//!
//! Units are in the field names (`x_pt`, `width_mm`); colours are `[r, g, b]` in 0..1; pages are
//! counted from 1.

use serde::{Deserialize, Serialize};

use crate::args::{KindName, RectPt};

/// A piece of document text, or (with `--redact`) only its SHA-256.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// The text itself; absent when redacted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// SHA-256 of the UTF-8 text, lower-case hex; present only when redacted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_sha256: Option<String>,
}

/// The reply of `open_document`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opened {
    /// The document id.
    pub doc: u64,
    /// How many pages.
    pub pages: usize,
    /// Pages (from 1) whose objects cannot be addressed: shown blank and read-only.
    pub read_only_pages: Vec<usize>,
}

/// One row of `list_documents`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentRow {
    /// The document id.
    pub doc: u64,
    /// The file name, or `Untitled.pdf`.
    pub name: String,
    /// The file the document was opened from, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// How many pages.
    pub pages: usize,
    /// Whether there are unsaved changes.
    pub dirty: bool,
}

/// The reply of `list_documents`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentList {
    /// Open documents, in the order they were opened.
    pub documents: Vec<DocumentRow>,
}

/// The size of one page as it is shown (rotation applied).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRow {
    /// Page, counted from 1.
    pub page: usize,
    /// Displayed width.
    pub width_mm: f64,
    /// Displayed height.
    pub height_mm: f64,
    /// `/Rotate` of the page.
    pub rotation_deg: i64,
    /// Whether the objects of this page can be addressed.
    pub editable: bool,
}

/// Document information fields; empty ones are left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InfoFields {
    /// `/Title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Shown>,
    /// `/Author`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<Shown>,
    /// `/Subject`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Shown>,
    /// `/Keywords`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keywords: Option<Shown>,
    /// `/Producer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<Shown>,
    /// `/Creator`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<Shown>,
}

/// The reply of `document_info`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentDetail {
    /// The document id.
    pub doc: u64,
    /// The file name, or `Untitled.pdf`.
    pub name: String,
    /// How many pages.
    pub pages: usize,
    /// Bumped by every page operation; all object addresses die with it.
    pub epoch: u64,
    /// Whether there are unsaved changes.
    pub dirty: bool,
    /// The information fields.
    pub info: InfoFields,
    /// Every page, with its size.
    pub page_sizes: Vec<PageRow>,
}

/// A colour, red green blue, 0..1.
pub type Colour = [f64; 3];

/// A font as a text object uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontView {
    /// `/BaseFont`, subset prefix included.
    pub name: String,
    /// The size in points.
    pub size_pt: f64,
}

/// One object of a page, as `list_objects` shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectView {
    /// Position in the visible object list (the PDFium index).
    pub index: usize,
    /// What it is.
    pub kind: KindName,
    /// The box PDFium gives it, in page space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<RectPt>,
    /// Placement `[a, b, c, d, e, f]` in page space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<[f64; 6]>,
    /// The fill colour of a text or path object, when it is a plain device colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Colour>,
    /// The stroke colour of a text or path object, when it is a plain device colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Colour>,
    /// Fill opacity, 0..1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    /// The font of a text object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<FontView>,
    /// The text of a text object.
    #[serde(default, flatten)]
    pub text: Option<Shown>,
}

/// The reply of `list_objects`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectList {
    /// The version to put in the object addresses.
    pub page_version: u64,
    /// Whether the objects may be addressed (the interpreter and PDFium agree on them).
    pub editable: bool,
    /// Displayed page width.
    pub width_pt: f64,
    /// Displayed page height.
    pub height_pt: f64,
    /// The objects, in PDFium order.
    pub objects: Vec<ObjectView>,
    /// How many objects matched before `offset`/`limit`.
    pub total: usize,
}

/// The image facts of an image object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageView {
    /// Pixel width.
    pub width_px: i64,
    /// Pixel height.
    pub height_px: i64,
    /// Colour space.
    pub colorspace: String,
    /// Bits per component.
    pub bits_per_component: i64,
    /// Compression.
    pub filter: String,
    /// A stencil mask.
    pub mask: bool,
}

/// The font facts of a text object, beyond name and size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontDetail {
    /// A font program is embedded.
    pub embedded: bool,
    /// The name carries a subset prefix: only some characters can be typed.
    pub subset: bool,
    /// A composite (Type0) font.
    pub composite: bool,
}

/// The reply of `get_object`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectDetail {
    /// What `list_objects` shows.
    #[serde(flatten)]
    pub base: ObjectView,
    /// The page version the answer is for.
    pub page_version: u64,
    /// How a path is painted (`S`, `f`, `B`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<String>,
    /// The line width of a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_width_pt: Option<f64>,
    /// A path that also clips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_clip: Option<bool>,
    /// Text render mode (`Tr`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_mode: Option<i64>,
    /// Character spacing (`Tc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char_space_pt: Option<f64>,
    /// Word spacing (`Tw`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_space_pt: Option<f64>,
    /// Horizontal scaling (`Tz`), percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hscale_percent: Option<f64>,
    /// Text rise (`Ts`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise_pt: Option<f64>,
    /// More about the font of a text object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_detail: Option<FontDetail>,
    /// Image facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageView>,
    /// The unit-space size of a form: its `/BBox`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form_size_pt: Option<[f64; 2]>,
    /// How many clipping paths are in effect.
    pub clips: usize,
}

/// One hit of `find_text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// Page, counted from 1.
    pub page: usize,
    /// The boxes of the line pieces the hit covers, in page space.
    pub rects: Vec<RectPt>,
}

/// One picture of `list_images`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageRow {
    /// The page, from 1.
    pub page: usize,
    /// The page version, for the address.
    pub page_version: u64,
    /// The object index on the page.
    pub index: usize,
    /// Where it is shown (page space, pt), when PDFium drew the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox_pt: Option<RectPt>,
    /// Its own width in pixels.
    pub pixel_width: i64,
    /// Its own height in pixels.
    pub pixel_height: i64,
    /// The colour space family.
    pub colour_space: String,
    /// Bits per colour component.
    pub bits_per_component: i64,
    /// The compression (`DCTDecode` is JPEG).
    pub filter: String,
    /// How many bytes it takes in the file (not for inline images).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoded_bytes: Option<usize>,
    /// An inline image (inside the content stream).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inline: bool,
}

/// The reply of `list_images`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageList {
    /// The pictures, by page and object order.
    pub images: Vec<ImageRow>,
    /// How many before `offset`/`limit`.
    pub total: usize,
    /// Pages whose content could not be read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_pages: Vec<usize>,
}

/// One line of `get_text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    /// The page, from 1.
    pub page: usize,
    /// The line number, from 1, counted over the pages asked for.
    pub line: u64,
    /// The text (or its hash).
    #[serde(flatten)]
    pub shown: Shown,
    /// Only the start of a line longer than `max_chars`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// Where the line is (with `with_boxes`, when PDFium drew the page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox_pt: Option<RectPt>,
}

/// The reply of `get_text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLines {
    /// The lines, in reading order.
    pub lines: Vec<TextLine>,
    /// More lines follow: call again with `from_line` this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
    /// Pages whose content could not be read (no lines from them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_pages: Vec<usize>,
}

/// The reply of `find_text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hits {
    /// The hits, by page and then position.
    pub hits: Vec<Hit>,
    /// How many hits were found before `offset`/`limit` (at most the hit limit).
    pub total: usize,
    /// More hits exist than were returned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// What an image reply says next to the picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PictureMeta {
    /// Picture width.
    pub width_px: usize,
    /// Picture height.
    pub height_px: usize,
    /// Pixels per point actually used (smaller than asked when the limit cut it down).
    pub scale: f64,
    /// The page version the picture shows.
    pub page_version: u64,
    /// For `render_object`: the box of the picture in page space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<RectPt>,
}

/// The reply of an edit tool: only what is new.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edited {
    /// The version of the page after the change (for a dry run: what a real run would give).
    pub page_version: u64,
    /// For the tools that add an object: its index. For `move_object`: the new index, only
    /// when the object had to be drawn again on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// The change was tried and taken back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}

/// What a picture of an edit says next to the PNG: [`Edited`] and the picture's own facts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditedPicture {
    /// The edit.
    #[serde(flatten)]
    pub edited: Edited,
    /// The picture.
    #[serde(flatten)]
    pub picture: PictureMeta,
}

/// The reply of a page tool: every object address is stale now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Epoch {
    /// The new epoch of the document.
    pub epoch: u64,
}

/// The reply of `undo` and `redo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Undone {
    /// The page the step touched, counted from 1.
    pub page: usize,
    /// Its version now.
    pub page_version: u64,
    /// The epoch of the document now.
    pub epoch: u64,
}

/// Who made a step of the undo stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum Author {
    User,
    Ai,
}

/// One step of the undo stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryStep {
    /// Counted from 1, oldest first.
    pub step: usize,
    /// Who did it.
    pub by: Author,
    /// What it was: the tool, and the page.
    pub label: String,
}

/// The reply of `history`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    /// What `undo` can take back, oldest first.
    pub steps: Vec<HistoryStep>,
    /// What `redo` can do again, the next one first.
    pub redo: Vec<HistoryStep>,
}

/// The answer of a tool that started a job: only its id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobStarted {
    /// The job id; ask `status(job)` or `wait(job)`.
    pub job: u64,
}

/// One job in `status()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobRow {
    /// The job id.
    pub job: u64,
    /// The tool that started it.
    pub tool: crate::Tool,
    /// Where it is.
    pub state: crate::JobState,
    /// 0 to 1.
    pub progress: f64,
}

/// `status(job)` and `wait(job)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobDetail {
    /// The job id.
    pub job: u64,
    /// The tool that started it.
    pub tool: crate::Tool,
    /// Where it is.
    pub state: crate::JobState,
    /// 0 to 1.
    pub progress: f64,
    /// Steps done.
    pub step: usize,
    /// Steps in all.
    pub steps: usize,
    /// About how long the rest takes, once a step is done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta_ms: Option<u64>,
    /// For `failed`: what went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<crate::ToolError>,
    /// For `done`: the answer of the tool (pictures follow as images).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
}

/// The answer of `batch`: what each step gave, nothing more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchDone {
    /// The new data of every step, in order.
    pub steps: Vec<serde_json::Value>,
    /// Everything was tried and taken back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}

/// One form field, as `list_form_fields` shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormFieldView {
    /// The name `fill_form` takes.
    pub name: String,
    /// What the field holds.
    pub kind: FormKindName,
    /// The value; empty when unset (or a button that is off).
    pub value: String,
    /// The choices of a list, the on-states of a button.
    pub options: Vec<String>,
    /// The user cannot change it, so `fill_form` refuses it.
    pub read_only: bool,
    /// The most characters a text box takes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
    /// A text box of several lines.
    pub multiline: bool,
    /// A list box that takes several choices: `fill_form` then accepts an array.
    #[serde(default)]
    pub multi_select: bool,
    /// The page of the first widget, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
    /// The first widget on that page, in pt, origin bottom-left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rect: Option<crate::args::RectPt>,
}

/// The kinds of form field on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormKindName {
    /// A text box.
    Text,
    /// A check box.
    CheckBox,
    /// A radio button group.
    RadioButton,
    /// A drop-down list.
    ComboBox,
    /// A list box.
    ListBox,
    /// A push button.
    PushButton,
    /// A signature field.
    Signature,
}

/// The reply of `list_form_fields`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormFieldList {
    /// The fields, in file order.
    pub fields: Vec<FormFieldView>,
    /// How many fields matched before `offset`/`limit`.
    pub total: usize,
}
