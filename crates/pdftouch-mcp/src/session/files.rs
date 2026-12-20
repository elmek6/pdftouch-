//! The tools that write files: `save`, `save_as`, `export_pages` (`docs/MCP.md`, principle 9).
//!
//! Headless, the operator's `--allow-write` stands for the user's approval; without it every
//! writing tool answers `denied_by_user`. A path must be a `.pdf` below a `--root` folder. An
//! existing file is replaced only with `overwrite: true`.

use std::path::{Path, PathBuf};

use super::edit::page_list;
use super::*;
use crate::args::{ExportArgs, GetPdfArgs, SaveAsArgs, ToolCall};

/// `get_pdf` refuses a bigger file unless `max_bytes` says more.
pub const DEFAULT_PDF_BYTES: u64 = 4 * 1024 * 1024;
/// The most `max_bytes` may be: its base64 stays below the reply limit.
pub const MAX_PDF_BYTES: u64 = 6_000_000;

impl Session {
    /// Writing is allowed only when the server was started with `--allow-write`.
    fn writing_allowed(&self) -> Result<(), ToolError> {
        if self.config.allow_write {
            Ok(())
        } else {
            Err(ToolError::new(
                ErrorCode::DeniedByUser,
                "this server may not write files: nobody approved it",
                "start pdftouch-mcp with --allow-write, or ask the user to save in the window",
            ))
        }
    }

    /// A file to write: below a root, a `.pdf`, in a folder that exists. The flag says whether
    /// the file exists already.
    fn resolve_target(&self, raw: &str) -> Result<(PathBuf, bool), ToolError> {
        let Some(first) = self.config.roots.first() else {
            return Err(ToolError::new(
                ErrorCode::PathOutsideRoot,
                "this server was started without --root, so it may not write any file",
                "start pdftouch-mcp with --root <folder>",
            ));
        };
        if raw.trim().is_empty() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "path is empty",
                "give a path like \"out.pdf\"",
            ));
        }
        let asked = Path::new(raw);
        let full = if asked.is_absolute() {
            asked.to_path_buf()
        } else {
            first.join(asked)
        };
        let outside = || {
            ToolError::new(
                ErrorCode::PathOutsideRoot,
                format!("{raw:?} is outside the allowed folders"),
                "write below one of the --root folders",
            )
        };
        let inside = |path: &Path| self.config.roots.iter().any(|root| path.starts_with(root));
        let (Some(parent), Some(name)) = (full.parent(), full.file_name()) else {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                format!("{raw:?} is not a file name"),
                "give a path like \"out.pdf\"",
            ));
        };
        let parent = std::fs::canonicalize(parent).map_err(|error| {
            ToolError::new(
                ErrorCode::NotFound,
                format!("the folder of {raw:?} cannot be used: {error}"),
                "the folder must exist",
            )
        })?;
        if !inside(&parent) {
            return Err(outside());
        }
        let is_pdf = Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
        if !is_pdf {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                format!("{raw:?} is not a .pdf file name"),
                "name the file with .pdf",
            ));
        }
        let target = parent.join(name);
        if !target.exists() {
            return Ok((target, false));
        }
        if target.is_dir() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                format!("{raw:?} is a folder"),
                "give a file name",
            ));
        }
        // an existing file may be a link that leads out of the roots
        let real = std::fs::canonicalize(&target).map_err(|error| {
            ToolError::new(ErrorCode::NotFound, error.to_string(), "check the path")
        })?;
        if !inside(&real) {
            return Err(outside());
        }
        Ok((real, true))
    }

    /// An existing target needs `overwrite`.
    fn check_overwrite(exists: bool, overwrite: bool, raw: &str) -> Result<(), ToolError> {
        if exists && !overwrite {
            return Err(ToolError::new(
                ErrorCode::FileExists,
                format!("{raw:?} exists already"),
                "pass overwrite: true to replace it, or choose another name",
            ));
        }
        Ok(())
    }

    /// `save`: back to the file the document was opened from.
    pub fn save(&mut self, args: DocArgs) -> Result<ToolOutput, ToolError> {
        self.writing_allowed()?;
        let doc = self.doc_mut(args.doc)?;
        if doc.path().is_none() {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "this document has no file yet",
                "use save_as",
            ));
        }
        doc.save(None).map_err(|error| file_error(&error))?;
        Ok(ToolOutput::Empty)
    }

    /// `save_as`: to a new file; the document belongs to it afterwards.
    pub fn save_as(&mut self, args: SaveAsArgs) -> Result<ToolOutput, ToolError> {
        self.writing_allowed()?;
        let (target, exists) = self.resolve_target(&args.path)?;
        Self::check_overwrite(exists, args.overwrite, &args.path)?;
        let doc = self.doc_mut(args.doc)?;
        doc.save(Some(&target))
            .map_err(|error| file_error(&error))?;
        Ok(ToolOutput::Empty)
    }

    /// The checks of `export_pages`: the target file and the pages (sorted, distinct).
    pub(crate) fn check_export(
        &mut self,
        args: &ExportArgs,
    ) -> Result<(PathBuf, Vec<usize>), ToolError> {
        self.writing_allowed()?;
        let (target, exists) = self.resolve_target(&args.path)?;
        Self::check_overwrite(exists, args.overwrite, &args.path)?;
        let doc = self.doc_mut(args.doc)?;
        let pages = page_list(&args.pages, doc.page_count())?;
        if doc.path() == Some(target.as_path()) {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "this is the file of the open document",
                "choose another name, or use save",
            ));
        }
        Ok((target, pages))
    }

    /// Live mode: the checks of a write, and the question the user is asked about it.
    pub(crate) fn question(&mut self, call: &ToolCall) -> Result<String, ToolError> {
        let file_name = |path: &Path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let replacing = |exists: bool| {
            if exists {
                " (the file is there already and will be replaced)"
            } else {
                ""
            }
        };
        match call {
            ToolCall::Save(args) => {
                let doc = self.doc_mut(args.doc)?;
                let Some(path) = doc.path() else {
                    return Err(ToolError::new(
                        ErrorCode::InvalidArgument,
                        "this document has no file yet",
                        "use save_as",
                    ));
                };
                Ok(format!(
                    "The assistant wants to save {}. Allow?",
                    file_name(path)
                ))
            }
            ToolCall::SaveAs(args) => {
                let (target, exists) = self.resolve_target(&args.path)?;
                Self::check_overwrite(exists, args.overwrite, &args.path)?;
                let name = self.doc_mut(args.doc)?.name();
                Ok(format!(
                    "The assistant wants to save {name} as {}{}. Allow?",
                    file_name(&target),
                    replacing(exists)
                ))
            }
            ToolCall::ExportPages(args) => {
                let exists = self.resolve_target(&args.path)?.1;
                let (target, pages) = self.check_export(args)?;
                let name = self.doc_mut(args.doc)?.name();
                Ok(format!(
                    "The assistant wants to save {} page(s) of {name} as {}{}. Allow?",
                    pages.len(),
                    file_name(&target),
                    replacing(exists)
                ))
            }
            _ => Err(ToolError::new(
                ErrorCode::Internal,
                "only writes are asked about",
                "report with feedback",
            )),
        }
    }

    /// `get_pdf`: the document (with its unsaved changes), or some of its pages, as bytes.
    pub fn get_pdf(&mut self, args: GetPdfArgs) -> Result<ToolOutput, ToolError> {
        if self.config.redact {
            return Err(ToolError::new(
                ErrorCode::Unavailable,
                "get_pdf is off: the server was started with --redact",
                "get_text and render_page still work",
            ));
        }
        let limit = args.max_bytes.unwrap_or(DEFAULT_PDF_BYTES);
        if limit == 0 || limit > MAX_PDF_BYTES {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                format!("max_bytes must be 1 to {MAX_PDF_BYTES}"),
                "leave it out for 4 MB",
            ));
        }
        let doc = self.doc_mut(args.doc)?;
        let (bytes, pages) = match &args.pages {
            Some(list) => {
                let pages = page_list(list, doc.page_count())?;
                let count = pages.len();
                (
                    doc.extract_pages_bytes(&pages)
                        .map_err(|error| file_error(&error))?,
                    count,
                )
            }
            None => {
                let count = doc.page_count();
                (doc.to_bytes().map_err(|error| file_error(&error))?, count)
            }
        };
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if size > limit {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!("the PDF is {size} bytes; max_bytes is {limit}"),
                format!("ask for fewer pages, or raise max_bytes (at most {MAX_PDF_BYTES})"),
            ));
        }
        let name = doc.path().and_then(Path::file_name).map_or_else(
            || format!("document-{}.pdf", args.doc),
            |name| name.to_string_lossy().into_owned(),
        );
        Ok(ToolOutput::File {
            bytes,
            mime: "application/pdf",
            uri: format!("pdftouch://doc/{}/{name}", args.doc),
            meta: serde_json::json!({"pages": pages, "bytes": size}),
        })
    }

    /// `export_pages`: some pages to a new file; the document does not change.
    pub fn export_pages(&mut self, args: ExportArgs) -> Result<ToolOutput, ToolError> {
        let (target, pages) = self.check_export(&args)?;
        self.doc_mut(args.doc)?
            .extract_pages(&pages, &target)
            .map_err(|error| file_error(&error))?;
        Ok(ToolOutput::Empty)
    }
}
