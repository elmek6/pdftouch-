//! What a text search looks for: the query and how it is read.
//!
//! The Python original's `core/search.py > compile_pattern` turns every search into one
//! regular expression: a plain query is escaped, "whole words" wraps it in
//! `(?<!\w)(?:…)(?!\w)`, and letter case is ignored unless asked for. The `regex` crate has
//! no look-around, so here the characters around a whole word are matched too
//! (`(?:\A|\W)(…)(?:\W|\z)`) and only the group in the middle is the match: like Python,
//! `a|ab` then finds `ab` in "ab c".
//!
//! Python's `re` takes `i`, `I`, `İ` and `ı` for one another when case is ignored; Unicode
//! simple case folding (the `regex` crate's) keeps `İ` and `ı` apart, so each of the four
//! in the pattern is widened to all four ([`turkish_i`]).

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
    /// For whole words: `regex` with a non-word character in front instead of
    /// "the start of the text", for every search but the first.
    later: Option<Regex>,
}

/// Not a word character: Python's `\W` (a word character is a letter, a digit or `_`).
const NOT_WORD: &str = r"[^\p{L}\p{N}_]";

impl FindPattern {
    /// Read `query` as `options` say. A regular expression that does not parse is an error.
    pub fn new(query: &str, options: FindOptions) -> Result<Self, regex::Error> {
        let mut body = if options.regex {
            query.to_owned()
        } else {
            regex::escape(query)
        };
        if !options.match_case {
            body = turkish_i(&body);
        }
        let flags = if options.match_case { "" } else { "(?i)" };
        if !options.whole_word {
            return Ok(Self {
                regex: Regex::new(&format!("{flags}((?:{body}))"))?,
                later: None,
            });
        }
        let word = |before: &str| format!(r"{flags}{before}((?:{body}))(?:{NOT_WORD}|\z)");
        Ok(Self {
            regex: Regex::new(&word(&format!(r"(?:\A|{NOT_WORD})")))?,
            later: Some(Regex::new(&word(NOT_WORD))?),
        })
    }

    /// The byte ranges of the first `limit` matches in `text`, in order and not
    /// overlapping. Empty matches are no matches.
    pub fn matches(&self, text: &str, limit: usize) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let mut from = 0;
        while found.len() < limit && from <= text.len() {
            // a whole word looks at the character before it too
            let before = text.get(..from).and_then(|head| head.chars().next_back());
            let (regex, look) = match (&self.later, before) {
                (Some(later), Some(before)) => (later, from - before.len_utf8()),
                _ => (&self.regex, from),
            };
            let Some(hit) = regex.captures_at(text, look).and_then(|caps| caps.get(1)) else {
                break;
            };
            if hit.is_empty() {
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

/// The four letters Python's `re` takes for one another when case is ignored.
const TURKISH_I: &str = "iIİı";

/// `pattern` with every literal `i`, `I`, `İ` and `ı` standing for all four, and every class
/// range that holds `i` or `I` holding `İ` and `ı` too. Escapes (with the `{…}` after `\p`,
/// `\x`, `\u`), group flags such as `(?i)` and group names are left as they are.
fn turkish_i(pattern: &str) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len());
    let mut class = 0usize; // how deep in `[…]`
    let mut at = 0;
    // copy chars up to and with `end`
    let through = |out: &mut String, at: &mut usize, end: char| {
        while let Some(&c) = chars.get(*at) {
            out.push(c);
            *at += 1;
            if c == end {
                break;
            }
        }
    };
    while let Some(&c) = chars.get(at) {
        let next = chars.get(at + 1).copied();
        let range_end = chars
            .get(at + 2)
            .copied()
            .filter(|&last| class > 0 && next == Some('-') && last != ']' && last != '\\');
        if c == '\\' {
            out.push(c);
            at += 1;
            if let Some(escaped) = next {
                out.push(escaped);
                at += 1;
                if matches!(escaped, 'p' | 'P' | 'x' | 'u' | 'U') && chars.get(at) == Some(&'{') {
                    through(&mut out, &mut at, '}');
                }
            }
        } else if c == '(' && class == 0 && next == Some('?') {
            out.push_str("(?");
            at += 2;
            if matches!(chars.get(at), Some('P' | '<')) {
                through(&mut out, &mut at, '>');
            } else {
                while let Some(&flag) = chars
                    .get(at)
                    .filter(|f| f.is_ascii_alphabetic() || **f == '-')
                {
                    out.push(flag);
                    at += 1;
                }
            }
        } else if c == '[' && class > 0 && next == Some(':') {
            through(&mut out, &mut at, ']');
        } else if c == '[' {
            class += 1;
            out.push(c);
            at += 1;
        } else if c == ']' && class > 0 {
            class -= 1;
            out.push(c);
            at += 1;
        } else if let Some(last) = range_end {
            out.extend([c, '-', last]);
            if (c..=last).contains(&'i') || (c..=last).contains(&'I') {
                out.push_str("İı");
            }
            at += 3;
        } else if TURKISH_I.contains(c) {
            if class > 0 {
                out.push_str(TURKISH_I);
            } else {
                out.push('[');
                out.push_str(TURKISH_I);
                out.push(']');
            }
            at += 1;
        } else {
            out.push(c);
            at += 1;
        }
    }
    out
}
