//! Tool arguments, typed at the edge: a request becomes a [`ToolCall`] at once.

use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::PageSize;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    ErrorCode, FeedbackArgs, FeedbackListArgs, HelpTopic, KeyArgs, MouseArgs, ScreenshotArgs, Tool,
    ToolError, TypeTextArgs, WindowCall,
};

/// An object kind, as the wire spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum KindName {
    Text,
    Path,
    Image,
    Shading,
    Form,
    Other,
}

impl KindName {
    /// Wire names, for the schemas.
    pub const NAMES: &[&str] = &["text", "path", "image", "shading", "form", "other"];

    /// The kind of the core.
    pub fn kind(self) -> Kind {
        match self {
            Self::Text => Kind::Text,
            Self::Path => Kind::Path,
            Self::Image => Kind::Image,
            Self::Shading => Kind::Shading,
            Self::Form => Kind::Form,
            Self::Other => Kind::Other,
        }
    }

    /// The wire name of a kind of the core.
    pub fn of(kind: Kind) -> Self {
        match kind {
            Kind::Text => Self::Text,
            Kind::Path => Self::Path,
            Kind::Image => Self::Image,
            Kind::Shading => Self::Shading,
            Kind::Form => Self::Form,
            Kind::Other => Self::Other,
        }
    }
}

/// A standard paper size, as the wire spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum SizeName {
    A3,
    A4,
    A5,
    B5,
    Letter,
    Legal,
}

impl SizeName {
    /// Wire names, for the schemas.
    pub const NAMES: &[&str] = &["A3", "A4", "A5", "B5", "Letter", "Legal"];

    /// The paper size of the core.
    pub fn size(self) -> PageSize {
        match self {
            Self::A3 => PageSize::A3,
            Self::A4 => PageSize::A4,
            Self::A5 => PageSize::A5,
            Self::B5 => PageSize::B5,
            Self::Letter => PageSize::Letter,
            Self::Legal => PageSize::Legal,
        }
    }
}

/// A rectangle in page space (PDF user space: points, origin bottom-left).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectPt {
    /// Left edge.
    pub left_pt: f64,
    /// Bottom edge.
    pub bottom_pt: f64,
    /// Right edge.
    pub right_pt: f64,
    /// Top edge.
    pub top_pt: f64,
}

impl RectPt {
    /// From PDFium's `[left, bottom, right, top]`.
    pub fn of(bounds: [f64; 4]) -> Self {
        let [left_pt, bottom_pt, right_pt, top_pt] = bounds;
        Self {
            left_pt,
            bottom_pt,
            right_pt,
            top_pt,
        }
    }

    /// Whether the two rectangles share any area or edge (corners given in either order).
    pub fn touches(&self, other: &RectPt) -> bool {
        let (l1, r1) = (
            self.left_pt.min(self.right_pt),
            self.left_pt.max(self.right_pt),
        );
        let (b1, t1) = (
            self.bottom_pt.min(self.top_pt),
            self.bottom_pt.max(self.top_pt),
        );
        let (l2, r2) = (
            other.left_pt.min(other.right_pt),
            other.left_pt.max(other.right_pt),
        );
        let (b2, t2) = (
            other.bottom_pt.min(other.top_pt),
            other.bottom_pt.max(other.top_pt),
        );
        l1 <= r2 && l2 <= r1 && b1 <= t2 && b2 <= t1
    }
}

/// Arguments of `help`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct HelpArgs {
    #[serde(default)]
    topic: Option<HelpTopic>,
}

/// Arguments of `status`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArgs {
    #[serde(default)]
    job: Option<u64>,
}

/// Arguments of `open_document`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenArgs {
    /// The file; relative paths are read from the first `--root`.
    pub path: String,
    /// The password of a locked file.
    #[serde(default)]
    pub password: Option<String>,
}

/// Arguments of `new_document`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewArgs {
    /// Paper size, portrait.
    pub size: SizeName,
    /// How many empty pages.
    pub pages: u64,
}

/// Arguments of `run_action` (live mode). The name is the window's command list's own
/// (`snake_case` of the `Action`); the window turns it into its enum at once.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunActionArgs {
    /// The command, e.g. `zoom_in`, `next_page`, `theme_dark`.
    pub action: String,
}

/// Arguments of the tools that take only a document.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocArgs {
    /// The document id.
    pub doc: u64,
}

/// Arguments of `close_document`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseArgs {
    /// The document id.
    pub doc: u64,
    /// Close even with unsaved changes.
    #[serde(default)]
    pub discard: bool,
}

/// Arguments of `list_objects`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListObjectsArgs {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
    /// Only these kinds.
    #[serde(default)]
    pub kinds: Option<Vec<KindName>>,
    /// Only objects whose box touches this rectangle.
    #[serde(default)]
    pub in_rect: Option<RectPt>,
    /// Only these fields of each object (`index` and `kind` always come).
    #[serde(default)]
    pub fields: Option<Vec<ObjectField>>,
    /// Skip this many items.
    #[serde(default)]
    pub offset: Option<u64>,
    /// At most this many items.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// The optional fields of an object in `list_objects`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectField {
    /// `index` (always given; accepted for clarity).
    Index,
    /// `kind` (always given; accepted for clarity).
    Kind,
    /// The box.
    Bbox,
    /// The matrix.
    Matrix,
    /// Fill colour.
    Fill,
    /// Stroke colour.
    Stroke,
    /// Opacity.
    Opacity,
    /// Font.
    Font,
    /// Text (or its `sha256`).
    Text,
}

impl ObjectField {
    /// The names, for the schema.
    pub const NAMES: &[&str] = &[
        "index", "kind", "bbox", "matrix", "fill", "stroke", "opacity", "font", "text",
    ];
}

/// Arguments of `list_form_fields`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListFormFieldsArgs {
    /// The document id.
    pub doc: u64,
    /// Only fields on this page (from 1).
    #[serde(default)]
    pub page: Option<u64>,
    /// Only fields without a value.
    #[serde(default)]
    pub only_empty: bool,
    /// Only fields with a value.
    #[serde(default)]
    pub only_filled: bool,
    /// Only fields whose name starts with this.
    #[serde(default)]
    pub name_prefix: Option<String>,
    /// Skip this many items.
    #[serde(default)]
    pub offset: Option<u64>,
    /// At most this many items.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// An object address: `{doc, page, page_version, index}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
    /// The page version from `list_objects`.
    pub page_version: u64,
    /// The object index on the page.
    pub index: u64,
}

/// Arguments of `get_pdf`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetPdfArgs {
    /// The document id.
    pub doc: u64,
    /// Only these pages (counted from 1), as a new file; the whole document when absent.
    #[serde(default)]
    pub pages: Option<Vec<u64>>,
    /// Refuse a bigger file (4 MB when absent).
    #[serde(default)]
    pub max_bytes: Option<u64>,
}

/// Arguments of `list_images`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListImagesArgs {
    /// The document id.
    pub doc: u64,
    /// Only these pages (counted from 1); all when absent.
    #[serde(default)]
    pub pages: Option<Vec<u64>>,
    /// Skip this many items.
    #[serde(default)]
    pub offset: Option<u64>,
    /// At most this many items.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// Arguments of `extract_image`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractImageArgs {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
    /// The page version from `list_images`.
    pub page_version: u64,
    /// The object index on the page.
    pub index: u64,
    /// Longest side in pixels at most.
    #[serde(default)]
    pub max_px: Option<u64>,
    /// Dots per inch of the shown size (100 when absent).
    #[serde(default)]
    pub dpi: Option<f64>,
    /// `png` (default) or `jpeg`.
    #[serde(default)]
    pub format: Option<PictureFormat>,
    /// JPEG quality, 1 to 100.
    #[serde(default)]
    pub quality: Option<u64>,
    /// The stored JPEG itself, or the picture at its own pixel size.
    #[serde(default)]
    pub original: bool,
}

impl ExtractImageArgs {
    /// The address of the object.
    pub fn address(&self) -> Address {
        Address {
            doc: self.doc,
            page: self.page,
            page_version: self.page_version,
            index: self.index,
        }
    }
}

/// Arguments of `get_text`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GetTextArgs {
    /// The document id.
    pub doc: u64,
    /// Only these pages (counted from 1); all when absent.
    #[serde(default)]
    pub pages: Option<Vec<u64>>,
    /// The first line to give (from 1, counted over the pages asked for).
    #[serde(default)]
    pub from_line: Option<u64>,
    /// The last line to give.
    #[serde(default)]
    pub to_line: Option<u64>,
    /// At most this many characters of text.
    #[serde(default)]
    pub max_chars: Option<u64>,
    /// Each line also says where it is.
    #[serde(default)]
    pub with_boxes: bool,
}

/// Arguments of `find_text`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindArgs {
    /// The document id.
    pub doc: u64,
    /// What to look for.
    pub query: String,
    /// The query is a regular expression.
    #[serde(default)]
    pub regex: bool,
    /// Letter case matters.
    #[serde(default)]
    pub case: bool,
    /// A match may not touch a letter, digit or `_` on either side.
    #[serde(default)]
    pub whole_word: bool,
    /// Only these pages (counted from 1); all when absent.
    #[serde(default)]
    pub pages: Option<Vec<u64>>,
    /// Skip this many items.
    #[serde(default)]
    pub offset: Option<u64>,
    /// At most this many items.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// Arguments of `render_page`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderPageArgs {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
    /// Pixels per point.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Longest side in pixels at most.
    #[serde(default)]
    pub max_px: Option<u64>,
    /// Dots per inch instead of `scale` (not both).
    #[serde(default)]
    pub dpi: Option<f64>,
    /// `png` (default) or `jpeg`.
    #[serde(default)]
    pub format: Option<PictureFormat>,
    /// JPEG quality, 1 to 100 (85 when absent).
    #[serde(default)]
    pub quality: Option<u64>,
    /// Only this part of the page (page space).
    #[serde(default)]
    pub clip: Option<ClipPt>,
}

/// The picture formats of the `render_*` tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PictureFormat {
    /// Lossless, the default.
    Png,
    /// Smaller for scans and photos; no transparency.
    Jpeg,
}

/// A part of a page: its bottom-left corner and its size, in points.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPt {
    /// Left edge.
    pub x_pt: f64,
    /// Bottom edge.
    pub y_pt: f64,
    /// Width.
    pub width_pt: f64,
    /// Height.
    pub height_pt: f64,
}

/// Arguments of `render_object`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderObjectArgs {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
    /// The page version from `list_objects`.
    pub page_version: u64,
    /// The object index on the page.
    pub index: u64,
    /// Pixels per point.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Longest side in pixels at most.
    #[serde(default)]
    pub max_px: Option<u64>,
    /// Dots per inch instead of `scale` (not both).
    #[serde(default)]
    pub dpi: Option<f64>,
    /// `png` (default) or `jpeg`.
    #[serde(default)]
    pub format: Option<PictureFormat>,
    /// JPEG quality, 1 to 100 (85 when absent).
    #[serde(default)]
    pub quality: Option<u64>,
}

impl RenderObjectArgs {
    /// The address of the object.
    pub fn address(&self) -> Address {
        Address {
            doc: self.doc,
            page: self.page,
            page_version: self.page_version,
            index: self.index,
        }
    }
}

/// A colour as `[r, g, b]`, each 0..1.
pub type ColourArg = [f64; 3];

/// A point in page space (points, origin bottom-left).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointPt {
    /// Horizontal.
    pub x_pt: f64,
    /// Vertical, upwards.
    pub y_pt: f64,
}

/// What stays fixed when a page changes size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum AnchorName {
    #[default]
    TopLeft,
    Center,
    BottomLeft,
}

impl AnchorName {
    /// Wire names, for the schemas.
    pub const NAMES: &[&str] = &["top_left", "center", "bottom_left"];

    /// The anchor of the core.
    pub fn anchor(self) -> pdftouch_core::pagerange::Anchor {
        use pdftouch_core::pagerange::Anchor;
        match self {
            Self::TopLeft => Anchor::TopLeft,
            Self::Center => Anchor::Center,
            Self::BottomLeft => Anchor::BottomLeft,
        }
    }
}

/// What an edit tool does besides editing: a trial run, and a picture of the result.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TryOut {
    /// Do it, answer, take it back.
    pub dry_run: bool,
    /// Answer with a PNG of the page after the change.
    pub render: bool,
    /// Pixels per point of that picture.
    pub scale: Option<f64>,
}

/// Defines the arguments of a tool that changes one object: the address, the trial switches and
/// the tool's own fields.
macro_rules! object_args {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            /// The document id.
            pub doc: u64,
            /// Page, counted from 1.
            pub page: u64,
            /// The page version from `list_objects`.
            pub page_version: u64,
            /// The object index on the page.
            pub index: u64,
            /// Do it, answer, take it back.
            #[serde(default)]
            pub dry_run: bool,
            /// Answer with a picture of the page after the change.
            #[serde(default)]
            pub render: bool,
            /// Pixels per point of that picture.
            #[serde(default)]
            pub scale: Option<f64>,
            $($(#[$fmeta])* pub $field: $ty,)*
        }

        impl $name {
            /// The address of the object.
            pub fn address(&self) -> Address {
                Address {
                    doc: self.doc,
                    page: self.page,
                    page_version: self.page_version,
                    index: self.index,
                }
            }

            /// The trial switches.
            pub fn trial(&self) -> TryOut {
                TryOut { dry_run: self.dry_run, render: self.render, scale: self.scale }
            }
        }
    };
}

/// Defines the arguments of a tool that adds an object to a page.
macro_rules! add_args {
    ($(#[$meta:meta])* $name:ident { $($(#[$fmeta:meta])* $field:ident : $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            /// The document id.
            pub doc: u64,
            /// Page, counted from 1.
            pub page: u64,
            /// Do it, answer, take it back.
            #[serde(default)]
            pub dry_run: bool,
            /// Answer with a picture of the page after the change.
            #[serde(default)]
            pub render: bool,
            /// Pixels per point of that picture.
            #[serde(default)]
            pub scale: Option<f64>,
            $($(#[$fmeta])* pub $field: $ty,)*
        }

        impl $name {
            /// The trial switches.
            pub fn trial(&self) -> TryOut {
                TryOut { dry_run: self.dry_run, render: self.render, scale: self.scale }
            }
        }
    };
}

object_args!(
    /// Arguments of `edit_text`.
    EditTextArgs {
        /// The new text.
        text: String,
    }
);

object_args!(
    /// Arguments of `move_object`: either `dx_pt`/`dy_pt`, or `matrix`.
    MoveArgs {
        /// Move right by this much.
        #[serde(default)]
        dx_pt: Option<f64>,
        /// Move up by this much.
        #[serde(default)]
        dy_pt: Option<f64>,
        /// A page-space matrix `[a, b, c, d, e, f]` applied to the object.
        #[serde(default)]
        matrix: Option<[f64; 6]>,
    }
);

object_args!(
    /// Arguments of `set_style`.
    StyleArgs {
        /// New fill colour.
        #[serde(default)]
        fill: Option<ColourArg>,
        /// New stroke colour.
        #[serde(default)]
        stroke: Option<ColourArg>,
        /// New line width (paths only).
        #[serde(default)]
        line_width_pt: Option<f64>,
    }
);

object_args!(
    /// Arguments of `set_opacity`.
    OpacityArgs {
        /// 0 (invisible) to 1 (solid).
        alpha: f64,
    }
);

object_args!(
    /// Arguments of `delete_object`.
    DeleteObjectArgs {}
);

object_args!(
    /// Arguments of `ocr_image`.
    OcrImageArgs {
        /// Write the text as unpainted, searchable text (`3 Tr`) instead of visible text.
        #[serde(default)]
        invisible: bool,
        /// A TrueType file below a `--root` folder, or the name of an installed font;
        /// Arial when absent.
        #[serde(default)]
        font: Option<String>,
    }
);

add_args!(
    /// Arguments of `add_text`.
    AddTextArgs {
        /// Where the baseline of the first line starts.
        x_pt: f64,
        /// Where the baseline of the first line starts.
        y_pt: f64,
        /// The text; lines are separated by newlines.
        text: String,
        /// A TrueType file below a `--root` folder, or the name of an installed font.
        font: String,
        /// The face inside a font collection (`.ttc`); 0 otherwise.
        #[serde(default)]
        font_face: Option<u64>,
        /// Font size.
        size_pt: f64,
        /// Text colour; black when absent.
        #[serde(default)]
        colour: Option<ColourArg>,
    }
);

add_args!(
    /// Arguments of `add_line`.
    AddLineArgs {
        /// One end.
        from: PointPt,
        /// The other end.
        to: PointPt,
        /// Line colour; black when absent.
        #[serde(default)]
        stroke: Option<ColourArg>,
        /// Line width; 1 when absent.
        #[serde(default)]
        width_pt: Option<f64>,
    }
);

add_args!(
    /// Arguments of `add_rectangle`.
    AddRectangleArgs {
        /// Two opposite corners.
        rect: RectPt,
        /// Outline colour. Black when neither `stroke` nor `fill` is given.
        #[serde(default)]
        stroke: Option<ColourArg>,
        /// Interior colour; none when absent.
        #[serde(default)]
        fill: Option<ColourArg>,
        /// Outline width; 1 when absent.
        #[serde(default)]
        width_pt: Option<f64>,
    }
);

add_args!(
    /// Arguments of `add_image`.
    AddImageArgs {
        /// A PNG or JPEG file below a `--root` folder (or `data`).
        #[serde(default)]
        path: Option<String>,
        /// The PNG or JPEG bytes themselves, base64 (or `path`).
        #[serde(default)]
        data: Option<String>,
        /// The picture is fitted into this box, as the reader sees it.
        rect: RectPt,
    }
);

/// Arguments of `insert_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertPagesArgs {
    /// The document id.
    pub doc: u64,
    /// The first new page gets this number (1 to page count + 1).
    pub at: u64,
    /// Paper size, portrait.
    pub size: SizeName,
    /// How many empty pages.
    pub count: u64,
}

/// Arguments of `import_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportPagesArgs {
    /// The document id.
    pub doc: u64,
    /// The first imported page gets this number (1 to page count + 1).
    pub at: u64,
    /// A PDF below a `--root` folder.
    pub path: String,
    /// Pages of that file (from 1); all when absent.
    #[serde(default)]
    pub pages: Option<Vec<u64>>,
    /// The password of a locked file.
    #[serde(default)]
    pub password: Option<String>,
}

/// Arguments of `delete_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagesArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
}

/// Arguments of `duplicate_page`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageArgs {
    /// The document id.
    pub doc: u64,
    /// Page, counted from 1.
    pub page: u64,
}

/// Arguments of `move_page`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovePageArgs {
    /// The document id.
    pub doc: u64,
    /// The page to move, counted from 1.
    pub page: u64,
    /// The number it has afterwards.
    pub to: u64,
}

/// Arguments of `rotate_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotateArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
    /// Turn clockwise by this many degrees (a multiple of 90, may be negative).
    pub degrees: i64,
}

/// Arguments of `page_setup`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageSetupArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
    /// New displayed width (both sizes or none).
    #[serde(default)]
    pub width_mm: Option<f64>,
    /// New displayed height.
    #[serde(default)]
    pub height_mm: Option<f64>,
    /// New `/Rotate`: 0, 90, 180 or 270.
    #[serde(default)]
    pub rotation_deg: Option<i64>,
    /// What stays fixed; top_left when absent.
    #[serde(default)]
    pub anchor: AnchorName,
    /// Scale the old content into the new size instead of keeping its place.
    #[serde(default)]
    pub fit: bool,
}

/// Arguments of `layout`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
    /// The page box.
    pub media: RectPt,
    /// The content box; the page box when absent.
    #[serde(default)]
    pub crop: Option<RectPt>,
    /// `/Rotate`: 0, 90, 180 or 270.
    #[serde(default)]
    pub rotation_deg: i64,
}

/// Arguments of `set_info`: a field left out stays; an empty text removes the field.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetInfoArgs {
    /// The document id.
    pub doc: u64,
    /// Which fields to set.
    pub fields: InfoArgs,
}

/// The information fields of `set_info`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InfoArgs {
    /// `/Title`.
    #[serde(default)]
    pub title: Option<String>,
    /// `/Author`.
    #[serde(default)]
    pub author: Option<String>,
    /// `/Subject`.
    #[serde(default)]
    pub subject: Option<String>,
    /// `/Keywords`.
    #[serde(default)]
    pub keywords: Option<String>,
    /// `/Producer`.
    #[serde(default)]
    pub producer: Option<String>,
    /// `/Creator`.
    #[serde(default)]
    pub creator: Option<String>,
}

/// Arguments of `fill_form`: field name to answer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FillFormArgs {
    /// The document id.
    pub doc: u64,
    /// Field name (as `list_form_fields` gives it) to answer.
    pub values: std::collections::BTreeMap<String, FieldAnswer>,
}

/// An answer on the wire: `true`/`false` for a check box, text for the rest, an array of
/// texts for a multi-select list box.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum FieldAnswer {
    /// On or off.
    Checked(bool),
    /// Text, a choice, or the on-state of a radio button.
    Text(String),
    /// Several choices of a multi-select list box.
    List(Vec<String>),
}

/// Arguments of `save_as`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveAsArgs {
    /// The document id.
    pub doc: u64,
    /// The file to write, below a `--root` folder.
    pub path: String,
    /// Replace the file when it exists.
    #[serde(default)]
    pub overwrite: bool,
}

/// Arguments of `export_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
    /// The file to write, below a `--root` folder.
    pub path: String,
    /// Replace the file when it exists.
    #[serde(default)]
    pub overwrite: bool,
}

/// Arguments of `wait`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitArgs {
    /// The job id.
    pub job: u64,
    /// How long to wait at most, in milliseconds (at most [`MAX_WAIT_MS`]).
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

/// Arguments of `cancel`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobArgs {
    /// The job id.
    pub job: u64,
}

/// Arguments of `render_pages`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderPagesArgs {
    /// The document id.
    pub doc: u64,
    /// Pages, counted from 1.
    pub pages: Vec<u64>,
    /// Pixels per point.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Longest side in pixels at most.
    #[serde(default)]
    pub max_px: Option<u64>,
    /// Dots per inch instead of `scale` (not both).
    #[serde(default)]
    pub dpi: Option<f64>,
    /// `png` (default) or `jpeg`.
    #[serde(default)]
    pub format: Option<PictureFormat>,
    /// JPEG quality, 1 to 100 (85 when absent).
    #[serde(default)]
    pub quality: Option<u64>,
}

/// `wait` waits at most this long.
pub const MAX_WAIT_MS: u64 = 60_000;
/// `wait` without `timeout_ms` waits this long.
pub const DEFAULT_WAIT_MS: u64 = 30_000;
/// A batch has at most this many steps (principle 3).
pub const MAX_BATCH_STEPS: usize = 1000;

/// One step of `batch` as it arrives: a tool name and its arguments.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    tool: String,
    #[serde(default)]
    args: Option<Value>,
}

/// Arguments of `batch` as they arrive.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBatch {
    doc: u64,
    steps: Vec<RawStep>,
    #[serde(default)]
    dry_run: bool,
}

/// `batch`: the steps, each already a typed editing call on the same document.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchCall {
    /// The document id.
    pub doc: u64,
    /// The steps, in order.
    pub steps: Vec<ToolCall>,
    /// Do it all, answer, take it all back.
    pub dry_run: bool,
}

/// The tools that may be a step of `batch`: the editing tools; nothing that writes files,
/// opens or closes documents, undoes, waits, or is a batch itself.
pub const BATCH_TOOLS: &[Tool] = &[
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
    Tool::FillForm,
];

impl BatchCall {
    fn parse(arguments: Value) -> Result<BatchCall, ToolError> {
        let raw: RawBatch = args(Tool::Batch, arguments)?;
        if raw.steps.is_empty() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "steps is empty",
                "give at least one step {tool, args}",
            ));
        }
        if raw.steps.len() > MAX_BATCH_STEPS {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!(
                    "{} steps; a batch has at most {MAX_BATCH_STEPS}",
                    raw.steps.len()
                ),
                "split the work into several batches",
            ));
        }
        let mut steps = Vec::with_capacity(raw.steps.len());
        for (number, step) in (1..).zip(raw.steps) {
            let at = |error: ToolError| error.at_step(number);
            let tool = Tool::from_name(&step.tool)
                .filter(|tool| BATCH_TOOLS.contains(tool))
                .ok_or_else(|| {
                    at(ToolError::new(
                        ErrorCode::InvalidArgument,
                        format!("step {number}: {:?} cannot be a step of a batch", step.tool),
                        "only editing tools (objects, pages, set_info) can be steps; save, export, open, close, undo, batch and async tools cannot",
                    ))
                })?;
            let mut arguments = step.args.unwrap_or_else(|| json!({}));
            let Some(fields) = arguments.as_object_mut() else {
                return Err(at(ToolError::new(
                    ErrorCode::InvalidArgument,
                    format!("step {number}: args must be an object"),
                    "for example {\"tool\": \"delete_pages\", \"args\": {\"pages\": [2]}}",
                )));
            };
            match fields.get("doc").map(Value::as_u64) {
                None => {
                    fields.insert("doc".to_owned(), json!(raw.doc));
                }
                Some(Some(doc)) if doc == raw.doc => {}
                Some(_) => {
                    return Err(at(ToolError::new(
                        ErrorCode::InvalidArgument,
                        format!("step {number}: every step works on doc {}", raw.doc),
                        "leave doc out of the steps",
                    )));
                }
            }
            let call = ToolCall::parse_tool(tool, arguments).map_err(at)?;
            if call
                .trial()
                .is_some_and(|trial| trial.dry_run || trial.render)
            {
                return Err(at(ToolError::new(
                    ErrorCode::InvalidArgument,
                    format!("step {number}: dry_run and render belong to the batch, not to a step"),
                    "give dry_run: true to the batch itself",
                )));
            }
            steps.push(call);
        }
        Ok(BatchCall {
            doc: raw.doc,
            steps,
            dry_run: raw.dry_run,
        })
    }
}

/// A tool call, typed at the edge.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolCall {
    /// `help(topic)`.
    Help {
        /// The topic, overview when absent.
        topic: HelpTopic,
    },
    /// `status(job?)`.
    Status {
        /// One job, or the whole server.
        job: Option<u64>,
    },
    /// `wait(job, timeout_ms?)`.
    Wait(WaitArgs),
    /// `cancel(job)`.
    Cancel(JobArgs),
    /// `render_pages`.
    RenderPages(RenderPagesArgs),
    /// `batch`.
    Batch(BatchCall),
    /// `open_document`.
    OpenDocument(OpenArgs),
    /// `new_document`.
    NewDocument(NewArgs),
    /// `list_documents`.
    ListDocuments,
    /// `document_info`.
    DocumentInfo(DocArgs),
    /// `close_document`.
    CloseDocument(CloseArgs),
    /// `list_objects`.
    ListObjects(ListObjectsArgs),
    /// `get_object`.
    GetObject(Address),
    /// `find_text`.
    FindText(FindArgs),
    /// `get_text`.
    GetText(GetTextArgs),
    /// `list_images`.
    ListImages(ListImagesArgs),
    /// `get_pdf`.
    GetPdf(GetPdfArgs),
    /// `extract_image`.
    ExtractImage(ExtractImageArgs),
    /// `render_page`.
    RenderPage(RenderPageArgs),
    /// `render_object`.
    RenderObject(RenderObjectArgs),
    /// `edit_text`.
    EditText(EditTextArgs),
    /// `move_object`.
    MoveObject(MoveArgs),
    /// `set_style`.
    SetStyle(StyleArgs),
    /// `set_opacity`.
    SetOpacity(OpacityArgs),
    /// `delete_object`.
    DeleteObject(DeleteObjectArgs),
    /// `ocr_image`.
    OcrImage(OcrImageArgs),
    /// `add_text`.
    AddText(AddTextArgs),
    /// `add_line`.
    AddLine(AddLineArgs),
    /// `add_rectangle`.
    AddRectangle(AddRectangleArgs),
    /// `add_image`.
    AddImage(AddImageArgs),
    /// `insert_pages`.
    InsertPages(InsertPagesArgs),
    /// `import_pages`.
    ImportPages(ImportPagesArgs),
    /// `delete_pages`.
    DeletePages(PagesArgs),
    /// `duplicate_page`.
    DuplicatePage(PageArgs),
    /// `move_page`.
    MovePage(MovePageArgs),
    /// `rotate_pages`.
    RotatePages(RotateArgs),
    /// `page_setup`.
    PageSetup(PageSetupArgs),
    /// `layout`.
    Layout(LayoutArgs),
    /// `set_info`.
    SetInfo(SetInfoArgs),
    /// `list_form_fields`.
    ListFormFields(ListFormFieldsArgs),
    /// `fill_form`.
    FillForm(FillFormArgs),
    /// `undo`.
    Undo(DocArgs),
    /// `redo`.
    Redo(DocArgs),
    /// `history`.
    History(DocArgs),
    /// `save`.
    Save(DocArgs),
    /// `save_as`.
    SaveAs(SaveAsArgs),
    /// `export_pages`.
    ExportPages(ExportArgs),
    /// `feedback`.
    Feedback(FeedbackArgs),
    /// `feedback_list`.
    FeedbackList(FeedbackListArgs),
    /// `run_action` (live mode).
    RunAction(RunActionArgs),
    /// `screenshot` (live mode).
    Screenshot(ScreenshotArgs),
    /// `mouse` (live mode).
    Mouse(MouseArgs),
    /// `key` (live mode).
    Key(KeyArgs),
    /// `type_text` (live mode).
    TypeText(TypeTextArgs),
    /// `ui_state` (live mode).
    UiState,
}

impl ToolCall {
    /// Parses `name` + `arguments` into a typed call.
    pub fn parse(name: &str, arguments: Option<Value>) -> Result<ToolCall, ToolError> {
        let tool = Tool::from_name(name).ok_or_else(|| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("no tool named {name:?}"),
                "call tools/list or help()",
            )
        })?;
        Self::parse_tool(tool, arguments.unwrap_or_else(|| json!({})))
    }

    fn parse_tool(tool: Tool, arguments: Value) -> Result<ToolCall, ToolError> {
        Ok(match tool {
            Tool::Help => ToolCall::Help {
                topic: args::<HelpArgs>(tool, arguments)?.topic.unwrap_or_default(),
            },
            Tool::Status => ToolCall::Status {
                job: args::<StatusArgs>(tool, arguments)?.job,
            },
            Tool::Wait => ToolCall::Wait(args(tool, arguments)?),
            Tool::Cancel => ToolCall::Cancel(args(tool, arguments)?),
            Tool::RenderPages => ToolCall::RenderPages(args(tool, arguments)?),
            Tool::Batch => ToolCall::Batch(BatchCall::parse(arguments)?),
            Tool::OpenDocument => ToolCall::OpenDocument(args(tool, arguments)?),
            Tool::NewDocument => ToolCall::NewDocument(args(tool, arguments)?),
            Tool::ListDocuments => {
                args::<NoArgs>(tool, arguments)?;
                ToolCall::ListDocuments
            }
            Tool::DocumentInfo => ToolCall::DocumentInfo(args(tool, arguments)?),
            Tool::CloseDocument => ToolCall::CloseDocument(args(tool, arguments)?),
            Tool::ListObjects => ToolCall::ListObjects(args(tool, arguments)?),
            Tool::GetObject => ToolCall::GetObject(args(tool, arguments)?),
            Tool::FindText => ToolCall::FindText(args(tool, arguments)?),
            Tool::GetText => ToolCall::GetText(args(tool, arguments)?),
            Tool::ListImages => ToolCall::ListImages(args(tool, arguments)?),
            Tool::GetPdf => ToolCall::GetPdf(args(tool, arguments)?),
            Tool::ExtractImage => ToolCall::ExtractImage(args(tool, arguments)?),
            Tool::RenderPage => ToolCall::RenderPage(args(tool, arguments)?),
            Tool::RenderObject => ToolCall::RenderObject(args(tool, arguments)?),
            Tool::EditText => ToolCall::EditText(args(tool, arguments)?),
            Tool::MoveObject => ToolCall::MoveObject(args(tool, arguments)?),
            Tool::SetStyle => ToolCall::SetStyle(args(tool, arguments)?),
            Tool::SetOpacity => ToolCall::SetOpacity(args(tool, arguments)?),
            Tool::DeleteObject => ToolCall::DeleteObject(args(tool, arguments)?),
            Tool::OcrImage => ToolCall::OcrImage(args(tool, arguments)?),
            Tool::AddText => ToolCall::AddText(args(tool, arguments)?),
            Tool::AddLine => ToolCall::AddLine(args(tool, arguments)?),
            Tool::AddRectangle => ToolCall::AddRectangle(args(tool, arguments)?),
            Tool::AddImage => ToolCall::AddImage(args(tool, arguments)?),
            Tool::InsertPages => ToolCall::InsertPages(args(tool, arguments)?),
            Tool::ImportPages => ToolCall::ImportPages(args(tool, arguments)?),
            Tool::DeletePages => ToolCall::DeletePages(args(tool, arguments)?),
            Tool::DuplicatePage => ToolCall::DuplicatePage(args(tool, arguments)?),
            Tool::MovePage => ToolCall::MovePage(args(tool, arguments)?),
            Tool::RotatePages => ToolCall::RotatePages(args(tool, arguments)?),
            Tool::PageSetup => ToolCall::PageSetup(args(tool, arguments)?),
            Tool::Layout => ToolCall::Layout(args(tool, arguments)?),
            Tool::SetInfo => ToolCall::SetInfo(args(tool, arguments)?),
            Tool::ListFormFields => ToolCall::ListFormFields(args(tool, arguments)?),
            Tool::FillForm => ToolCall::FillForm(args(tool, arguments)?),
            Tool::Undo => ToolCall::Undo(args(tool, arguments)?),
            Tool::Redo => ToolCall::Redo(args(tool, arguments)?),
            Tool::History => ToolCall::History(args(tool, arguments)?),
            Tool::Save => ToolCall::Save(args(tool, arguments)?),
            Tool::SaveAs => ToolCall::SaveAs(args(tool, arguments)?),
            Tool::ExportPages => ToolCall::ExportPages(args(tool, arguments)?),
            Tool::Feedback => ToolCall::Feedback(args(tool, arguments)?),
            Tool::FeedbackList => ToolCall::FeedbackList(args(tool, arguments)?),
            Tool::RunAction => ToolCall::RunAction(args(tool, arguments)?),
            Tool::Screenshot => ToolCall::Screenshot(args(tool, arguments)?),
            Tool::Mouse => ToolCall::Mouse(args(tool, arguments)?),
            Tool::Key => ToolCall::Key(args(tool, arguments)?),
            Tool::TypeText => ToolCall::TypeText(args(tool, arguments)?),
            Tool::UiState => {
                args::<NoArgs>(tool, arguments)?;
                ToolCall::UiState
            }
        })
    }
}

impl ToolCall {
    /// The call as the window carries it out, for the tools only the window answers.
    pub fn window_call(&self) -> Option<WindowCall> {
        Some(match self {
            Self::RunAction(a) => WindowCall::RunAction(a.action.clone()),
            Self::Screenshot(a) => WindowCall::Screenshot(a.clone()),
            Self::Mouse(a) => WindowCall::Mouse(a.clone()),
            Self::Key(a) => WindowCall::Key(a.clone()),
            Self::TypeText(a) => WindowCall::TypeText(a.clone()),
            Self::UiState => WindowCall::UiState,
            _ => return None,
        })
    }

    /// The trial switches of an object tool; `None` for the others.
    pub fn trial(&self) -> Option<TryOut> {
        Some(match self {
            Self::EditText(a) => a.trial(),
            Self::MoveObject(a) => a.trial(),
            Self::SetStyle(a) => a.trial(),
            Self::SetOpacity(a) => a.trial(),
            Self::DeleteObject(a) => a.trial(),
            Self::OcrImage(a) => a.trial(),
            Self::AddText(a) => a.trial(),
            Self::AddLine(a) => a.trial(),
            Self::AddRectangle(a) => a.trial(),
            Self::AddImage(a) => a.trial(),
            _ => return None,
        })
    }

    /// The object address of a tool that changes one object: document, page and the page
    /// version, which a batch may bring up to date.
    pub(crate) fn address_mut(&mut self) -> Option<(u64, u64, &mut u64)> {
        Some(match self {
            Self::EditText(a) => (a.doc, a.page, &mut a.page_version),
            Self::MoveObject(a) => (a.doc, a.page, &mut a.page_version),
            Self::SetStyle(a) => (a.doc, a.page, &mut a.page_version),
            Self::SetOpacity(a) => (a.doc, a.page, &mut a.page_version),
            Self::DeleteObject(a) => (a.doc, a.page, &mut a.page_version),
            Self::OcrImage(a) => (a.doc, a.page, &mut a.page_version),
            _ => return None,
        })
    }

    /// The document this call changes (or closes), if any: such a call is `busy` while a
    /// job works on that document.
    pub fn writes_doc(&self) -> Option<u64> {
        Some(match self {
            Self::EditText(a) => a.doc,
            Self::MoveObject(a) => a.doc,
            Self::SetStyle(a) => a.doc,
            Self::SetOpacity(a) => a.doc,
            Self::DeleteObject(a) => a.doc,
            Self::OcrImage(a) => a.doc,
            Self::AddText(a) => a.doc,
            Self::AddLine(a) => a.doc,
            Self::AddRectangle(a) => a.doc,
            Self::AddImage(a) => a.doc,
            Self::InsertPages(a) => a.doc,
            Self::ImportPages(a) => a.doc,
            Self::DeletePages(a) => a.doc,
            Self::DuplicatePage(a) => a.doc,
            Self::MovePage(a) => a.doc,
            Self::RotatePages(a) => a.doc,
            Self::PageSetup(a) => a.doc,
            Self::Layout(a) => a.doc,
            Self::SetInfo(a) => a.doc,
            Self::FillForm(a) => a.doc,
            Self::Undo(a) | Self::Redo(a) | Self::Save(a) => a.doc,
            Self::SaveAs(a) => a.doc,
            Self::CloseDocument(a) => a.doc,
            Self::Batch(a) => a.doc,
            _ => return None,
        })
    }
}

/// A tool without arguments.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

fn args<T: DeserializeOwned>(tool: Tool, arguments: Value) -> Result<T, ToolError> {
    serde_json::from_value(arguments).map_err(|error| {
        ToolError::new(
            ErrorCode::InvalidArgument,
            format!("bad arguments for {}: {error}", tool.name()),
            "see the input schema of the tool in tools/list",
        )
    })
}
