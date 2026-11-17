//! `feedback` and `feedback_list`: problems the model reports (and the `internal` errors the
//! server finds itself) become lines of a Markdown TODO file (`--feedback <file>`), or live
//! only in memory when no file was given. See `docs/MCP.md`, section 6.
//!
//! One line per problem: `- [ ] #id (kind) tool — summary · error_code · YYYY-MM-DD · n×`,
//! and an indented detail paragraph below. The same report again raises `n×` in place.
//! Document text and paths never reach the file (principle 11): `args` strings become
//! `sha256:<12 hex>`, paths are shown relative to a `--root` or as a bare file name.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::{ErrorCode, Tool, ToolError, ToolOutput};

/// The longest summary, in characters.
pub const MAX_SUMMARY: usize = 200;
/// The longest detail, in characters.
pub const MAX_DETAIL: usize = 4000;
/// The recorded `args` are cut at this many characters.
const MAX_ARGS_TEXT: usize = 1000;
/// Deeper JSON in `args` is replaced by an ellipsis.
const MAX_ARGS_DEPTH: usize = 8;
/// Longer arrays in `args` are cut.
const MAX_ARGS_ITEMS: usize = 20;
/// The longest message of an automatic record that is copied into its detail.
const MAX_AUTO_MESSAGE: usize = 300;

/// The title a new file starts with.
const HEADER: &str = "# MCP feedback\n\n\
Problems reported by the model through the `feedback` tool, and `internal` errors the server \
found itself. The server adds lines and raises the `n×` counter of a repeated report; the \
developer marks a line `[x]` when it is fixed (and may add the commit).\n\n\
Line: `- [ ] #id (kind) tool — summary · error_code · date · n×`; `-` means none.\n\n";

/// What kind of problem is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FeedbackKind {
    Bug,
    WrongResult,
    Confusing,
    MissingFeature,
    Slow,
    Docs,
}

impl FeedbackKind {
    /// All kinds.
    pub const ALL: &[FeedbackKind] = &[
        Self::Bug,
        Self::WrongResult,
        Self::Confusing,
        Self::MissingFeature,
        Self::Slow,
        Self::Docs,
    ];

    /// Wire names, for the schema.
    pub const NAMES: &[&str] = &[
        "bug",
        "wrong_result",
        "confusing",
        "missing_feature",
        "slow",
        "docs",
    ];

    /// The wire name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::WrongResult => "wrong_result",
            Self::Confusing => "confusing",
            Self::MissingFeature => "missing_feature",
            Self::Slow => "slow",
            Self::Docs => "docs",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.name() == name)
    }
}

/// Which records `feedback_list` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum FeedbackState {
    #[default]
    Open,
    Closed,
    All,
}

/// Arguments of `feedback`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedbackArgs {
    /// What kind of problem.
    pub kind: FeedbackKind,
    /// One line, at most 200 characters.
    pub summary: String,
    /// More, at most 4000 characters.
    #[serde(default)]
    pub detail: Option<String>,
    /// The tool the problem is about.
    #[serde(default)]
    pub tool: Option<Tool>,
    /// The arguments of the call (strings are stored as hashes).
    #[serde(default)]
    pub args: Option<Value>,
    /// The error code the call gave.
    #[serde(default)]
    pub error_code: Option<ErrorCode>,
}

/// Arguments of `feedback_list`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedbackListArgs {
    /// Open (default), closed or all records.
    #[serde(default)]
    pub state: Option<FeedbackState>,
}

/// The reply of `feedback`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedbackRecorded {
    /// The number of the record (of the earlier one for a duplicate).
    pub id: u64,
    /// Set when the report was already there: its counter went up instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_of: Option<u64>,
    /// Something to know, e.g. that the record is not kept in a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// One row of `feedback_list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedbackRow {
    /// The number of the record.
    pub id: u64,
    /// What kind of problem.
    pub kind: FeedbackKind,
    /// The tool it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<Tool>,
    /// The one-line summary.
    pub summary: String,
    /// The error code, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<ErrorCode>,
    /// `YYYY-MM-DD` of the first report.
    pub date: String,
    /// How often it was reported.
    pub count: u64,
    /// The developer closed it (`[x]`).
    pub closed: bool,
}

/// The reply of `feedback_list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedbackListing {
    /// The records, oldest first.
    pub items: Vec<FeedbackRow>,
}

/// One record.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    row: FeedbackRow,
}

/// What `record` needs: everything already cleaned.
struct New {
    kind: FeedbackKind,
    tool: Option<Tool>,
    error_code: Option<ErrorCode>,
    summary: String,
    detail: String,
}

/// The feedback records of a server.
#[derive(Default)]
pub(crate) struct Feedback {
    path: Option<PathBuf>,
    roots: Vec<PathBuf>,
    entries: Vec<Entry>,
    /// Dedup hash of every open record to its position in `entries`.
    open_by_key: HashMap<String, usize>,
    last_id: u64,
}

impl Feedback {
    /// Reads the file (when there is one) to rebuild the id counter and the dedup table.
    pub(crate) fn open(path: Option<PathBuf>, roots: &[PathBuf]) -> Self {
        let mut this = Self {
            path,
            roots: roots.to_vec(),
            ..Self::default()
        };
        let text = this
            .path
            .as_deref()
            .and_then(|path| std::fs::read(path).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        for line in text.lines() {
            if let Some(row) = parse_line(line) {
                this.last_id = this.last_id.max(row.id);
                this.add(Entry { row });
            }
        }
        this
    }

    fn add(&mut self, entry: Entry) {
        let key = key(
            entry.row.kind,
            entry.row.tool,
            entry.row.error_code,
            &entry.row.summary,
        );
        self.entries.push(entry);
        if let Some(entry) = self.entries.last()
            && !entry.row.closed
        {
            self.open_by_key
                .entry(key)
                .or_insert(self.entries.len().saturating_sub(1));
        }
    }

    /// `feedback(...)`.
    pub(crate) fn report(&mut self, args: FeedbackArgs) -> Result<ToolOutput, ToolError> {
        if args.summary.chars().count() > MAX_SUMMARY {
            return Err(too_long("summary", MAX_SUMMARY));
        }
        let detail = args.detail.unwrap_or_default();
        if detail.chars().count() > MAX_DETAIL {
            return Err(too_long("detail", MAX_DETAIL));
        }
        let summary = one_line(&args.summary);
        if summary.is_empty() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "summary is empty",
                "say in one line what is wrong",
            ));
        }
        let mut detail = one_line(&detail);
        if let Some(call_args) = &args.args {
            let shown = redact(call_args, None, &self.roots, 0).to_string();
            let shown: String = shown.chars().take(MAX_ARGS_TEXT).collect();
            if !detail.is_empty() {
                detail.push(' ');
            }
            detail.push_str("args: ");
            detail.push_str(&shown);
        }
        let recorded = self.record(New {
            kind: args.kind,
            tool: args.tool,
            error_code: args.error_code,
            summary,
            detail,
        });
        Ok(ToolOutput::Data(
            serde_json::to_value(&recorded).unwrap_or(Value::Null),
        ))
    }

    /// An `internal` error: recorded without anyone asking.
    pub(crate) fn record_internal(&mut self, tool: Tool, error: &ToolError) {
        let mut detail = String::from("recorded by the server itself");
        let message = one_line(&error.message);
        // a message may carry a path or document text: only a plain one is kept
        let plain = !message.contains(['\\', '/', ':', '"', '\'']);
        if plain && !message.is_empty() {
            let message: String = message.chars().take(MAX_AUTO_MESSAGE).collect();
            detail.push_str("; message: ");
            detail.push_str(&message);
        }
        self.record(New {
            kind: FeedbackKind::Bug,
            tool: Some(tool),
            error_code: Some(ErrorCode::Internal),
            summary: format!("internal error in {}", tool.name()),
            detail,
        });
    }

    fn record(&mut self, new: New) -> FeedbackRecorded {
        let key = key(new.kind, new.tool, new.error_code, &new.summary);
        let mut note = None;
        if let Some(&at) = self.open_by_key.get(&key)
            && let Some(entry) = self.entries.get_mut(at)
        {
            entry.row.count = entry.row.count.saturating_add(1);
            let (id, count) = (entry.row.id, entry.row.count);
            if let Some(path) = &self.path
                && let Err(why) = bump(path, id, count)
            {
                note = Some(format!(
                    "the counter could not be updated in the file: {why}"
                ));
            }
            return FeedbackRecorded {
                id,
                duplicate_of: Some(id),
                hint: note.or_else(|| self.memory_hint()),
            };
        }
        self.last_id = self.last_id.saturating_add(1);
        let row = FeedbackRow {
            id: self.last_id,
            kind: new.kind,
            tool: new.tool,
            summary: new.summary,
            error_code: new.error_code,
            date: today(),
            count: 1,
            closed: false,
        };
        if let Some(path) = &self.path
            && let Err(why) = append(path, &row, &new.detail)
        {
            note = Some(format!(
                "the record could not be written to the file: {why}"
            ));
        }
        let id = row.id;
        self.add(Entry { row });
        FeedbackRecorded {
            id,
            duplicate_of: None,
            hint: note.or_else(|| self.memory_hint()),
        }
    }

    fn memory_hint(&self) -> Option<String> {
        self.path.is_none().then(|| {
            String::from(
                "not kept: the server runs without --feedback <file>, so records live only in memory until it ends",
            )
        })
    }

    /// `feedback_list(state?)`.
    pub(crate) fn list(&self, args: &FeedbackListArgs) -> Result<ToolOutput, ToolError> {
        let state = args.state.unwrap_or_default();
        let items: Vec<FeedbackRow> = self
            .entries
            .iter()
            .filter(|entry| match state {
                FeedbackState::Open => !entry.row.closed,
                FeedbackState::Closed => entry.row.closed,
                FeedbackState::All => true,
            })
            .map(|entry| entry.row.clone())
            .collect();
        let value = serde_json::to_value(FeedbackListing { items }).map_err(|error| {
            ToolError::new(
                ErrorCode::Internal,
                error.to_string(),
                "report with feedback",
            )
        })?;
        Ok(ToolOutput::Data(value))
    }
}

fn too_long(what: &str, limit: usize) -> ToolError {
    ToolError::new(
        ErrorCode::InvalidArgument,
        format!("{what} is longer than {limit} characters"),
        "shorten it; put the rest in detail (at most 4000 characters)",
    )
}

// ------------------------------------------------------------------ text

/// One line: breaks and tabs become spaces, runs of spaces one space; the separator `·` of
/// the line format becomes `.`.
fn one_line(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| if c == '·' { '.' } else { c })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lower case, single spaces.
fn normalize(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The dedup key of a report.
fn key(kind: FeedbackKind, tool: Option<Tool>, code: Option<ErrorCode>, summary: &str) -> String {
    let text = format!(
        "{}\0{}\0{}\0{}",
        kind.name(),
        tool.map_or("", Tool::name),
        code.map_or("", ErrorCode::name),
        normalize(summary)
    );
    hex(&Sha256::digest(text.as_bytes()))
}

// ------------------------------------------------------------------ line format

fn line_of(row: &FeedbackRow) -> String {
    format!(
        "- [{}] #{} ({}) {} — {} · {} · {} · {}×",
        if row.closed { 'x' } else { ' ' },
        row.id,
        row.kind.name(),
        row.tool.map_or("-", Tool::name),
        row.summary,
        row.error_code.map_or("-", ErrorCode::name),
        row.date,
        row.count
    )
}

/// A record from its line; anything that does not fit the format is `None`.
fn parse_line(line: &str) -> Option<FeedbackRow> {
    let rest = line.trim_end().strip_prefix("- [")?;
    let mut chars = rest.chars();
    let closed = match chars.next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = chars.as_str().strip_prefix("] #")?;
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (id, rest) = rest.split_at_checked(digits)?;
    let id: u64 = id.parse().ok()?;
    let rest = rest.trim_start().strip_prefix('(')?;
    let (kind, rest) = rest.split_once(')')?;
    let kind = FeedbackKind::from_name(kind)?;
    let (tool, tail) = rest.trim_start().split_once(" — ")?;
    let tool = match tool {
        "-" => None,
        name => Some(Tool::from_name(name)?),
    };
    let mut parts = tail.rsplitn(4, " · ");
    let count = parts.next()?.strip_suffix('×')?.parse().ok()?;
    let date = parts.next()?.to_owned();
    let error_code = match parts.next()? {
        "-" => None,
        name => Some(ErrorCode::from_name(name)?),
    };
    let summary = parts.next()?.to_owned();
    if summary.is_empty() || date.is_empty() {
        return None;
    }
    Some(FeedbackRow {
        id,
        kind,
        tool,
        summary,
        error_code,
        date,
        count,
        closed,
    })
}

// ------------------------------------------------------------------ the file

/// Adds a record (and a detail line) at the end; a new file gets its title first.
fn append(path: &Path, row: &FeedbackRow, detail: &str) -> std::io::Result<()> {
    use std::io::Write;
    let existing = std::fs::read(path).unwrap_or_default();
    let mut text = String::new();
    if existing.is_empty() {
        text.push_str(HEADER);
    } else if !existing.ends_with(b"\n") {
        text.push('\n');
    }
    text.push_str(&line_of(row));
    text.push('\n');
    if !detail.is_empty() {
        text.push_str("  ");
        text.push_str(detail);
        text.push('\n');
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(text.as_bytes())
}

/// Sets the counter of one record in place; the rest of the file stays as it is.
fn bump(path: &Path, id: u64, count: u64) -> std::io::Result<()> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = String::with_capacity(text.len() + 8);
    let mut found = false;
    for piece in text.split_inclusive('\n') {
        let body = piece.trim_end_matches(['\r', '\n']);
        let ending = piece.get(body.len()..).unwrap_or_default();
        match parse_line(body) {
            Some(mut row) if !found && row.id == id && !row.closed => {
                found = true;
                row.count = count;
                out.push_str(&line_of(&row));
                out.push_str(ending);
            }
            _ => out.push_str(piece),
        }
    }
    if !found {
        return Err(std::io::Error::other("the line of the record is gone"));
    }
    std::fs::write(path, out)
}

// ------------------------------------------------------------------ privacy

/// Arguments for the file: strings become hashes, except paths (shown relative or as a file
/// name) and the few fields that only name a choice. These are JSON field names of the wire
/// format, not keys of our own data.
fn redact(value: &Value, field: Option<&str>, roots: &[PathBuf], depth: usize) -> Value {
    if depth > MAX_ARGS_DEPTH {
        return Value::String(String::from("…"));
    }
    match value {
        Value::String(text) => Value::String(match field {
            Some("path" | "font") => show_path(text, roots),
            Some("tool" | "size" | "anchor" | "kind" | "kinds" | "topic")
                if text.chars().count() <= 40 =>
            {
                text.clone()
            }
            _ => hashed(text),
        }),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .take(MAX_ARGS_ITEMS)
                .map(|item| redact(item, field, roots, depth + 1))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = Map::new();
            for (name, item) in map.iter().take(MAX_ARGS_ITEMS) {
                out.insert(name.clone(), redact(item, Some(name), roots, depth + 1));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn hashed(text: &str) -> String {
    let digest = hex(&Sha256::digest(text.as_bytes()));
    format!("sha256:{}", digest.get(..12).unwrap_or(&digest))
}

/// A path below a root, a relative path without `..`, or else only the file name.
fn show_path(text: &str, roots: &[PathBuf]) -> String {
    let path = Path::new(text);
    for root in roots {
        if let Ok(rest) = path.strip_prefix(root) {
            return rest.to_string_lossy().replace('\\', "/");
        }
    }
    let plain_relative = path.is_relative()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if plain_relative {
        return text.replace('\\', "/");
    }
    path.file_name().map_or_else(
        || String::from("?"),
        |name| name.to_string_lossy().into_owned(),
    )
}

// ------------------------------------------------------------------ the date

/// Today (UTC) as `YYYY-MM-DD`.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let (year, month, day) = civil(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

// ------------------------------------------------------------------ test hook

#[cfg(test)]
thread_local! {
    static PANIC_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes the next guarded call or job step panic (tests of the automatic record only).
#[cfg(test)]
pub(crate) fn inject_panic() {
    PANIC_NEXT.with(|flag| flag.set(true));
}

/// Panics once if [`inject_panic`] asked for it.
#[cfg(test)]
pub(crate) fn maybe_panic() {
    if PANIC_NEXT.with(|flag| flag.replace(false)) {
        panic!("injected for a test");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Server, handle_line, pump};
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/mcp-feedback-unit");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    fn call(server: &mut Server, tool: &str, args: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                             "params": {"name": tool, "arguments": args}});
        let reply = handle_line(server, &request.to_string()).unwrap();
        serde_json::from_str::<Value>(&reply).unwrap()["result"].clone()
    }

    #[test]
    fn a_panicking_tool_is_recorded_as_a_bug() {
        let file = tmp("panic.md");
        let mut server = Server::with_config(Config::default().with_feedback(Some(file.clone())));
        inject_panic();
        let result = call(&mut server, "list_documents", json!({}));
        assert_eq!(result["isError"], true);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains(
                "- [ ] #1 (bug) list_documents — internal error in list_documents · internal ·"
            ),
            "{text}"
        );
        // the same again: a counter, not a line
        inject_panic();
        call(&mut server, "list_documents", json!({}));
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches("#1 ").count(), 1);
        assert!(text.contains(" · 2×"), "{text}");
    }

    #[test]
    fn a_failing_job_step_is_recorded_as_a_bug() {
        if !crate::renderer_available() {
            return;
        }
        let file = tmp("job.md");
        let mut server = Server::with_config(Config::default().with_feedback(Some(file.clone())));
        let created = call(
            &mut server,
            "new_document",
            json!({"size": "A4", "pages": 1}),
        );
        let doc = created["structuredContent"]["doc"].as_u64().unwrap();
        let step = json!({"tool": "add_line", "args": {"page": 1,
            "from": {"x_pt": 1, "y_pt": 1}, "to": {"x_pt": 5, "y_pt": 5}}});
        let steps: Vec<Value> = (0..=crate::ASYNC_BATCH_STEPS)
            .map(|_| step.clone())
            .collect();
        let started = call(&mut server, "batch", json!({"doc": doc, "steps": steps}));
        assert!(started["structuredContent"]["job"].is_u64(), "{started}");
        inject_panic();
        pump(&mut server);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("(bug) batch — internal error in batch"),
            "{text}"
        );
    }

    #[test]
    fn the_calendar_is_right() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(19_782), (2024, 2, 29));
    }
}
