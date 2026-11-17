//! PDF Touch+ MCP server: JSON-RPC 2.0 over stdio, one JSON message per line.
//!
//! JSON lives only at the edge: a request becomes a typed [`ToolCall`] at once, and replies are
//! built from typed structs. The tool list (`tools/list`) and the dispatch both come from
//! [`Tool::ALL`], so they cannot drift apart. See `docs/MCP.md`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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
}

impl ToolError {
    fn new(code: ErrorCode, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: hint.into(),
            retryable: false,
        }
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
}

impl Tool {
    /// All tools, in the order of `tools/list`.
    pub const ALL: &[Tool] = &[Tool::Help, Tool::Status];

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Help => "help",
            Self::Status => "status",
        }
    }

    /// The description shown to the model.
    pub fn description(self) -> &'static str {
        match self {
            Self::Help => {
                "Explain the server. topic: overview (default), addressing, async, errors, feedback."
            }
            Self::Status => {
                "What the server is doing: busy flag, jobs, and what it waits for. With job: that job's state."
            }
        }
    }

    /// The JSON schema of the arguments.
    pub fn input_schema(self) -> Value {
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
        }
    }

    fn from_name(name: &str) -> Option<Tool> {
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
    Async,
    Errors,
    Feedback,
}

impl HelpTopic {
    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &["overview", "addressing", "async", "errors", "feedback"];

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
                Get them from list_objects. Objects are listed in PDFium order. If the page changed \
                since, the call fails with \"stale\" and carries the current page_version: list again. \
                After a page operation (insert, delete, move, rotate) every address is stale. \
                Units: positions in pt, page sizes in mm, colours [r,g,b] 0..1, angles in degrees."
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

/// A tool call, typed at the edge.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        })
    }
}

fn args<T: DeserializeOwned>(tool: Tool, arguments: Value) -> Result<T, ToolError> {
    serde_json::from_value(arguments).map_err(|error| {
        ToolError::new(
            ErrorCode::InvalidArgument,
            format!("bad arguments for {}: {error}", tool.name()),
            "see the tool's input schema in tools/list",
        )
    })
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
}

/// Server state. Empty in M1; documents and jobs come later.
#[derive(Debug, Default)]
pub struct Server {
    initialized: bool,
}

impl Server {
    /// A fresh server.
    pub fn new() -> Self {
        Self::default()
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

fn tool_result(outcome: Result<ToolOutput, ToolError>) -> Value {
    match outcome {
        Ok(ToolOutput::Empty) => json!({"content": []}),
        Ok(ToolOutput::Text(text)) => json!({"content": [{"type": "text", "text": text}]}),
        Ok(ToolOutput::Data(data)) => json!({
            "content": [{"type": "text", "text": data.to_string()}],
            "structuredContent": data
        }),
        Err(error) => {
            let text = serde_json::to_string(&error).unwrap_or_else(|_| String::from("{}"));
            json!({"content": [{"type": "text", "text": text}], "isError": true})
        }
    }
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
            let outcome =
                ToolCall::parse(&params.name, params.arguments).and_then(|call| server.call(call));
            tool_result(outcome)
        }
    };
    Some(result_reply(id, result))
}
