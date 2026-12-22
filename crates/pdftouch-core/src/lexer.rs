//! Content stream tokenizer that keeps the byte range of every instruction.
//!
//! Byte ranges make surgical edits possible: an edit replaces exactly the bytes of the
//! instructions it touches, and every other byte of the stream stays identical.

use std::fmt;

/// Bytes PDF treats as whitespace: space, tab, CR, LF, form feed, NUL.
pub const WHITESPACE: &[u8] = b" \t\r\n\x0c\x00";

/// Bytes PDF treats as delimiters.
pub const DELIMITERS: &[u8] = b"()<>[]{}/%";

fn is_whitespace(c: u8) -> bool {
    WHITESPACE.contains(&c)
}

fn is_delimiter(c: u8) -> bool {
    DELIMITERS.contains(&c)
}

/// A PDF name such as `/F1`, stored without the slash.
///
/// The text is the latin-1 decoding of the raw name bytes with `#xx` escapes resolved, so
/// every character fits in one byte again when written back out.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// Wrap already decoded name text.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The name text, without the slash.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Write the name as PDF syntax, with the slash: `/F1`.
    ///
    /// Like the Python original this does not re-escape anything; names that came out of
    /// the lexer round-trip, hand-built names are written as given.
    pub fn to_pdf(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.0.len() + 1);
        out.push(b'/');
        for ch in self.0.chars() {
            debug_assert!(ch as u32 <= 0xFF, "name is not latin-1: {ch:?}");
            out.push(ch as u32 as u8);
        }
        out
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A PDF string, either literal `(abc)` or hexadecimal `<616263>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfString {
    /// The decoded bytes.
    pub data: Vec<u8>,
    /// Whether the source used hexadecimal syntax.
    pub hex: bool,
}

impl PdfString {
    /// A literal string.
    pub fn literal(data: impl Into<Vec<u8>>) -> Self {
        Self {
            data: data.into(),
            hex: false,
        }
    }

    /// A hexadecimal string.
    pub fn hex(data: impl Into<Vec<u8>>) -> Self {
        Self {
            data: data.into(),
            hex: true,
        }
    }
}

/// An order preserving PDF dictionary.
///
/// Content stream dictionaries are tiny, so lookup is a linear scan; insertion order is
/// kept because serialization has to reproduce it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dict(Vec<(Name, Object)>);

impl Dict {
    /// An empty dictionary.
    pub fn new() -> Self {
        Self(Vec::new())
    }

    /// Set a key, replacing the value in place if the key is already present.
    pub fn insert(&mut self, key: Name, value: Object) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => self.0.push((key, value)),
        }
    }

    /// The value of one key.
    pub fn get(&self, key: &str) -> Option<&Object> {
        self.0
            .iter()
            .find(|(k, _)| k.as_str() == key)
            .map(|(_, v)| v)
    }

    /// The value of the first of several keys that is present, for PDF's abbreviated
    /// inline image names (`W` and `Width` mean the same thing).
    pub fn get_any(&self, keys: &[&str]) -> Option<&Object> {
        keys.iter().find_map(|k| self.get(k))
    }

    /// Entries in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &Object)> {
        self.0.iter().map(|(k, v)| (k, v))
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the dictionary has no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<K: Into<String>, const N: usize> From<[(K, Object); N]> for Dict {
    fn from(entries: [(K, Object); N]) -> Self {
        let mut dict = Self::new();
        for (key, value) in entries {
            dict.insert(Name::new(key), value);
        }
        dict
    }
}

/// An operand of a content stream instruction.
///
/// Integers and reals stay apart because serialization differs: `1` must not become `1.0`.
#[derive(Debug, Clone, PartialEq)]
pub enum Object {
    /// A name, `/F1`.
    Name(Name),
    /// A string, `(abc)` or `<616263>`.
    Str(PdfString),
    /// An integer.
    Int(i64),
    /// A real number.
    Real(f64),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
    /// An array, `[1 2 3]`.
    Array(Vec<Object>),
    /// A dictionary, `<< /W 1 >>`.
    Dict(Dict),
}

impl Object {
    /// The name text, if this is a name.
    pub fn as_name(&self) -> Option<&str> {
        match self {
            Self::Name(n) => Some(n.as_str()),
            _ => None,
        }
    }

    /// The value as a number, for the many operands that accept either form.
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Int(i) => Some(i as f64),
            Self::Real(r) => Some(r),
            _ => None,
        }
    }

    /// The value, if this is an integer.
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Int(i) => Some(i),
            _ => None,
        }
    }
}

/// An inline image: the dictionary between `BI` and `ID`, and the bytes between `ID` and `EI`.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineImage {
    /// The image dictionary, keyed by PDF name (`W`, `H`, `CS`, ...).
    pub params: Dict,
    /// The raw image data.
    pub data: Vec<u8>,
}

/// One content stream instruction with the byte range it occupies.
#[derive(Debug, Clone, PartialEq)]
pub struct Instruction {
    /// The operator, for example `Tf`. PDF operators are an external format and stay text.
    pub op: String,
    /// The operands that preceded the operator.
    pub operands: Vec<Object>,
    /// Byte offset of the first operand, or of the operator when there are none.
    pub start: usize,
    /// Byte offset just after the operator.
    pub end: usize,
    /// The image, for `BI` only.
    pub inline: Option<InlineImage>,
}

/// What [`Lexer::read_object`] found: an operand, or an operator that ends an instruction.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// An operand.
    Object(Object),
    /// An operator.
    Operator(String),
}

/// A content stream that cannot be tokenized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentError {
    /// An array was still open at the end of the stream.
    UnterminatedArray,
    /// An operator appeared where only operands are allowed.
    OperatorInArray(String),
    /// A closing delimiter with nothing to close.
    UnexpectedByte {
        /// The offending byte.
        byte: u8,
        /// Its offset.
        at: usize,
    },
    /// A token with no characters, which means the scanner could not advance.
    EmptyToken(usize),
    /// A literal string was still open at the end of the stream.
    UnterminatedString,
    /// A hexadecimal string had no closing `>`.
    UnterminatedHexString,
    /// A dictionary had no closing `>>`.
    UnterminatedDict,
    /// An inline image had no `EI`.
    InlineImageWithoutEi,
    /// A dictionary key that is neither a name nor a bare keyword.
    InvalidDictKey(usize),
    /// Arrays and dictionaries are nested deeper than [`MAX_NESTING`].
    TooDeep,
    /// The stream ended where a token was expected.
    UnexpectedEnd,
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnterminatedArray => f.write_str("unterminated array"),
            Self::TooDeep => f.write_str("arrays and dictionaries nested too deep"),
            Self::OperatorInArray(op) => write!(f, "operator {op:?} inside array"),
            Self::UnexpectedByte { byte, at } => {
                write!(f, "unexpected {:?} at {at}", *byte as char)
            }
            Self::EmptyToken(at) => write!(f, "empty token at {at}"),
            Self::UnterminatedString => f.write_str("unterminated string"),
            Self::UnterminatedHexString => f.write_str("unterminated hex string"),
            Self::UnterminatedDict => f.write_str("unterminated dictionary"),
            Self::InlineImageWithoutEi => f.write_str("inline image without EI"),
            Self::InvalidDictKey(at) => write!(f, "invalid dictionary key at {at}"),
            Self::UnexpectedEnd => f.write_str("unexpected end of stream"),
        }
    }
}

impl std::error::Error for ContentError {}

/// Result of a tokenization step.
pub type Result<T> = std::result::Result<T, ContentError>;

/// How deep arrays and dictionaries may nest; hostile streams must not exhaust the stack.
pub const MAX_NESTING: usize = 64;

/// The tokenizer.
pub struct Lexer<'a> {
    d: &'a [u8],
    p: usize,
    level: usize,
}

impl<'a> Lexer<'a> {
    /// Start at the beginning of a content stream.
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            d: data,
            p: 0,
            level: 0,
        }
    }

    /// The current byte offset.
    pub fn offset(&self) -> usize {
        self.p
    }

    // ------------------------------------------------------------------ helpers

    /// The bytes from the cursor on (empty when the cursor is past the end).
    fn rest(&self) -> &'a [u8] {
        self.d.get(self.p..).unwrap_or_default()
    }

    /// Skip whitespace and `%` comments.
    pub fn skip_ws(&mut self) {
        while let Some(&c) = self.d.get(self.p) {
            if is_whitespace(c) {
                self.p += 1;
            } else if c == 0x25 {
                // % comment runs to the end of the line
                while let Some(&c) = self.d.get(self.p) {
                    if c == b'\r' || c == b'\n' {
                        break;
                    }
                    self.p += 1;
                }
            } else {
                break;
            }
        }
    }

    /// Read a run of regular characters: everything up to whitespace or a delimiter.
    fn regular(&mut self) -> &'a [u8] {
        let start = self.p;
        while let Some(&c) = self.d.get(self.p) {
            if is_whitespace(c) || is_delimiter(c) {
                break;
            }
            self.p += 1;
        }
        self.d.get(start..self.p).unwrap_or_default()
    }

    // ------------------------------------------------------------------ objects

    /// Read one operand or operator.
    pub fn read_object(&mut self) -> Result<Token> {
        let c = *self.d.get(self.p).ok_or(ContentError::UnexpectedEnd)?;
        match c {
            0x2F => {
                // /
                self.p += 1;
                let raw = self.regular();
                Ok(Token::Object(Object::Name(Name::new(unescape_name(raw)))))
            }
            0x28 => {
                // (
                let data = self.literal_string()?;
                Ok(Token::Object(Object::Str(PdfString::literal(data))))
            }
            0x3C => {
                // <
                if self.rest().starts_with(b"<<") {
                    let dict = self.nested(Self::dictionary)?;
                    Ok(Token::Object(Object::Dict(dict)))
                } else {
                    let data = self.hex_string()?;
                    Ok(Token::Object(Object::Str(PdfString::hex(data))))
                }
            }
            0x5B => {
                // [
                let items = self.nested(Self::array)?;
                Ok(Token::Object(Object::Array(items)))
            }
            b')' | b'>' | b']' | b'}' => Err(ContentError::UnexpectedByte {
                byte: c,
                at: self.p,
            }),
            _ => {
                let at = self.p;
                let raw = self.regular();
                if raw.is_empty() {
                    return Err(ContentError::EmptyToken(at));
                }
                if let Some(number) = parse_number(raw) {
                    return Ok(Token::Object(number));
                }
                match raw {
                    b"true" => Ok(Token::Object(Object::Bool(true))),
                    b"false" => Ok(Token::Object(Object::Bool(false))),
                    b"null" => Ok(Token::Object(Object::Null)),
                    _ => Ok(Token::Operator(latin1(raw))),
                }
            }
        }
    }

    /// Run a reader one level deeper, refusing past [`MAX_NESTING`].
    fn nested<T>(&mut self, read: fn(&mut Self) -> Result<T>) -> Result<T> {
        if self.level >= MAX_NESTING {
            return Err(ContentError::TooDeep);
        }
        self.level += 1;
        let out = read(self);
        self.level -= 1;
        out
    }

    /// Read the items of an array; the `[` is the current byte.
    fn array(&mut self) -> Result<Vec<Object>> {
        self.p += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            match self.d.get(self.p) {
                None => return Err(ContentError::UnterminatedArray),
                Some(&b']') => {
                    self.p += 1;
                    return Ok(items);
                }
                Some(_) => {}
            }
            match self.read_object()? {
                Token::Object(value) => items.push(value),
                // stray keywords inside arrays are not tolerated: they would make
                // the operand list of the surrounding instruction a lie
                Token::Operator(op) => return Err(ContentError::OperatorInArray(op)),
            }
        }
    }

    /// Read a literal string, resolving escapes and nested parentheses.
    fn literal_string(&mut self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.p += 1;
        let mut depth = 1usize;
        while let Some(&c) = self.d.get(self.p) {
            self.p += 1;
            match c {
                0x5C => {
                    // backslash
                    let e = *self.d.get(self.p).ok_or(ContentError::UnterminatedString)?;
                    self.p += 1;
                    match e {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'(' | b')' | b'\\' => out.push(e),
                        b'0'..=b'7' => {
                            let mut value = u32::from(e - b'0');
                            let mut digits = 1;
                            while digits < 3 {
                                match self.d.get(self.p) {
                                    Some(&d) if d.is_ascii_digit() && d < b'8' => {
                                        value = value * 8 + u32::from(d - b'0');
                                        self.p += 1;
                                        digits += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push((value & 0xFF) as u8);
                        }
                        b'\r' => {
                            // line continuation; CR LF counts as one break
                            if self.d.get(self.p) == Some(&b'\n') {
                                self.p += 1;
                            }
                        }
                        b'\n' => {}
                        _ => out.push(e),
                    }
                }
                0x28 => {
                    depth += 1;
                    out.push(c);
                }
                0x29 => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                    out.push(c);
                }
                _ => out.push(c),
            }
        }
        Err(ContentError::UnterminatedString)
    }

    /// Read a hexadecimal string, ignoring anything that is not a hex digit.
    fn hex_string(&mut self) -> Result<Vec<u8>> {
        let end = self
            .rest()
            .iter()
            .position(|&c| c == b'>')
            .ok_or(ContentError::UnterminatedHexString)?
            + self.p;
        let mut digits: Vec<u8> = self
            .d
            .get(self.p + 1..end)
            .unwrap_or_default()
            .iter()
            .copied()
            .filter(|c| c.is_ascii_hexdigit())
            .collect();
        self.p = end + 1;
        if digits.len() % 2 == 1 {
            digits.push(b'0');
        }
        Ok(digits
            .chunks(2)
            .map(|pair| {
                let digit = |i: usize| {
                    pair.get(i)
                        .and_then(|&c| (c as char).to_digit(16))
                        .unwrap_or(0) as u8
                };
                digit(0) << 4 | digit(1)
            })
            .collect())
    }

    /// Read a dictionary, `<< ... >>`.
    fn dictionary(&mut self) -> Result<Dict> {
        self.p += 2;
        let mut out = Dict::new();
        loop {
            self.skip_ws();
            if self.p >= self.d.len() {
                return Err(ContentError::UnterminatedDict);
            }
            if self.rest().starts_with(b">>") {
                self.p += 2;
                return Ok(out);
            }
            let at = self.p;
            let key = self.read_key(at)?;
            self.skip_ws();
            let value = self.read_value()?;
            out.insert(key, value);
        }
    }

    /// Read a dictionary key. A bare keyword where a name belongs is tolerated, because the
    /// Python original cannot tell the two apart either.
    fn read_key(&mut self, at: usize) -> Result<Name> {
        match self.read_object()? {
            Token::Object(Object::Name(name)) => Ok(name),
            Token::Operator(word) => Ok(Name::new(word)),
            _ => Err(ContentError::InvalidDictKey(at)),
        }
    }

    /// Read a dictionary value. A bare keyword is read as a name, which is what a producer
    /// that dropped the slash (`/CS RGB`) meant.
    fn read_value(&mut self) -> Result<Object> {
        Ok(match self.read_object()? {
            Token::Object(value) => value,
            Token::Operator(word) => Object::Name(Name::new(word)),
        })
    }

    // ------------------------------------------------------------- instructions

    /// Tokenize the whole stream into instructions.
    pub fn instructions(&mut self) -> Result<Vec<Instruction>> {
        let mut result = Vec::new();
        let mut operands: Vec<Object> = Vec::new();
        let mut first: Option<usize> = None;
        loop {
            self.skip_ws();
            if self.p >= self.d.len() {
                break;
            }
            let start = self.p;
            let token = self.read_object()?;
            let first_offset = *first.get_or_insert(start);
            match token {
                Token::Object(value) => {
                    operands.push(value);
                    continue;
                }
                Token::Operator(op) if op == "BI" => {
                    result.push(self.inline_image(first_offset)?);
                }
                Token::Operator(op) => {
                    result.push(Instruction {
                        op,
                        operands: std::mem::take(&mut operands),
                        start: first_offset,
                        end: self.p,
                        inline: None,
                    });
                }
            }
            operands.clear();
            first = None;
        }
        Ok(result)
    }

    /// Read an inline image, `BI` already consumed.
    fn inline_image(&mut self, start: usize) -> Result<Instruction> {
        let mut params = Dict::new();
        loop {
            self.skip_ws();
            let at = self.p;
            match self.read_object()? {
                Token::Operator(word) if word == "ID" => break,
                Token::Object(Object::Name(name)) => {
                    self.skip_ws();
                    let value = self.read_value()?;
                    params.insert(name, value);
                }
                Token::Operator(word) => {
                    self.skip_ws();
                    let value = self.read_value()?;
                    params.insert(Name::new(word), value);
                }
                _ => return Err(ContentError::InvalidDictKey(at)),
            }
        }
        self.p += 1; // the single whitespace byte after ID
        let data_start = self.p;
        let data_end = self
            .inline_data_end(&params, data_start)
            .ok_or(ContentError::InlineImageWithoutEi)?;
        let ei = find(self.d, b"EI", data_end).ok_or(ContentError::InlineImageWithoutEi)?;
        self.p = ei + 2;
        Ok(Instruction {
            op: "BI".to_owned(),
            operands: Vec::new(),
            start,
            end: self.p,
            inline: Some(InlineImage {
                params,
                data: self
                    .d
                    .get(data_start..data_end)
                    .unwrap_or_default()
                    .to_vec(),
            }),
        })
    }

    /// End offset of inline image data.
    ///
    /// Many producers omit the whitespace the spec requires before `EI`, so for unfiltered
    /// data the size is computed from the image parameters first; the byte scan is the
    /// fallback.
    fn inline_data_end(&self, params: &Dict, data_start: usize) -> Option<usize> {
        if let Some(size) = inline_image_size(params) {
            let end = data_start.checked_add(size)?;
            if end <= self.d.len() && ei_follows(self.d, end) {
                return Some(end);
            }
        }
        scan_for_ei(self.d, data_start, true).or_else(|| scan_for_ei(self.d, data_start, false))
    }
}

/// Tokenize a content stream into instructions.
pub fn tokenize(data: &[u8]) -> Result<Vec<Instruction>> {
    Lexer::new(data).instructions()
}

// ---------------------------------------------------------------- inline image scanning

/// The character class the `EI` scans use. Deliberately the same bytes as [`WHITESPACE`].
const EI_WHITESPACE: &[u8] = b"\x00\t\n\x0c\r ";

fn is_ei_whitespace(c: u8) -> bool {
    EI_WHITESPACE.contains(&c)
}

/// Whether `EI` follows at `pos`, after optional whitespace, and is itself followed by
/// whitespace or the end of the stream.
fn ei_follows(d: &[u8], pos: usize) -> bool {
    let mut i = pos;
    while d.get(i).is_some_and(|&c| is_ei_whitespace(c)) {
        i += 1;
    }
    if d.get(i..i + 2) != Some(b"EI".as_slice()) {
        return false;
    }
    match d.get(i + 2) {
        None => true,
        Some(&c) => is_ei_whitespace(c),
    }
}

/// Find the end of inline image data by scanning for `EI`.
///
/// `strict` requires a whitespace byte before `EI` and returns the offset of that byte,
/// which is where the data ends.
fn scan_for_ei(d: &[u8], from: usize, strict: bool) -> Option<usize> {
    let ei_at = |i: usize| {
        d.get(i..i + 2) == Some(b"EI".as_slice())
            && match d.get(i + 2) {
                None => true,
                Some(&c) => is_ei_whitespace(c),
            }
    };
    if strict {
        (from..d.len()).find(|&i| d.get(i).is_some_and(|&c| is_ei_whitespace(c)) && ei_at(i + 1))
    } else {
        (from..d.len()).find(|&i| ei_at(i))
    }
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + from)
}

/// Components per sample for the colour spaces an inline image may abbreviate.
fn color_components(space: Option<&Object>) -> Option<usize> {
    match space?.as_name()? {
        "G" | "DeviceGray" => Some(1),
        "RGB" | "DeviceRGB" => Some(3),
        "CMYK" | "DeviceCMYK" => Some(4),
        _ => None,
    }
}

fn positive_int(value: Option<&Object>) -> Option<usize> {
    match value?.as_i64()? {
        i if i > 0 => usize::try_from(i).ok(),
        _ => None,
    }
}

/// Byte size of unfiltered inline image data, or `None` if it cannot be known.
fn inline_image_size(params: &Dict) -> Option<usize> {
    match params.get_any(&["F", "Filter"]) {
        None => {}
        Some(Object::Array(items)) if items.is_empty() => {}
        Some(_) => return None,
    }
    let w = positive_int(params.get_any(&["W", "Width"]))?;
    let h = positive_int(params.get_any(&["H", "Height"]))?;
    let mask = matches!(
        params.get_any(&["IM", "ImageMask"]),
        Some(Object::Bool(true))
    );
    let bpc = if mask {
        1
    } else {
        positive_int(params.get_any(&["BPC", "BitsPerComponent"]))?
    };
    let comps = if mask {
        1
    } else {
        color_components(params.get_any(&["CS", "ColorSpace"]))?
    };
    let row = w.checked_mul(comps)?.checked_mul(bpc)?.checked_add(7)? / 8;
    row.checked_mul(h)
}

// ---------------------------------------------------------------- token helpers

fn latin1(raw: &[u8]) -> String {
    raw.iter().map(|&b| b as char).collect()
}

/// Resolve `#xx` escapes in a raw name and decode it as latin-1.
fn unescape_name(raw: &[u8]) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = match (first, tail) {
            (b'#', &[hi, lo, ..]) => (hi as char)
                .to_digit(16)
                .zip((lo as char).to_digit(16))
                .map(|(hi, lo)| (hi * 16 + lo) as u8),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte as char);
                rest = tail.get(2..).unwrap_or_default();
            }
            None => {
                out.push(first as char);
                rest = tail;
            }
        }
    }
    out
}

/// Parse a whole token as a PDF number: `[+-]?(?:\d+\.?\d*|\.\d+)`.
///
/// A token with a dot becomes [`Object::Real`], everything else [`Object::Int`], because
/// serialization must not turn `1` into `1.0`.
fn parse_number(raw: &[u8]) -> Option<Object> {
    let body = match raw.split_first()? {
        (b'+' | b'-', tail) => tail,
        _ => raw,
    };
    let digits = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
    let leading = digits(body);
    let (consumed, has_dot) = if leading > 0 {
        if body.get(leading) == Some(&b'.') {
            (
                leading + 1 + digits(body.get(leading + 1..).unwrap_or_default()),
                true,
            )
        } else {
            (leading, false)
        }
    } else {
        if body.first() != Some(&b'.') {
            return None;
        }
        let trailing = digits(body.get(1..).unwrap_or_default());
        if trailing == 0 {
            return None;
        }
        (1 + trailing, true)
    };
    if consumed != body.len() {
        return None;
    }
    let text = str::from_utf8(raw).ok()?;
    if has_dot {
        text.parse::<f64>().ok().map(Object::Real)
    } else {
        // An integer too large for i64 is still a number, so fall back to a real. This is
        // the one place where the Rust lexer differs from the Python one: Python keeps the
        // exact value (its integers are unbounded) and writes it back digit for digit,
        // while the real loses precision above 2^53. It only shows if such a number is
        // re-serialized, and PDF integers are 32-bit, so the stream was already invalid.
        text.parse::<i64>()
            .ok()
            .map(Object::Int)
            .or_else(|| text.parse::<f64>().ok().map(Object::Real))
    }
}

// ---------------------------------------------------------------- serialization

/// Write a number the way PDF content streams do: integers plain, reals with at most six
/// decimals and no trailing zeros.
pub fn fmt_num(value: f64) -> Vec<u8> {
    fmt_decimals(value, 6)
}

/// [`fmt_num`] with at most `places` decimals (one or more).
pub(crate) fn fmt_decimals(value: f64, places: usize) -> Vec<u8> {
    let text = format!("{value:.places$}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    match trimmed {
        "" | "-0" => b"0".to_vec(),
        other => other.as_bytes().to_vec(),
    }
}

/// Write one operand as PDF syntax.
pub fn serialize(value: &Object) -> Vec<u8> {
    match value {
        Object::Name(name) => name.to_pdf(),
        Object::Str(s) if s.hex => {
            let mut out = Vec::with_capacity(s.data.len() * 2 + 2);
            out.push(b'<');
            for byte in &s.data {
                out.extend_from_slice(format!("{byte:02X}").as_bytes());
            }
            out.push(b'>');
            out
        }
        Object::Str(s) => {
            let mut out = vec![b'('];
            for &byte in &s.data {
                match byte {
                    b'\\' => out.extend_from_slice(b"\\\\"),
                    b'(' => out.extend_from_slice(b"\\("),
                    b')' => out.extend_from_slice(b"\\)"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    other => out.push(other),
                }
            }
            out.push(b')');
            out
        }
        Object::Array(items) => {
            let mut out = vec![b'['];
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                out.extend_from_slice(&serialize(item));
            }
            out.push(b']');
            out
        }
        Object::Dict(dict) => {
            let mut out = b"<<".to_vec();
            for (i, (key, item)) in dict.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                out.extend_from_slice(&key.to_pdf());
                out.push(b' ');
                out.extend_from_slice(&serialize(item));
            }
            out.extend_from_slice(b">>");
            out
        }
        Object::Null => b"null".to_vec(),
        Object::Bool(true) => b"true".to_vec(),
        Object::Bool(false) => b"false".to_vec(),
        Object::Int(i) => i.to_string().into_bytes(),
        Object::Real(r) => fmt_num(*r),
    }
}

/// Build one instruction, for example `op("Tf", &[Object::Name(Name::new("F1")),
/// Object::Int(12)])` gives `/F1 12 Tf`.
pub fn op(name: &str, operands: &[Object]) -> Vec<u8> {
    let mut out = Vec::new();
    for operand in operands {
        out.extend_from_slice(&serialize(operand));
        out.push(b' ');
    }
    out.extend_from_slice(name.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_tokens_keep_their_kind() {
        assert_eq!(parse_number(b"5"), Some(Object::Int(5)));
        assert_eq!(parse_number(b"+5"), Some(Object::Int(5)));
        assert_eq!(parse_number(b"-0"), Some(Object::Int(0)));
        assert_eq!(parse_number(b"5."), Some(Object::Real(5.0)));
        assert_eq!(parse_number(b".5"), Some(Object::Real(0.5)));
        assert_eq!(parse_number(b"-.5"), Some(Object::Real(-0.5)));
        assert_eq!(parse_number(b"1.25"), Some(Object::Real(1.25)));
    }

    #[test]
    fn tokens_that_are_not_numbers_are_operators() {
        for raw in [
            b"1e5".as_slice(),
            b"+.".as_slice(),
            b"5-5".as_slice(),
            b"Tf".as_slice(),
            b"1.2.3".as_slice(),
            b".".as_slice(),
        ] {
            assert_eq!(
                parse_number(raw),
                None,
                "{raw:?} must not parse as a number"
            );
        }
    }

    #[test]
    fn unfiltered_size_is_computed_and_filtered_is_not() {
        let mask = Dict::from([
            ("W", Object::Int(10)),
            ("H", Object::Int(2)),
            ("IM", Object::Bool(true)),
        ]);
        assert_eq!(inline_image_size(&mask), Some(4));

        let rgb = Dict::from([
            ("W", Object::Int(1)),
            ("H", Object::Int(2)),
            ("BPC", Object::Int(8)),
            ("CS", Object::Name(Name::new("RGB"))),
        ]);
        assert_eq!(inline_image_size(&rgb), Some(6));

        let mut filtered = rgb.clone();
        filtered.insert(Name::new("F"), Object::Name(Name::new("AHx")));
        assert_eq!(inline_image_size(&filtered), None);

        let mut empty_filter = rgb.clone();
        empty_filter.insert(Name::new("F"), Object::Array(Vec::new()));
        assert_eq!(inline_image_size(&empty_filter), Some(6));

        let mut unknown_space = rgb.clone();
        unknown_space.insert(Name::new("CS"), Object::Name(Name::new("Cs1")));
        assert_eq!(inline_image_size(&unknown_space), None);

        let mut real_width = rgb.clone();
        real_width.insert(Name::new("W"), Object::Real(1.0));
        assert_eq!(inline_image_size(&real_width), None);
    }

    #[test]
    fn long_names_win_over_abbreviations_in_order() {
        let dict = Dict::from([("Width", Object::Int(7)), ("W", Object::Int(3))]);
        assert_eq!(dict.get_any(&["W", "Width"]), Some(&Object::Int(3)));
        assert_eq!(dict.get_any(&["Width", "W"]), Some(&Object::Int(7)));
    }
}
