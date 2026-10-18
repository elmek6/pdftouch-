//! Public behavior tests for page-range parsing.

use pdftouch_core::pagerange::{PageRangeError, parse_page_range};

#[test]
fn parses_unicode_decimal_digits_and_mixed_ranges() {
    assert_eq!(parse_page_range("١٢-٣٤", 40), Ok((11..34).collect()));
    assert_eq!(parse_page_range("1-٣", 3), Ok(vec![0, 1, 2]));
    assert_eq!(parse_page_range("١_٢", 12), Ok(vec![11]));
}

#[test]
fn rejects_unicode_numeric_characters_that_are_not_decimal_digits() {
    assert_eq!(
        parse_page_range("½", 10),
        Err(PageRangeError::MalformedRange {
            part: "½".to_owned()
        })
    );
}
