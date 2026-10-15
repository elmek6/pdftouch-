//! Font helpers: character codes, glyph widths, Unicode mapping and glyph availability.
//!
//! Subset fonts only contain the glyphs used in the original document, so every text edit
//! must check that the new characters exist in the font (see [`MissingGlyphs`]).
//!
//! Reading a [`FontInfo`] out of a PDF font dictionary needs the PDF object model and
//! arrives with the rest of `fonts.py` in stage A4; what is here is everything the
//! interpreter and the editor ask of a font once it is loaded.

use std::collections::BTreeMap;
use std::fmt;

/// The replacement character shown for a code with no Unicode mapping.
pub const REPLACEMENT: char = '\u{FFFD}';

/// How many bytes one character code takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CodeBytes {
    /// A simple font: one byte per code. The default, as in the Python original.
    #[default]
    One,
    /// A composite (Type0) font: two bytes per code.
    Two,
}

impl CodeBytes {
    /// The number of bytes one code takes.
    pub fn bytes(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

/// Text a font cannot write, because the glyphs are not in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingGlyphs {
    /// The font that is missing them.
    pub font_name: String,
    /// The offending characters, sorted and without duplicates.
    pub chars: String,
}

impl MissingGlyphs {
    /// Collect the characters into the sorted, deduplicated form the message shows.
    pub fn new(font_name: impl Into<String>, chars: impl IntoIterator<Item = char>) -> Self {
        let mut unique: Vec<char> = chars.into_iter().collect();
        unique.sort_unstable();
        unique.dedup();
        Self {
            font_name: font_name.into(),
            chars: unique.into_iter().collect(),
        }
    }
}

impl fmt::Display for MissingGlyphs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Font {} does not contain: {:?}",
            self.font_name, self.chars
        )
    }
}

impl std::error::Error for MissingGlyphs {}

/// One font of a page's resources, as far as editing needs it.
///
/// The maps are ordered so that [`FontInfo::encode`] picks the same code as the Python
/// original (the lowest code that maps to a character) and
/// [`FontInfo::available_chars`] returns a sorted string.
#[derive(Debug, Clone, Default)]
pub struct FontInfo {
    /// The name the page's resource dictionary gives it, without the slash.
    pub resource_name: String,
    /// `/BaseFont` without the slash, including any subset prefix.
    pub base_font: String,
    /// Whether this is a composite (Type0) font.
    pub is_type0: bool,
    /// Whether the encoding is `/Identity-V`, which this program cannot edit yet.
    pub vertical: bool,
    /// Whether a font program is embedded in the file.
    pub embedded: bool,
    /// Whether the base font name carries a six-letter subset prefix.
    pub subset: bool,
    /// Whether the encoding is one this program can map text through.
    pub cmap_supported: bool,
    /// Whether the font declares glyph widths at all (a standard 14 font may not).
    pub has_widths: bool,
    /// Bytes per character code.
    pub code_bytes: CodeBytes,
    /// Width used for a code that `widths` does not list, in 1/1000 em.
    pub default_width: f64,
    /// Glyph widths by code, in 1/1000 em.
    pub widths: BTreeMap<u32, f64>,
    /// Code to Unicode, from the font's `/ToUnicode` CMap.
    pub to_unicode: BTreeMap<u32, String>,
    /// Code to character for simple fonts without `/ToUnicode`.
    pub simple_map: BTreeMap<u32, String>,
}

impl FontInfo {
    /// The character codes in a show operation's bytes.
    ///
    /// A trailing odd byte of a two-byte font is dropped, as in the Python original.
    pub fn codes(&self, data: &[u8]) -> Vec<u32> {
        match self.code_bytes {
            CodeBytes::One => data.iter().map(|&b| u32::from(b)).collect(),
            CodeBytes::Two => data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u32::from(u16::from_be_bytes(*pair)))
                .collect(),
        }
    }

    /// The width of one code, in 1/1000 em.
    pub fn width(&self, code: u32) -> f64 {
        self.widths
            .get(&code)
            .copied()
            .unwrap_or(self.default_width)
    }

    /// Read a show operation's bytes as text.
    pub fn decode(&self, data: &[u8]) -> String {
        let mut out = String::new();
        for code in self.codes(data) {
            if let Some(text) = self.to_unicode.get(&code) {
                out.push_str(text);
            } else if let Some(text) = (!self.is_type0)
                .then(|| self.simple_map.get(&code))
                .flatten()
            {
                out.push_str(text);
            } else {
                out.push(REPLACEMENT);
            }
        }
        out
    }

    /// Every character this font can write, sorted.
    pub fn available_chars(&self) -> String {
        let source = if self.to_unicode.is_empty() {
            &self.simple_map
        } else {
            &self.to_unicode
        };
        let mut chars: Vec<char> = source
            .iter()
            .filter(|(code, text)| text.chars().count() == 1 && self.glyph_present(**code))
            .filter_map(|(_, text)| text.chars().next())
            .collect();
        chars.sort_unstable();
        chars.dedup();
        chars.into_iter().collect()
    }

    /// Whether the font really carries the glyph for a code.
    ///
    /// CID subsets are taken at their word: their `/ToUnicode` map lists exactly the glyphs
    /// that were kept.
    pub fn glyph_present(&self, code: u32) -> bool {
        if !self.has_widths || self.is_type0 {
            return true;
        }
        match self.widths.get(&code) {
            Some(&width) => width > 0.0 || code == 32,
            None => false,
        }
    }

    /// Encode text for a show operation, or report the characters the font lacks.
    pub fn encode(&self, text: &str) -> Result<Vec<u8>, MissingGlyphs> {
        if !self.cmap_supported {
            return Err(MissingGlyphs::new(&self.base_font, text.chars()));
        }
        let reverse = self.reverse_map();
        let missing: Vec<char> = text
            .chars()
            .filter(|ch| !reverse.contains_key(ch))
            .collect();
        if !missing.is_empty() {
            return Err(MissingGlyphs::new(&self.base_font, missing));
        }
        let mut out = Vec::with_capacity(text.chars().count() * self.code_bytes.bytes());
        for ch in text.chars() {
            let code = reverse[&ch];
            match self.code_bytes {
                CodeBytes::One => out.push(code as u8),
                CodeBytes::Two => out.extend_from_slice(&(code as u16).to_be_bytes()),
            }
        }
        Ok(out)
    }

    /// Character to code, preferring the lowest code when several map to one character.
    fn reverse_map(&self) -> BTreeMap<char, u32> {
        let source = if self.to_unicode.is_empty() {
            &self.simple_map
        } else {
            &self.to_unicode
        };
        let mut reverse = BTreeMap::new();
        // highest code first, so the lowest one is written last and wins
        for (&code, text) in source.iter().rev() {
            if !self.glyph_present(code) {
                continue;
            }
            if let Some(ch) = text.chars().next().filter(|_| text.chars().count() == 1) {
                reverse.insert(ch, code);
            }
        }
        reverse
    }

    /// The font as the properties panel shows it: base font, embedded, subset.
    pub fn label(&self) -> String {
        format!(
            "{} ({}{})",
            self.base_font,
            if self.embedded {
                "embedded"
            } else {
                "not embedded"
            },
            if self.subset { ", subset" } else { "" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A simple font with widths for the codes of "AB ".
    fn simple() -> FontInfo {
        FontInfo {
            resource_name: "F1".to_owned(),
            base_font: "Helvetica".to_owned(),
            has_widths: true,
            code_bytes: CodeBytes::One,
            cmap_supported: true,
            default_width: 0.0,
            widths: [(32, 278.0), (65, 667.0), (66, 667.0), (67, 0.0)]
                .into_iter()
                .collect(),
            simple_map: [(32, " "), (65, "A"), (66, "B"), (67, "C")]
                .into_iter()
                .map(|(c, t)| (c, t.to_owned()))
                .collect(),
            ..FontInfo::default()
        }
    }

    /// A Type0 subset whose ToUnicode map lists the kept glyphs.
    fn composite() -> FontInfo {
        FontInfo {
            resource_name: "F2".to_owned(),
            base_font: "ABCDEF+Arial".to_owned(),
            is_type0: true,
            subset: true,
            embedded: true,
            has_widths: true,
            cmap_supported: true,
            code_bytes: CodeBytes::Two,
            default_width: 1000.0,
            widths: [(3, 500.0), (4, 600.0)].into_iter().collect(),
            to_unicode: [(3, "X"), (4, "Y")]
                .into_iter()
                .map(|(c, t)| (c, t.to_owned()))
                .collect(),
            ..FontInfo::default()
        }
    }

    #[test]
    fn simple_fonts_read_one_byte_per_code() {
        let font = simple();
        assert_eq!(font.codes(b"AB "), [65, 66, 32]);
        assert_eq!(font.decode(b"AB "), "AB ");
        assert_eq!(font.width(65), 667.0);
        assert_eq!(font.width(200), 0.0);
    }

    #[test]
    fn composite_fonts_read_two_bytes_per_code() {
        let font = composite();
        assert_eq!(font.codes(b"\x00\x03\x00\x04"), [3, 4]);
        assert_eq!(font.decode(b"\x00\x03\x00\x04"), "XY");
        // a trailing odd byte is dropped
        assert_eq!(font.codes(b"\x00\x03\x00"), [3]);
        assert_eq!(font.width(3), 500.0);
        assert_eq!(font.width(9), 1000.0);
    }

    #[test]
    fn an_unmapped_code_decodes_to_the_replacement_character() {
        let font = simple();
        assert_eq!(font.decode(b"A\x01"), "A\u{FFFD}");
        // a Type0 font never falls back to the simple map
        let mut font = composite();
        font.simple_map.insert(5, "Z".to_owned());
        assert_eq!(font.decode(b"\x00\x05"), "\u{FFFD}");
    }

    #[test]
    fn a_zero_width_glyph_counts_as_absent() {
        let font = simple();
        assert!(font.glyph_present(65));
        assert!(!font.glyph_present(67)); // width 0
        assert!(!font.glyph_present(99)); // no width at all
        assert_eq!(font.available_chars(), " AB");
    }

    #[test]
    fn a_font_without_widths_is_taken_at_its_word() {
        let mut font = simple();
        font.has_widths = false;
        assert!(font.glyph_present(99));
    }

    #[test]
    fn a_cid_subset_trusts_its_tounicode_map() {
        let font = composite();
        assert!(font.glyph_present(3));
        assert!(font.glyph_present(999));
        assert_eq!(font.available_chars(), "XY");
    }

    #[test]
    fn encoding_uses_the_lowest_code_for_a_character() {
        let mut font = simple();
        font.simple_map.insert(97, "A".to_owned());
        font.widths.insert(97, 500.0);
        assert_eq!(font.encode("A").unwrap(), b"A"); // code 65, not 97
    }

    #[test]
    fn encoding_reports_every_missing_character_once() {
        let font = simple();
        let error = font.encode("AÇÇB!").unwrap_err();
        assert_eq!(error.font_name, "Helvetica");
        assert_eq!(error.chars, "!Ç");
        assert!(error.to_string().contains("Helvetica"));
    }

    #[test]
    fn an_unsupported_cmap_rejects_every_character() {
        let mut font = composite();
        font.cmap_supported = false;
        assert_eq!(font.encode("XY").unwrap_err().chars, "XY");
    }

    #[test]
    fn composite_encoding_writes_two_bytes_per_character() {
        assert_eq!(composite().encode("YX").unwrap(), b"\x00\x04\x00\x03");
    }

    #[test]
    fn the_label_says_embedded_and_subset() {
        assert_eq!(composite().label(), "ABCDEF+Arial (embedded, subset)");
        assert_eq!(simple().label(), "Helvetica (not embedded)");
    }
}
