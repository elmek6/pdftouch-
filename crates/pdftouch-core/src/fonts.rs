//! Font helpers: character codes, glyph widths, Unicode mapping and glyph availability.
//!
//! Subset fonts only contain the glyphs used in the original document, so every text edit
//! must check that the new characters exist in the font (see [`MissingGlyphs`]).
//!
//! [`FontInfo::load`] reads a font out of a page's resource dictionary: the `/ToUnicode`
//! CMap, the `/Differences` array, the base encoding tables (see [`crate::encodings`])
//! and the glyph widths of both simple and composite fonts. It takes a [`FontDict`],
//! which the PDF object model fills with the entries it has already resolved, so this
//! module stays free of the object model itself.

use std::collections::BTreeMap;
use std::fmt;

use crate::encodings::{BaseEncoding, glyph};
use crate::lexer::{Dict, Object};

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
#[derive(Debug, Clone, PartialEq, Default)]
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
            let Some(&code) = reverse.get(&ch) else {
                return Err(MissingGlyphs::new(&self.base_font, [ch]));
            };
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

// ------------------------------------------------------------------- ToUnicode CMaps

/// A `/ToUnicode` CMap that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CMapError {
    /// A hexadecimal string with an odd number of digits, which is half a byte.
    ///
    /// The Python original raises `ValueError` out of `bytes.fromhex` here, which makes
    /// the whole font fail to load.
    OddHexDigits,
    /// A `bfrange` with the empty destination `<>`, which has no last byte to increment.
    ///
    /// The Python original raises `IndexError` here.
    EmptyRangeDestination,
    /// A character code wider than 32 bits (see `docs/DURUM.md`, known deviations).
    CodeTooLarge,
    /// More than [`MAX_CMAP_CODES`] codes in one CMap: a `bfrange` such as
    /// `<00000000> <FFFFFFFF>` would otherwise fill the memory (see `docs/DURUM.md`,
    /// known deviations).
    TooManyCodes,
}

/// The most codes one `/ToUnicode` CMap may map. A real one holds a few thousand; the
/// whole 16-bit code space is 65 536.
pub const MAX_CMAP_CODES: usize = 1 << 20;

impl fmt::Display for CMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OddHexDigits => f.write_str("a hex string with an odd number of digits"),
            Self::EmptyRangeDestination => f.write_str("a bfrange with an empty destination"),
            Self::CodeTooLarge => f.write_str("a character code wider than 32 bits"),
            Self::TooManyCodes => f.write_str("a CMap that maps too many codes"),
        }
    }
}

impl std::error::Error for CMapError {}

/// Code to Unicode text, read from a `/ToUnicode` CMap.
///
/// The Python original runs four regular expressions over the CMap decoded as Latin-1.
/// This is the same scan by hand, which keeps the core free of a regular expression
/// dependency, and it keeps the regexes' leniency on purpose: the `begin...end` keywords
/// are found as plain text, the entry count before them is ignored, anything that does
/// not look like an entry is skipped, and nothing requires the CMap to be valid
/// PostScript. Our own [`crate::lexer`] would be stricter -- it would reject a stream the
/// Python version happily reads, and it pads an odd hex string where Python fails -- so
/// the comparison would no longer hold.
pub fn parse_to_unicode(data: &[u8]) -> std::result::Result<BTreeMap<u32, String>, CMapError> {
    let mut out = BTreeMap::new();

    for block in blocks(data, b"beginbfchar", b"endbfchar") {
        let mut at = 0;
        while at < block.len() {
            match hex_pair(block, at) {
                Some((code, text, end)) => {
                    out.insert(hex_code(code)?, utf16be_lossy(&hex_bytes(text)?));
                    at = end;
                }
                None => at += 1,
            }
        }
    }

    for block in blocks(data, b"beginbfrange", b"endbfrange") {
        let mut at = 0;
        while at < block.len() {
            let Some((lo, hi, target, end)) = hex_range(block, at) else {
                at += 1;
                continue;
            };
            at = end;
            let (lo, hi) = (hex_code(lo)?, hex_code(hi)?);
            match target {
                // the array runs as far as it runs; `hi` is not consulted, as in Python
                RangeTarget::List(items) => {
                    for (i, text) in hex_strings(items).into_iter().enumerate() {
                        if out.len() >= MAX_CMAP_CODES {
                            return Err(CMapError::TooManyCodes);
                        }
                        let code = u32::try_from(u64::from(lo) + i as u64)
                            .map_err(|_| CMapError::CodeTooLarge)?;
                        out.insert(code, utf16be_lossy(&hex_bytes(text)?));
                    }
                }
                RangeTarget::Base(digits) => {
                    let base = hex_bytes(digits)?;
                    if hi < lo {
                        continue; // an empty range, as in Python's range(hi - lo + 1)
                    }
                    let Some((&last, head)) = base.split_last() else {
                        return Err(CMapError::EmptyRangeDestination);
                    };
                    let wanted = usize::try_from(hi - lo).unwrap_or(usize::MAX);
                    if out.len().saturating_add(wanted) >= MAX_CMAP_CODES {
                        return Err(CMapError::TooManyCodes);
                    }
                    for i in 0..=(hi - lo) {
                        // the specification increments the last byte only, and it wraps
                        let mut text = head.to_vec();
                        text.push(last.wrapping_add((i & 0xFF) as u8));
                        out.insert(lo + i, utf16be_lossy(&text));
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Where a `bfrange` entry sends its codes.
enum RangeTarget<'a> {
    /// `<0041>`: this text, with the last byte incremented for every code in the range.
    Base(&'a [u8]),
    /// `[<0041> <0042>]`: one text per code, from the start of the range on.
    List(&'a [u8]),
}

/// The text between every `start` and the next `end`, as `re.findall(r'start(.*?)end')`.
fn blocks<'a>(data: &'a [u8], start: &[u8], end: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = find(data, start, at) {
        let body = open + start.len();
        let Some(close) = find(data, end, body) else {
            break; // an unterminated block matches nothing at all
        };
        let Some(text) = data.get(body..close) else {
            break;
        };
        out.push(text);
        at = close + end.len();
    }
    out
}

/// The offset of `needle` at or after `from`.
fn find(data: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let rest = data.get(from..)?;
    if needle.len() > rest.len() {
        return None;
    }
    rest.windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

/// `<([0-9A-Fa-f]{least,})>` at `at`: the digits and the offset after the `>`.
fn hex_string(data: &[u8], at: usize, least: usize) -> Option<(&[u8], usize)> {
    if data.get(at) != Some(&b'<') {
        return None;
    }
    let start = at + 1;
    let mut end = start;
    while data.get(end).is_some_and(u8::is_ascii_hexdigit) {
        end += 1;
    }
    if end - start < least || data.get(end) != Some(&b'>') {
        return None;
    }
    Some((data.get(start..end)?, end + 1))
}

/// Every `<hex>` in a stretch of CMap text, as `re.findall(r'<([0-9A-Fa-f]*)>')`.
fn hex_strings(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        match hex_string(data, at, 0) {
            Some((digits, end)) => {
                out.push(digits);
                at = end;
            }
            None => at += 1,
        }
    }
    out
}

/// `<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]*)>` at `at`, a `bfchar` entry.
fn hex_pair(data: &[u8], at: usize) -> Option<(&[u8], &[u8], usize)> {
    let (code, after_code) = hex_string(data, at, 1)?;
    let (text, end) = hex_string(data, skip_space(data, after_code), 0)?;
    Some((code, text, end))
}

/// `<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*(<[0-9A-Fa-f]*>|\[[^\]]*\])`, a `bfrange` entry.
fn hex_range(data: &[u8], at: usize) -> Option<(&[u8], &[u8], RangeTarget<'_>, usize)> {
    let (lo, after_lo) = hex_string(data, at, 1)?;
    let (hi, after_hi) = hex_string(data, skip_space(data, after_lo), 1)?;
    let third = skip_space(data, after_hi);
    if let Some((digits, end)) = hex_string(data, third, 0) {
        return Some((lo, hi, RangeTarget::Base(digits), end));
    }
    if data.get(third) == Some(&b'[') {
        let close = find(data, b"]", third + 1)?;
        return Some((
            lo,
            hi,
            RangeTarget::List(data.get(third + 1..close)?),
            close + 1,
        ));
    }
    None
}

/// Past the bytes a Python regular expression counts as `\s` in a Latin-1 decoded CMap.
fn skip_space(data: &[u8], mut at: usize) -> usize {
    while data
        .get(at)
        .is_some_and(|&byte| matches!(byte, 0x09..=0x0D | 0x1C..=0x20 | 0x85 | 0xA0))
    {
        at += 1;
    }
    at
}

/// `int(digits, 16)` as a character code.
///
/// A code wider than 32 bits cannot address a glyph in a one or two byte font. The Python
/// original keeps it in its dictionary, where only a broken font could ever reach it;
/// here it is an error (`docs/DURUM.md`, known deviations).
fn hex_code(digits: &[u8]) -> std::result::Result<u32, CMapError> {
    let mut value: u32 = 0;
    for &digit in digits {
        value = value
            .checked_mul(16)
            .and_then(|shifted| shifted.checked_add(hex_value(digit)))
            .ok_or(CMapError::CodeTooLarge)?;
    }
    Ok(value)
}

/// `bytes.fromhex(digits)`.
fn hex_bytes(digits: &[u8]) -> std::result::Result<Vec<u8>, CMapError> {
    if !digits.len().is_multiple_of(2) {
        return Err(CMapError::OddHexDigits);
    }
    Ok(digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| ((hex_value(pair[0]) << 4) | hex_value(pair[1])) as u8)
        .collect())
}

/// The value of one hexadecimal digit; the scanners only ever pass digits.
fn hex_value(digit: u8) -> u32 {
    char::from(digit).to_digit(16).unwrap_or(0)
}

/// `data.decode('utf-16-be', 'replace')`.
///
/// An unpaired surrogate becomes one replacement character, and so does a trailing odd
/// byte -- exactly what Python's decoder does.
pub(crate) fn utf16be_lossy(data: &[u8]) -> String {
    let units = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair));
    let mut out: String = char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(REPLACEMENT))
        .collect();
    if !data.len().is_multiple_of(2) {
        out.push(REPLACEMENT);
    }
    out
}

// ------------------------------------------------------------------------- loading

/// A font dictionary, as loading needs it once the PDF object model has resolved it.
///
/// `lopdf` fills this in stage B0; the comparison dumper and the tests fill it by hand.
/// Every indirect reference the loader looks at must already be resolved: `/Encoding`,
/// `/FontDescriptor`, `/Widths`, `/W` and `/DW`.
///
/// The Python original also keeps the dictionary itself on the `FontInfo`, but never
/// reads it again, so nothing here does either.
#[derive(Debug, Clone, Default)]
pub struct FontDict {
    /// The font dictionary's own entries: `/Subtype`, `/BaseFont`, `/Encoding`, and for a
    /// simple font `/FirstChar`, `/Widths`, `/FontDescriptor`.
    pub entries: Dict,
    /// `/DescendantFonts[0]`, the CIDFont that carries a Type0 font's widths.
    pub descendant: Option<Dict>,
    /// The decoded bytes of the `/ToUnicode` stream, when the font has a readable one.
    pub to_unicode: Option<Vec<u8>>,
}

/// A font dictionary that cannot be read.
///
/// The Python original raises whatever the broken entry happens to raise and `load_fonts`
/// keeps the exception in place of the font; this names the reasons instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// A `/Type0` font with no usable `/DescendantFonts` entry.
    NoDescendantFont,
    /// An entry that must be a number is something else.
    NotANumber(&'static str),
    /// An entry that must be an array is something else.
    NotAnArray(&'static str),
    /// A `/W` array that ends in the middle of an entry.
    TruncatedWidths,
    /// The `/ToUnicode` CMap could not be read.
    CMap(CMapError),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDescendantFont => f.write_str("a Type0 font without a descendant font"),
            Self::NotANumber(key) => write!(f, "/{key} is not a number"),
            Self::NotAnArray(key) => write!(f, "/{key} is not an array"),
            Self::TruncatedWidths => f.write_str("the /W array ends in the middle of an entry"),
            Self::CMap(error) => write!(f, "the /ToUnicode CMap has {error}"),
        }
    }
}

impl std::error::Error for FontError {}

impl From<CMapError> for FontError {
    fn from(error: CMapError) -> Self {
        Self::CMap(error)
    }
}

/// Result of loading a font.
type LoadResult<T> = std::result::Result<T, FontError>;

impl FontInfo {
    /// Read a font out of a page's resource dictionary.
    pub fn load(resource_name: impl Into<String>, font: &FontDict) -> LoadResult<Self> {
        let entries = &font.entries;
        let is_type0 = entries.get("Subtype").and_then(Object::as_name) == Some("Type0");
        let base_font = entries
            .get("BaseFont")
            .and_then(Object::as_name)
            .unwrap_or_default()
            .to_owned();

        let encoding = entries.get("Encoding");
        // only a name tells us the CMap; a dictionary is a simple font's encoding table
        let encoding_name = encoding.and_then(Object::as_name);
        let cmap_supported =
            !is_type0 || matches!(encoding_name, Some("Identity-H" | "Identity-V"));

        // a Type0 font keeps its widths and its descriptor one level down
        let descendant = match (is_type0, font.descendant.as_ref()) {
            (true, Some(dict)) => dict,
            (true, None) => return Err(FontError::NoDescendantFont),
            (false, _) => entries,
        };
        let descriptor = descendant.get("FontDescriptor").and_then(as_dict);

        let to_unicode = match &font.to_unicode {
            Some(data) => parse_to_unicode(data)?,
            None => BTreeMap::new(),
        };

        let mut widths = BTreeMap::new();
        let mut default_width = 0.0;
        let mut has_widths = true;
        if is_type0 {
            default_width = match descendant.get("DW") {
                Some(value) => number("DW", value)?,
                None => 1000.0,
            };
            load_cid_widths(descendant, &mut widths)?;
        } else if let Some(value) = entries.get("Widths") {
            let first = match entries.get("FirstChar") {
                Some(value) => integer("FirstChar", value)?,
                None => 0,
            };
            for (i, width) in as_array("Widths", value)?.iter().enumerate() {
                put_width(&mut widths, first + i as i64, number("Widths", width)?);
            }
            default_width = match descriptor.and_then(|dict| dict.get("MissingWidth")) {
                Some(value) => number("MissingWidth", value)?,
                None => 0.0,
            };
        } else {
            has_widths = false; // a standard 14 font: the widths live in the viewer
        }

        let mut simple_map = BTreeMap::new();
        if !is_type0 {
            load_simple_encoding(encoding, encoding_name, &mut simple_map)?;
        }

        Ok(Self {
            resource_name: resource_name.into(),
            is_type0,
            vertical: encoding_name == Some("Identity-V"),
            embedded: descriptor.is_some_and(|dict| {
                ["FontFile", "FontFile2", "FontFile3"]
                    .iter()
                    .any(|key| dict.get(key).is_some())
            }),
            subset: has_subset_prefix(&base_font),
            base_font,
            cmap_supported,
            has_widths,
            code_bytes: if is_type0 {
                CodeBytes::Two
            } else {
                CodeBytes::One
            },
            default_width,
            widths,
            to_unicode,
            simple_map,
        })
    }
}

/// The largest character code a show operation can make: two bytes.
const MAX_CID: u32 = 0xFFFF;

/// A Type0 font's `/W` array: `[ first [w ...] | first last w ]*`.
fn load_cid_widths(descendant: &Dict, widths: &mut BTreeMap<u32, f64>) -> LoadResult<()> {
    let array = match descendant.get("W") {
        Some(value) => as_array("W", value)?,
        None => &[],
    };
    let mut i = 0;
    while i < array.len() {
        let first_item = array.get(i).ok_or(FontError::TruncatedWidths)?;
        let first = integer("W", first_item)?;
        let second = array.get(i + 1).ok_or(FontError::TruncatedWidths)?;
        match second {
            Object::Array(items) => {
                for (k, width) in items.iter().enumerate() {
                    put_width(widths, first.saturating_add(k as i64), number("W", width)?);
                }
                i += 2;
            }
            _ => {
                let last = integer("W", second)?;
                let third = array.get(i + 2).ok_or(FontError::TruncatedWidths)?;
                let width = number("W", third)?;
                // a range that reaches past a character code is clipped, not skipped; no show
                // operation makes a code of more than two bytes, so nothing beyond them is
                // ever asked for, and `[0 4294967295 w]` must not fill the memory
                for code in first.max(0)..=last.min(i64::from(MAX_CID)) {
                    put_width(widths, code, width);
                }
                i += 3;
            }
        }
    }
    Ok(())
}

/// A simple font's code to character table: a base encoding, then `/Differences`.
fn load_simple_encoding(
    encoding: Option<&Object>,
    encoding_name: Option<&str>,
    simple_map: &mut BTreeMap<u32, String>,
) -> LoadResult<()> {
    let table = match encoding {
        // a dictionary encoding names its base inside, and means cp1252 without one
        Some(Object::Dict(dict)) => {
            BaseEncoding::from_name(dict.get("BaseEncoding").and_then(Object::as_name))
        }
        _ => BaseEncoding::from_name(encoding_name),
    };
    for code in 32..=u8::MAX {
        if let Some(ch) = table.decode(code) {
            simple_map.insert(u32::from(code), ch.to_string());
        }
    }

    let Some(Object::Dict(dict)) = encoding else {
        return Ok(());
    };
    let Some(value) = dict.get("Differences") else {
        return Ok(());
    };
    // `[ 65 /A /B 200 /Scedilla ]`: a number sets the code, every name takes the next one
    let mut code: i64 = 0;
    for item in as_array("Differences", value)? {
        let Object::Name(name) = item else {
            code = integer("Differences", item)?;
            continue;
        };
        if let Ok(key) = u32::try_from(code) {
            match glyph(name.as_str()) {
                Some(ch) => simple_map.insert(key, ch.to_string()),
                // a glyph this program does not know leaves the code with no character
                None => simple_map.remove(&key),
            };
        }
        code = code.saturating_add(1);
    }
    Ok(())
}

/// Whether a base font name carries a subset prefix, `^[A-Z]{6}\+`.
fn has_subset_prefix(base_font: &str) -> bool {
    let bytes = base_font.as_bytes();
    match (bytes.get(..6), bytes.get(6)) {
        (Some(prefix), Some(b'+')) => prefix.iter().all(u8::is_ascii_uppercase),
        _ => false,
    }
}

/// Record a width, skipping a code that no show operation could ever produce.
///
/// The Python original keeps a negative or oversized code in its dictionary, where only
/// [`FontInfo::width`] and [`FontInfo::glyph_present`] would look, and both are only ever
/// asked about codes that came out of one or two bytes. Skipping it is the same thing.
fn put_width(widths: &mut BTreeMap<u32, f64>, code: i64, width: f64) {
    if let Ok(code) = u32::try_from(code) {
        widths.insert(code, width);
    }
}

/// `float(value)`.
fn number(key: &'static str, value: &Object) -> LoadResult<f64> {
    value.as_f64().ok_or(FontError::NotANumber(key))
}

/// `int(value)`, which truncates a real towards zero. PDF reals are finite.
fn integer(key: &'static str, value: &Object) -> LoadResult<i64> {
    match *value {
        Object::Int(int) => Ok(int),
        Object::Real(real) => Ok(real.trunc() as i64),
        _ => Err(FontError::NotANumber(key)),
    }
}

/// The entries of an array.
fn as_array<'a>(key: &'static str, value: &'a Object) -> LoadResult<&'a [Object]> {
    match value {
        Object::Array(items) => Ok(items),
        _ => Err(FontError::NotAnArray(key)),
    }
}

/// The entries of a dictionary, or nothing when the value is something else.
fn as_dict(value: &Object) -> Option<&Dict> {
    match value {
        Object::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// Every font of a page's resources, loaded or not.
///
/// The Python original's `load_fonts` keeps the exception where the font should be, so a
/// text edit on a broken font says "font could not be loaded" instead of silently using a
/// different one. This keeps that distinction: [`FontTable::get`] answers `None` both for
/// a font that is not there and for one that failed, and [`FontTable::error`] says which.
#[derive(Debug, Clone, Default)]
pub struct FontTable {
    fonts: BTreeMap<String, std::result::Result<FontInfo, FontError>>,
}

impl FontTable {
    /// Load every font of a resource dictionary, keyed by resource name without the slash.
    pub fn load(fonts: impl IntoIterator<Item = (String, FontDict)>) -> Self {
        Self {
            fonts: fonts
                .into_iter()
                .map(|(name, dict)| {
                    let font = FontInfo::load(name.clone(), &dict);
                    (name, font)
                })
                .collect(),
        }
    }

    /// The font with this resource name, if it is there and it loaded.
    pub fn get(&self, name: &str) -> Option<&FontInfo> {
        self.fonts.get(name)?.as_ref().ok()
    }

    /// Why the font with this resource name did not load.
    pub fn error(&self, name: &str) -> Option<&FontError> {
        self.fonts.get(name)?.as_ref().err()
    }

    /// Whether the resources name a font at all, loaded or not.
    pub fn contains(&self, name: &str) -> bool {
        self.fonts.contains_key(name)
    }

    /// Every resource name, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.fonts.keys().map(String::as_str)
    }

    /// The fonts that loaded, for the font list of the properties panel.
    pub fn loaded(&self) -> impl Iterator<Item = (&str, &FontInfo)> {
        self.fonts
            .iter()
            .filter_map(|(name, font)| Some((name.as_str(), font.as_ref().ok()?)))
    }

    /// How many fonts the resources name.
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// Whether the resources name no font at all.
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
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
