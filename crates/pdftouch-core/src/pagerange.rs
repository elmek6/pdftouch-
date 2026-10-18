//! Page-range parsing and document metadata enums, independent of the PDF object model.

use std::fmt;

/// A standard paper size, with dimensions in points in portrait orientation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    /// ISO A3 paper.
    A3,
    /// ISO A4 paper.
    A4,
    /// ISO A5 paper.
    A5,
    /// ISO B5 paper.
    B5,
    /// US Letter paper.
    Letter,
    /// US Legal paper.
    Legal,
}

impl PageSize {
    /// The paper width and height in points.
    pub const fn size(self) -> (f64, f64) {
        match self {
            Self::A3 => (841.89, 1190.55),
            Self::A4 => (595.28, 841.89),
            Self::A5 => (419.53, 595.28),
            Self::B5 => (498.9, 708.66),
            Self::Letter => (612.0, 792.0),
            Self::Legal => (612.0, 1008.0),
        }
    }

    /// The user-facing label used by the Python implementation.
    pub const fn label(self) -> &'static str {
        match self {
            Self::A3 => "A3",
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::B5 => "B5",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
        }
    }
}

/// Which part of old page content stays fixed when the page box changes size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Keep the upper-left corner fixed.
    TopLeft,
    /// Keep the center fixed.
    Center,
    /// Keep the lower-left corner fixed.
    BottomLeft,
}

/// A standard PDF document information field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InfoField {
    /// Document title.
    Title,
    /// Document author.
    Author,
    /// Document subject.
    Subject,
    /// Document keywords.
    Keywords,
    /// Producing application.
    Producer,
    /// Creating application.
    Creator,
}

impl InfoField {
    /// Every field, in the order a document information panel lists them.
    pub const ALL: [Self; 6] = [
        Self::Title,
        Self::Author,
        Self::Subject,
        Self::Keywords,
        Self::Producer,
        Self::Creator,
    ];

    /// The field's title-cased display label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Author => "Author",
            Self::Subject => "Subject",
            Self::Keywords => "Keywords",
            Self::Producer => "Producer",
            Self::Creator => "Creator",
        }
    }

    /// The corresponding key in a PDF document information dictionary.
    pub const fn pdf_key(self) -> &'static str {
        match self {
            Self::Title => "/Title",
            Self::Author => "/Author",
            Self::Subject => "/Subject",
            Self::Keywords => "/Keywords",
            Self::Producer => "/Producer",
            Self::Creator => "/Creator",
        }
    }
}

/// A malformed or out-of-bounds page-range expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageRangeError {
    /// A syntactically valid expression selected no pages.
    NoPagesSelected,
    /// A component could not be parsed as a page number or range.
    MalformedRange {
        /// The original, whitespace-trimmed range component.
        part: String,
    },
    /// A valid range was outside the document's page bounds.
    OutOfBounds {
        /// The original, whitespace-trimmed range component.
        part: String,
        /// Number of pages in the document.
        page_count: usize,
    },
}

impl fmt::Display for PageRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPagesSelected => f.write_str("No pages selected"),
            Self::MalformedRange { part } => write!(f, "Invalid page range: {part}"),
            Self::OutOfBounds { part, page_count } => write!(
                f,
                "Invalid page range: {part} (the document has {page_count} pages)"
            ),
        }
    }
}

impl std::error::Error for PageRangeError {}

/// Parse comma- or semicolon-separated, one-based page ranges into sorted zero-based indices.
///
/// Open ends use the first or last page, ranges are de-duplicated, and empty components are
/// ignored. Error text matches `pdfedit.ui.document.parse_page_range`.
pub fn parse_page_range(text: &str, page_count: usize) -> Result<Vec<usize>, PageRangeError> {
    let mut pages = Vec::new();
    for part in text.replace(';', ",").split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let malformed = || PageRangeError::MalformedRange {
            part: part.to_owned(),
        };
        let out_of_bounds = || PageRangeError::OutOfBounds {
            part: part.to_owned(),
            page_count,
        };
        let (first, last) = if let Some((first, last)) = part.split_once('-') {
            let first = if first.trim().is_empty() {
                Some(1)
            } else {
                parse_python_integer(first.trim())
            }
            .ok_or_else(malformed)?;
            let last = if last.trim().is_empty() {
                Some(page_count_as_i128(page_count))
            } else {
                parse_python_integer(last.trim())
            }
            .ok_or_else(malformed)?;
            (first, last)
        } else {
            let value = parse_python_integer(part).ok_or_else(malformed)?;
            (value, value)
        };
        if first < 1 || first > last || last > page_count_as_i128(page_count) {
            return Err(out_of_bounds());
        }
        let first = usize::try_from(first).map_err(|_| out_of_bounds())?;
        let last = usize::try_from(last).map_err(|_| out_of_bounds())?;
        pages.extend(first - 1..last);
    }
    if pages.is_empty() {
        return Err(PageRangeError::NoPagesSelected);
    }
    pages.sort_unstable();
    pages.dedup();
    Ok(pages)
}

fn page_count_as_i128(page_count: usize) -> i128 {
    i128::try_from(page_count).unwrap_or(i128::MAX)
}

fn parse_python_integer(text: &str) -> Option<i128> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let (negative, digits) = match bytes[0] {
        b'+' => (false, &bytes[1..]),
        b'-' => (true, &bytes[1..]),
        _ => (false, bytes),
    };
    if digits.is_empty() {
        return None;
    }
    let mut saw_digit = false;
    let mut previous_digit = false;
    let mut value = 0_i128;
    for byte in digits {
        match byte {
            b'0'..=b'9' => {
                saw_digit = true;
                previous_digit = true;
                value = value
                    .checked_mul(10)
                    .and_then(|n| n.checked_add(i128::from(byte - b'0')))
                    .unwrap_or(i128::MAX);
            }
            b'_' if previous_digit => previous_digit = false,
            _ => return None,
        }
    }
    if !saw_digit || !previous_digit {
        return None;
    }
    Some(if negative {
        value.saturating_neg()
    } else {
        value
    })
}

#[cfg(test)]
mod tests {
    use super::{Anchor, InfoField, PageRangeError, PageSize, parse_page_range};

    #[test]
    fn parses_and_sorts_page_ranges() {
        assert_eq!(
            parse_page_range("1-3, 5, 8-", 10),
            Ok(vec![0, 1, 2, 4, 7, 8, 9])
        );
        assert_eq!(parse_page_range("3; 1-2, 2", 3), Ok(vec![0, 1, 2]));
    }

    #[test]
    fn supports_open_ends_whitespace_and_python_integer_forms() {
        assert_eq!(parse_page_range("-3", 5), Ok(vec![0, 1, 2]));
        assert_eq!(parse_page_range("  +2_0  ", 20), Ok(vec![19]));
        assert_eq!(parse_page_range("3-", 4), Ok(vec![2, 3]));
    }

    #[test]
    fn reports_empty_and_malformed_ranges_exactly() {
        assert_eq!(
            parse_page_range(" , ; ", 5),
            Err(PageRangeError::NoPagesSelected)
        );
        assert_eq!(
            parse_page_range("bad", 5).unwrap_err().to_string(),
            "Invalid page range: bad"
        );
        assert_eq!(
            parse_page_range("2-3-4", 5).unwrap_err().to_string(),
            "Invalid page range: 2-3-4"
        );
    }

    #[test]
    fn reports_valid_syntax_outside_document_bounds_exactly() {
        for range in ["8-", "4-2", "0", "1-6"] {
            let error = parse_page_range(range, 5).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("Invalid page range: {range} (the document has 5 pages)")
            );
        }
    }

    #[test]
    fn handles_ranges_for_empty_document_like_python() {
        assert_eq!(
            parse_page_range("1-", 0).unwrap_err().to_string(),
            "Invalid page range: 1- (the document has 0 pages)"
        );
        assert_eq!(
            parse_page_range("2-", 0).unwrap_err().to_string(),
            "Invalid page range: 2- (the document has 0 pages)"
        );
    }

    #[test]
    fn exposes_page_sizes_labels_anchors_and_info_keys() {
        assert_eq!(PageSize::A4.size(), (595.28, 841.89));
        assert_eq!(PageSize::B5.label(), "B5");
        assert_eq!(PageSize::Letter.label(), "Letter");
        assert_eq!(PageSize::Legal.label(), "Legal");
        assert_eq!(Anchor::BottomLeft, Anchor::BottomLeft);
        assert_eq!(InfoField::Producer.label(), "Producer");
        assert_eq!(InfoField::Creator.pdf_key(), "/Creator");
    }
}
