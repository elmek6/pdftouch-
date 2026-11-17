//! PDF Touch+ MCP server: JSON-RPC 2.0 over stdio, one JSON message per line.
//!
//! JSON lives only at the edge: a request becomes a typed [`ToolCall`] at once, and replies are
//! built from typed structs. The tool list (`tools/list`) and the dispatch both come from
//! [`Tool::ALL`], so they cannot drift apart. A new tool is added in three places together:
//! [`Tool`] (name, description, schema), [`ToolCall`] (arguments) and [`Server::call`].
//! See `docs/MCP.md`.

mod args;
mod image;
mod out;
mod render;
mod session;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use args::{
    Address, CloseArgs, DocArgs, FindArgs, KindName, ListObjectsArgs, NewArgs, OpenArgs, RectPt,
    RenderObjectArgs, RenderPageArgs, SizeName, ToolCall,
};
pub use out::*;
pub use session::{
    Config, MAX_FILE_BYTES, MAX_HITS_TOTAL, MAX_NEW_PAGES, MAX_RENDER_PX, MAX_REPLY_BYTES, Session,
    fit_scale, page_index, page_number, wire_version,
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
}

impl ToolError {
    pub(crate) fn new(
        code: ErrorCode,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            hint: hint.into(),
            retryable: false,
            current_page_version: None,
        }
    }

    pub(crate) fn retryable(mut self) -> Self {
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
    /// `render_page(doc, page, scale?, max_px?)`.
    RenderPage,
    /// `render_object(doc, page, page_version, index, scale?)`.
    RenderObject,
}

impl Tool {
    /// All tools, in the order of `tools/list`.
    pub const ALL: &[Tool] = &[
        Tool::Help,
        Tool::Status,
        Tool::OpenDocument,
        Tool::NewDocument,
        Tool::ListDocuments,
        Tool::DocumentInfo,
        Tool::CloseDocument,
        Tool::ListObjects,
        Tool::GetObject,
        Tool::FindText,
        Tool::RenderPage,
        Tool::RenderObject,
    ];

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Help => "help",
            Self::Status => "status",
            Self::OpenDocument => "open_document",
            Self::NewDocument => "new_document",
            Self::ListDocuments => "list_documents",
            Self::DocumentInfo => "document_info",
            Self::CloseDocument => "close_document",
            Self::ListObjects => "list_objects",
            Self::GetObject => "get_object",
            Self::FindText => "find_text",
            Self::RenderPage => "render_page",
            Self::RenderObject => "render_object",
        }
    }

    /// The description shown to the model.
    pub fn description(self) -> &'static str {
        match self {
            Self::Help => {
                "Explain the server. topic: overview (default), addressing, files, async, errors, feedback."
            }
            Self::Status => {
                "What the server is doing: busy flag, jobs, and what it waits for. With job: that job's state."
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
                "List the visible objects of a page in PDFium order: index, kind, bbox (page space, pt, origin bottom-left), matrix, fill/stroke [r,g,b] 0..1, opacity, font, text. Returns page_version for addressing. editable:false means the page is read-only. kinds and in_rect filter."
            }
            Self::GetObject => {
                "Full detail of one object, by {doc, page, page_version, index}. A page_version that is no longer current gives stale."
            }
            Self::FindText => {
                "Find text on all pages or on pages (from 1). Returns hits {page, rects[]} in page space (pt). regex, case and whole_word change how query is read."
            }
            Self::RenderPage => {
                "Draw a page as a PNG image. scale is pixels per point (default 1.5); the longest side is at most 4096 px (or max_px): a larger request is scaled down, not refused."
            }
            Self::RenderObject => {
                "Draw one object alone on a see-through ground as a PNG image, cut to its box. Same size limits as render_page. Needs a current page_version."
            }
        }
    }

    /// The JSON schema of the arguments.
    pub fn input_schema(self) -> Value {
        let doc = json!({"type": "integer", "minimum": 1, "description": "document id"});
        let page = json!({"type": "integer", "minimum": 1, "description": "page, counted from 1"});
        let version = json!({"type": "integer", "minimum": 0, "description": "page_version from list_objects"});
        let index = json!({"type": "integer", "minimum": 0, "description": "object index from list_objects"});
        let scale =
            json!({"type": "number", "exclusiveMinimum": 0, "description": "pixels per point"});
        match self {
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
                    }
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
                    "pages": {"type": "array", "items": {"type": "integer", "minimum": 1}}
                },
                "required": ["doc", "query"],
                "additionalProperties": false
            }),
            Self::RenderPage => json!({
                "type": "object",
                "properties": {
                    "doc": doc,
                    "page": page,
                    "scale": scale,
                    "max_px": {"type": "integer", "minimum": 1, "maximum": MAX_RENDER_PX}
                },
                "required": ["doc", "page"],
                "additionalProperties": false
            }),
            Self::RenderObject => json!({
                "type": "object",
                "properties": {
                    "doc": doc, "page": page, "page_version": version, "index": index,
                    "scale": scale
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

/// The topics of `help`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum HelpTopic {
    #[default]
    Overview,
    Addressing,
    Files,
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
        "async",
        "errors",
        "feedback",
    ];

    fn text(self) -> String {
        match self {
            Self::Overview => {
                let mut text = format!("{INSTRUCTIONS}\n\nTools:\n");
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
            Self::Files => "The server reads only below the --root folders it was started with \
                (several are allowed; relative paths start at the first). Anything else is \
                path_outside_root. Without --root no file can be opened. With --redact, document \
                text (object text, information fields) is replaced by its SHA-256 (text_sha256). \
                Pictures are PNG, longest side at most 4096 px; replies over 8 MB give \
                limit_exceeded. Without pdfium.dll, render and find give unavailable."
                .to_string(),
            Self::Async => "Work expected to take over a second (many pages, big batch, export, \
                print) returns {job} at once. JobState: queued, running, done, failed, cancelled. \
                status(job) or wait(job, timeout_ms) tell the state; cancel(job) stops it. \
                status() without job says waiting_for: nothing, job or user. Results are kept \
                10 minutes or 32 jobs, then job_expired. Writing to a document while a job runs \
                on it gives busy (retryable)."
                .to_string(),
            Self::Errors => "Errors come back with isError: true and a JSON text \
                {code, message, hint, retryable}. Codes: invalid_argument, denied_by_user, \
                not_found, stale, read_only_page, unsaved, busy, path_outside_root, file_exists, \
                pdf_error, font_missing_glyph, limit_exceeded, unavailable, job_expired, \
                cancelled, internal. Success is quiet: empty or only new data."
                .to_string(),
            Self::Feedback => "feedback(kind, summary, detail?, tool?, args?, error_code?) \
                records a problem for the developers. kind: bug, wrong_result, confusing, \
                missing_feature, slow, docs. The same report twice raises a counter and \
                returns duplicate_of. No document text or paths are stored."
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
    /// Whether any job runs.
    pub busy: bool,
    /// Job ids (none until M4).
    pub jobs: Vec<u64>,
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
    /// A PNG picture, with a JSON text next to it that says what it shows.
    Image {
        /// The PNG file.
        png: Vec<u8>,
        /// Size, scale and page version of the picture.
        meta: Value,
    },
}

/// The server: its documents and what it was started with.
#[derive(Default)]
pub struct Server {
    initialized: bool,
    session: Session,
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
            session: Session::new(config),
        }
    }

    /// Whether the client sent `notifications/initialized`.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Runs one typed call.
    pub fn call(&mut self, call: ToolCall) -> Result<ToolOutput, ToolError> {
        match call {
            ToolCall::Help { topic } => Ok(ToolOutput::Text(topic.text())),
            ToolCall::Status { job: Some(job) } => Err(ToolError::new(
                ErrorCode::NotFound,
                format!("no job {job}"),
                "call status() to list jobs",
            )),
            ToolCall::Status { job: None } => {
                let status = ServerStatus {
                    busy: false,
                    jobs: Vec::new(),
                    waiting_for: WaitingFor::Nothing,
                };
                serde_json::to_value(status)
                    .map(ToolOutput::Data)
                    .map_err(|error| {
                        ToolError::new(
                            ErrorCode::Internal,
                            error.to_string(),
                            "report with feedback",
                        )
                    })
            }
            ToolCall::OpenDocument(args) => self.session.open_document(args),
            ToolCall::NewDocument(args) => self.session.new_document(args),
            ToolCall::ListDocuments => self.session.list_documents(),
            ToolCall::DocumentInfo(args) => self.session.document_info(args),
            ToolCall::CloseDocument(args) => self.session.close_document(args),
            ToolCall::ListObjects(args) => self.session.list_objects(args),
            ToolCall::GetObject(address) => self.session.get_object(address),
            ToolCall::FindText(args) => self.session.find_text(args),
            ToolCall::RenderPage(args) => self.session.render_page(args),
            ToolCall::RenderObject(args) => self.session.render_object(args),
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

fn result_reply(id: Value, result: Value) -> String {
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
        "ask for less: fewer pages, a filter (kinds, in_rect), a smaller scale or max_px",
    )
}

fn tool_result(outcome: Result<ToolOutput, ToolError>) -> Value {
    match outcome {
        Ok(ToolOutput::Empty) => json!({"content": []}),
        Ok(ToolOutput::Text(text)) => json!({"content": [{"type": "text", "text": text}]}),
        Ok(ToolOutput::Data(data)) => {
            let text = data.to_string();
            if text.len() > MAX_REPLY_BYTES {
                return error_result(&too_big("data", text.len()));
            }
            json!({"content": [{"type": "text", "text": text}], "structuredContent": data})
        }
        Ok(ToolOutput::Image { png, meta }) => {
            let encoded = image::base64(&png);
            if encoded.len() > MAX_REPLY_BYTES {
                return error_result(&too_big("picture", encoded.len()));
            }
            json!({"content": [
                {"type": "image", "data": encoded, "mimeType": "image/png"},
                {"type": "text", "text": meta.to_string()}
            ]})
        }
        Err(error) => error_result(&error),
    }
}

/// Runs a call; a panic inside (a bug, or a PDF no code was written for) becomes an
/// `internal` error and the server goes on.
fn guarded_call(server: &mut Server, call: ToolCall) -> Result<ToolOutput, ToolError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server.call(call))).unwrap_or_else(
        |_| {
            Err(ToolError::new(
                ErrorCode::Internal,
                "the tool failed unexpectedly",
                "report with feedback; the server is still running",
            ))
        },
    )
}

/// Handles one line of input; returns the reply line, or `None` for notifications and blanks.
/// Never panics on bad input.
pub fn handle_line(server: &mut Server, line: &str) -> Option<String> {
    let line = line.trim();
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
            json!({"tools": tools})
        }
        Method::ToolsCall => {
            let params: CallParams =
                match serde_json::from_value(incoming.params.unwrap_or(Value::Null)) {
                    Ok(params) => params,
                    Err(error) => {
                        return Some(error_reply(id, RpcError::InvalidParams, &error.to_string()));
                    }
                };
            let outcome = ToolCall::parse(&params.name, params.arguments)
                .and_then(|call| guarded_call(server, call));
            tool_result(outcome)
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
