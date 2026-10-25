//! What a text search looks for: the query and how it is read.
//!
//! The Python original's `core/search.py` turns every search into one regular expression:
//! a plain query is escaped, "whole words" wraps it in `(?<!\w)(?:…)(?!\w)`, and letter
//! case is ignored unless asked for. The `regex` crate has no look-around, so here a match
//! that touches a word character on either side is passed over and the search goes on one
//! character after the place it started.

use std::ops::Range;

use regex::Regex;

/// How the query of a search is read (Python's `SearchOptions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindOptions {
    /// The query is a regular expression.
    pub regex: bool,
    /// Upper and lower case letters are different.
    pub match_case: bool,
    /// A match may not have a letter, digit or `_` right before or after it.
    pub whole_word: bool,
}

/// A query made ready to match page text.
#[derive(Debug, Clone)]
pub struct FindPattern {
    regex: Regex,
    whole_word: bool,
}

impl FindPattern {
    /// Read `query` as `options` say. A regular expression that does not parse is an error.
    pub fn new(query: &str, options: FindOptions) -> Result<Self, regex::Error> {
        let body = if options.regex {
            query.to_owned()
        } else {
            regex::escape(query)
        };
        let flags = if options.match_case { "" } else { "(?i)" };
        Ok(Self {
            regex: Regex::new(&format!("{flags}(?:{body})"))?,
            whole_word: options.whole_word,
        })
    }

    /// The byte ranges of the first `limit` matches in `text`, in order and not
    /// overlapping. Empty matches are no matches.
    pub fn matches(&self, text: &str, limit: usize) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let mut from = 0;
        while found.len() < limit && from <= text.len() {
            let Some(hit) = self.regex.find_at(text, from) else {
                break;
            };
            if hit.is_empty() || (self.whole_word && !stands_alone(text, hit.range())) {
                // try again from the next character
                let step = text
                    .get(hit.start()..)
                    .and_then(|rest| rest.chars().next())
                    .map_or(1, char::len_utf8);
                from = hit.start() + step;
                continue;
            }
            from = hit.end();
            found.push(hit.range());
        }
        found
    }
}

/// Whether the text right before and right after `range` is not a word character
/// (Python's `\w`: a letter, a digit or `_`).
fn stands_alone(text: &str, range: Range<usize>) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let before = text
        .get(..range.start)
        .and_then(|head| head.chars().next_back());
    let after = text.get(range.end..).and_then(|tail| tail.chars().next());
    !before.is_some_and(word) && !after.is_some_and(word)
}
