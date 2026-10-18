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
    for character in std::str::from_utf8(digits).ok()?.chars() {
        if let Some(digit) = python_decimal_digit(character) {
            saw_digit = true;
            previous_digit = true;
            value = value
                .checked_mul(10)
                .and_then(|n| n.checked_add(i128::from(digit)))
                .unwrap_or(i128::MAX);
        } else if character == '_' && previous_digit {
            previous_digit = false;
        } else {
            return None;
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

// Rust's char::to_digit is ASCII-only; these Unicode Nd block starts cover Python's decimal digits.
const UNICODE_DECIMAL_ZEROES: &[u32] = &[
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
    0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80,
    0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10, 0x104A0, 0x10D30, 0x10D40, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450,
    0x114D0, 0x11650, 0x116C0, 0x116D0, 0x116DA, 0x11730, 0x118E0, 0x11950, 0x11BF0, 0x11C50,
    0x11D50, 0x11DA0, 0x11F50, 0x16130, 0x16A60, 0x16AC0, 0x16B50, 0x16D70, 0x1CCF0, 0x1D7CE,
    0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E5F1, 0x1E950, 0x1FBF0,
];

fn python_decimal_digit(character: char) -> Option<u32> {
    character.to_digit(10).or_else(|| {
        let codepoint = u32::from(character);
        let index = UNICODE_DECIMAL_ZEROES.partition_point(|&zero| zero <= codepoint);
        let zero = *UNICODE_DECIMAL_ZEROES.get(index.checked_sub(1)?)?;
        let digit = codepoint.checked_sub(zero)?;
        (digit < 10).then_some(digit)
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
