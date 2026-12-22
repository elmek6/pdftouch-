//! `get_text` (M-3): the text of pages as lines, in the interpreter's object order (the same
//! order as PDFium's, invariant 1). Pieces of text on the same baseline that follow one another
//! make one line; inside a line they are put left to right. On a page with columns
//! ([`super::columns`]) this is done column by column.

use super::columns::{self, Span};
use super::*;
use crate::args::GetTextArgs;
use crate::out::{TextLine, TextLines};

/// `max_chars` when none is given.
pub const DEFAULT_TEXT_CHARS: u64 = 200_000;
/// The most `max_chars` may be (the reply stays below 8 MB).
pub const MAX_TEXT_CHARS: u64 = 2_000_000;

/// One piece of text on a page, in page space.
struct Piece {
    text: String,
    x: f64,
    end: Option<f64>,
    baseline: f64,
    size: f64,
    bounds: Option<[f64; 4]>,
    upright: bool,
}

impl Piece {
    /// Its place, for the search for columns; the box says where it ends when the widths of
    /// the font are unknown.
    fn span(&self) -> Span {
        Span {
            x: self.x,
            right: self.end.or_else(|| self.bounds.map(|bounds| bounds[2])),
            baseline: self.baseline,
            size: self.size,
            chars: self.text.chars().count(),
            upright: self.upright,
        }
    }
}

/// A finished line: its text and, when known, its box.
type Finished = (String, Option<[f64; 4]>);

/// A line being put together.
struct Line {
    pieces: Vec<Piece>,
}

impl Line {
    fn fits(&self, piece: &Piece) -> bool {
        self.pieces.first().is_some_and(|first| {
            let size = first.size.max(piece.size).max(1.0);
            (first.baseline - piece.baseline).abs() <= size * 0.5
        })
    }

    fn text(mut self) -> Finished {
        self.pieces.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut text = String::new();
        let mut bounds: Option<[f64; 4]> = None;
        let mut last_end: Option<f64> = None;
        for piece in self.pieces {
            if !text.is_empty() {
                let close = last_end.is_some_and(|end| piece.x <= end + piece.size * 0.15);
                if !close && !text.ends_with(' ') && !piece.text.starts_with(' ') {
                    text.push(' ');
                }
            }
            text.push_str(&piece.text);
            last_end = piece.end;
            bounds = match (bounds, piece.bounds) {
                (Some([l, b, r, t]), Some([l2, b2, r2, t2])) => {
                    Some([l.min(l2), b.min(b2), r.max(r2), t.max(t2)])
                }
                (None, more) => more,
                (kept, None) => kept,
            };
        }
        (text.trim_end().to_owned(), bounds)
    }
}

/// The lines of one page, without numbers.
fn page_lines(doc: &mut Document<Render>, page: usize) -> Result<Vec<Finished>, ToolError> {
    let pieces: Vec<(usize, Piece)> = {
        let editor = doc.editor(page).map_err(|error| file_error(&error))?;
        editor
            .objects()
            .iter()
            .enumerate()
            .filter_map(|(at, object)| {
                let text = object.text()?;
                if text.text.trim().is_empty() {
                    return None;
                }
                let [a, b, c, d, e, f] = object.page_matrix().values();
                let size = (object.state.font_size * (c * c + d * d).sqrt()).abs();
                let end = text.advance.map(|advance| e + advance * a);
                Some((
                    at,
                    Piece {
                        text: text.text.clone(),
                        x: e,
                        end: end.filter(|end| end.is_finite()),
                        baseline: f,
                        size: if size.is_finite() { size } else { 0.0 },
                        bounds: None,
                        upright: a > 0.0 && b.abs() <= a * 0.01,
                    },
                ))
            })
            .collect()
    };
    let kinds = editor_kinds(doc, page);
    let layout = page_layout(doc, page);
    let boxes = (layout.error.is_none() && kinds.as_deref() == Some(layout.kinds.as_slice()))
        .then_some(layout.bounds);
    let pieces: Vec<Piece> = pieces
        .into_iter()
        .map(|(at, mut piece)| {
            piece.bounds = boxes.as_ref().and_then(|boxes| boxes.get(at).copied());
            piece
        })
        .collect();
    let spans: Vec<Span> = pieces.iter().map(Piece::span).collect();
    let mut pieces: Vec<Option<Piece>> = pieces.into_iter().map(Some).collect();
    let mut lines: Vec<Line> = Vec::new();
    for region in columns::regions(&spans) {
        // a line never goes on from one region into the next
        let first = lines.len();
        for at in region {
            let Some(piece) = pieces.get_mut(at).and_then(Option::take) else {
                continue;
            };
            let open = lines.len() > first;
            match lines.last_mut() {
                Some(line) if open && line.fits(&piece) => line.pieces.push(piece),
                _ => lines.push(Line {
                    pieces: vec![piece],
                }),
            }
        }
    }
    Ok(lines
        .into_iter()
        .map(Line::text)
        .filter(|(text, _)| !text.is_empty())
        .collect())
}

impl Session {
    /// `get_text`.
    pub fn get_text(&mut self, args: GetTextArgs) -> Result<ToolOutput, ToolError> {
        let redact = self.config.redact;
        let max_chars = args.max_chars.unwrap_or(DEFAULT_TEXT_CHARS);
        if max_chars == 0 || max_chars > MAX_TEXT_CHARS {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                format!("max_chars must be 1 to {MAX_TEXT_CHARS}"),
                "leave it out for 200000",
            ));
        }
        let from = args.from_line.unwrap_or(1).max(1);
        let to = args.to_line.unwrap_or(u64::MAX);
        if to < from {
            return Err(ToolError::new(
                ErrorCode::InvalidArgument,
                "to_line is before from_line",
                "lines count from 1",
            ));
        }
        let budget = usize::try_from(max_chars).unwrap_or(usize::MAX);
        let doc = self.doc_mut(args.doc)?;
        let count = doc.page_count();
        let pages: BTreeSet<usize> = match &args.pages {
            Some(list) => list
                .iter()
                .map(|page| page_index(*page, count))
                .collect::<Result<_, _>>()?,
            None => (0..count).collect(),
        };
        let mut lines = Vec::new();
        let mut number: u64 = 0;
        let mut used = 0usize;
        let mut next = None;
        let mut unread = Vec::new();
        'pages: for page in pages {
            let Ok(found) = page_lines(doc, page) else {
                unread.push(page_number(page));
                continue;
            };
            for (text, bounds) in found {
                number = number.saturating_add(1);
                if number < from {
                    continue;
                }
                if number > to {
                    break 'pages;
                }
                let chars = text.chars().count();
                if used.saturating_add(chars) > budget {
                    if lines.is_empty() {
                        // one line longer than the budget: its start, and go on after it
                        let cut: String = text.chars().take(budget).collect();
                        lines.push(TextLine {
                            page: page_number(page),
                            line: number,
                            shown: shown(&cut, redact),
                            cut: true,
                            bbox_pt: None,
                        });
                        next = Some(number.saturating_add(1));
                    } else {
                        next = Some(number);
                    }
                    break 'pages;
                }
                used = used.saturating_add(chars);
                lines.push(TextLine {
                    page: page_number(page),
                    line: number,
                    shown: shown(&text, redact),
                    cut: false,
                    bbox_pt: bounds.filter(|_| args.with_boxes).map(RectPt::of),
                });
            }
        }
        data(&TextLines {
            lines,
            next,
            unread_pages: unread,
        })
    }
}
