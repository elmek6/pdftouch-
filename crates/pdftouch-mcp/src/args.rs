//! Tool arguments, typed at the edge: a request becomes a [`ToolCall`] at once.

use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::PageSize;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ErrorCode, HelpTopic, Tool, ToolError};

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
    /// `render_page`.
    RenderPage(RenderPageArgs),
    /// `render_object`.
    RenderObject(RenderObjectArgs),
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
        let arguments = arguments.unwrap_or_else(|| json!({}));
        Ok(match tool {
            Tool::Help => ToolCall::Help {
                topic: args::<HelpArgs>(tool, arguments)?.topic.unwrap_or_default(),
            },
            Tool::Status => ToolCall::Status {
                job: args::<StatusArgs>(tool, arguments)?.job,
            },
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
            Tool::RenderPage => ToolCall::RenderPage(args(tool, arguments)?),
            Tool::RenderObject => ToolCall::RenderObject(args(tool, arguments)?),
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
