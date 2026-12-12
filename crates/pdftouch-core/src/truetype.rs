//! TrueType fonts: reading what a PDF needs, and embedding a whole font as a Type0 font.
//!
//! Only fonts with TrueType outlines (a `glyf` table) are supported, as a `.ttf` or one
//! face of a `.ttc` collection. The whole font program is embedded (no subsetting), so
//! later edits can use any character the font has. Text is encoded as glyph ids
//! (Identity-H); a `/ToUnicode` map makes it searchable and editable again.
//!
//! Fonts whose licence forbids embedding (OS/2 `fsType` bit 1) are refused.
//!
//! The reader is a direct translation of the Python original rather than a call into
//! `ttf-parser`: the choice of character map, the rebuilt `.ttc` face and the PostScript
//! name filter are this program's own and have to stay byte for byte what they were.
//! Building the PDF objects themselves needs the object model, so [`embedding`] computes
//! every value and stage B0 writes the dictionaries.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fmt, fs};

use crate::encodings::BaseEncoding;
use crate::fonts::{REPLACEMENT, utf16be_lossy};

/// A font file this program cannot use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrueTypeError {
    /// The file ends in the middle of something the reader needs.
    Truncated,
    /// The file could not be read at all.
    Unreadable,
    /// A `.ttc` collection does not have that many faces.
    FaceOutOfRange(usize),
    /// A table every font must have is missing.
    MissingTable(&'static str),
    /// The outlines are not TrueType ones, so the font cannot be embedded.
    NoOutlines,
    /// No character map this program can read (format 4 or 12).
    NoCharacterMap,
    /// The licence forbids embedding.
    NotEmbeddable(String),
}

impl fmt::Display for TrueTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated font file"),
            Self::Unreadable => f.write_str("the font file could not be read"),
            Self::FaceOutOfRange(index) => write!(f, "font index {index} out of range"),
            Self::MissingTable(tag) => write!(f, "font has no {tag} table"),
            Self::NoOutlines => f.write_str("only fonts with TrueType outlines can be embedded"),
            Self::NoCharacterMap => f.write_str("font has no Unicode character map"),
            Self::NotEmbeddable(name) => {
                write!(f, "the font licence does not allow embedding: {name}")
            }
        }
    }
}

impl std::error::Error for TrueTypeError {}

/// Result of reading a font file.
pub type Result<T> = std::result::Result<T, TrueTypeError>;

// ------------------------------------------------------------------ reading primitives

/// `length` bytes at `offset`, or [`TrueTypeError::Truncated`]; what `scan_file` reads with.
fn strict(data: &[u8], offset: usize, length: usize) -> Result<&[u8]> {
    offset
        .checked_add(length)
        .and_then(|end| data.get(offset..end))
        .ok_or(TrueTypeError::Truncated)
}

/// `length` bytes at `offset`, stopping at the end of the file the way Python slices.
fn clamped(data: &[u8], offset: usize, length: usize) -> &[u8] {
    let start = offset.min(data.len());
    let end = start.saturating_add(length).min(data.len());
    data.get(start..end).unwrap_or_default()
}

fn u16(data: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(*first_chunk(strict(data, at, 2)?)?))
}

fn i16(data: &[u8], at: usize) -> Result<i16> {
    Ok(u16(data, at)? as i16)
}

fn u32(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(*first_chunk(strict(data, at, 4)?)?))
}

fn i32(data: &[u8], at: usize) -> Result<i32> {
    Ok(u32(data, at)? as i32)
}

/// The fixed-size head of a slice `strict` already measured.
fn first_chunk<const N: usize>(data: &[u8]) -> Result<&[u8; N]> {
    data.first_chunk::<N>().ok_or(TrueTypeError::Truncated)
}

// --------------------------------------------------------------------------- directory

/// Where every face of a `.ttc` starts; a plain `.ttf` is one face at zero.
fn face_offsets(head: &[u8]) -> Result<Vec<usize>> {
    if head.first_chunk::<4>() != Some(b"ttcf") {
        return Ok(vec![0]);
    }
    let count = u32(head, 8)? as usize;
    (0..count)
        .map(|i| Ok(u32(head, 12 + 4 * i)? as usize))
        .collect()
}

/// The table directory of one face: tag -> (offset, length).
///
/// Table tags are an external format and stay text (Invariant 6).
fn directory<'a>(read: &dyn Fn(usize, usize) -> Result<&'a [u8]>, offset: usize) -> Result<Tables> {
    let count = usize::from(u16(read(offset, 12)?, 4)?);
    let entries = read(offset + 12, 16 * count)?;
    let mut tables = Tables::new();
    for i in 0..count {
        let tag: String = strict(entries, 16 * i, 4)?
            .iter()
            .map(|byte| char::from(*byte))
            .collect();
        tables.insert(tag, (u32(entries, 16 * i + 8)?, u32(entries, 16 * i + 12)?));
    }
    Ok(tables)
}

/// A face's table directory: tag -> (offset, length).
type Tables = BTreeMap<String, (u32, u32)>;

/// `name` table entries: name id -> string.
///
/// Windows English wins, then any Windows, then Mac Roman; a record in any other
/// platform or encoding is passed over.
fn names(data: &[u8]) -> Result<BTreeMap<u16, String>> {
    let count = usize::from(u16(data, 2)?);
    let strings = usize::from(u16(data, 4)?);
    let mut best: BTreeMap<u16, (u8, String)> = BTreeMap::new();
    for i in 0..count {
        let at = 6 + 12 * i;
        let platform = u16(data, at)?;
        let encoding = u16(data, at + 2)?;
        let language = u16(data, at + 4)?;
        let id = u16(data, at + 6)?;
        let length = usize::from(u16(data, at + 8)?);
        let offset = usize::from(u16(data, at + 10)?);
        let raw = clamped(data, strings + offset, length);
        let (rank, text) = match (platform, encoding) {
            (3, 0 | 1 | 10) => (if language == 0x409 { 0 } else { 1 }, utf16be_lossy(raw)),
            (1, 0) => (2, mac_roman(raw)),
            _ => continue,
        };
        match best.get(&id) {
            Some((known, _)) if *known <= rank => {}
            _ => {
                best.insert(id, (rank, text));
            }
        }
    }
    Ok(best.into_iter().map(|(id, (_, text))| (id, text)).collect())
}

/// `bytes.decode('mac_roman')`; every byte is defined, so nothing is ever replaced.
fn mac_roman(data: &[u8]) -> String {
    data.iter()
        .map(|byte| BaseEncoding::MacRoman.decode(*byte).unwrap_or(REPLACEMENT))
        .collect()
}

// -------------------------------------------------------------------------- scanning

/// One face of a font file, as the font picker lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceInfo {
    /// The file it lives in.
    pub path: PathBuf,
    /// Its index in the collection; 0 for a plain `.ttf`.
    pub index: usize,
    /// `/Font family name`, falling back to the legacy family name.
    pub family: String,
    /// `/Font subfamily name`, falling back to the legacy style name.
    pub style: String,
    /// The full name the font gives itself.
    pub full_name: String,
    /// Whether the licence allows embedding.
    pub embeddable: bool,
    /// Whether the outlines are TrueType ones (`glyf` and `loca`).
    pub truetype: bool,
}

impl FaceInfo {
    /// The name to show, which is the full name when the font has one.
    pub fn label(&self) -> String {
        if self.full_name.is_empty() {
            format!("{} {}", self.family, self.style).trim().to_owned()
        } else {
            self.full_name.clone()
        }
    }
}

/// The faces of a `.ttf`/`.ttc` file, reading only the table directory, `name` and OS/2.
pub fn scan_file(path: &Path) -> Result<Vec<FaceInfo>> {
    let data = fs::read(path).map_err(|_| TrueTypeError::Unreadable)?;
    scan_data(path, &data)
}

/// [`scan_file`] on bytes already in hand.
pub fn scan_data(path: &Path, data: &[u8]) -> Result<Vec<FaceInfo>> {
    let read = |offset: usize, length: usize| strict(data, offset, length);
    let mut head = strict(data, 0, 12)?.to_vec();
    if head.first_chunk::<4>() == Some(b"ttcf") {
        head.extend_from_slice(strict(data, 12, 4 * u32(&head, 8)? as usize)?);
    }
    let mut out = Vec::new();
    for (index, offset) in face_offsets(&head)?.into_iter().enumerate() {
        let tables = directory(&read, offset)?;
        let Some(name_table) = tables.get("name") else {
            continue;
        };
        let names = names(read(name_table.0 as usize, name_table.1 as usize)?)?;
        let fs_type = match tables.get("OS/2") {
            Some((offset, _)) => u16(read(*offset as usize, 10)?, 8)?,
            None => 0,
        };
        let pick = |first: u16, second: u16| match names.get(&first) {
            Some(text) if !text.is_empty() => text.clone(),
            _ => names.get(&second).cloned().unwrap_or_default(),
        };
        out.push(FaceInfo {
            path: path.to_path_buf(),
            index,
            family: pick(16, 1),
            style: pick(17, 2),
            full_name: names.get(&4).cloned().unwrap_or_default(),
            embeddable: embeddable(fs_type),
            truetype: tables.contains_key("glyf") && tables.contains_key("loca"),
        });
    }
    Ok(out)
}

/// Embeddable TrueType faces in a folder, sorted by name; unreadable files are skipped.
pub fn scan_folder(folder: &Path) -> Vec<FaceInfo> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut faces = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !(name.ends_with(".ttf") || name.ends_with(".ttc")) {
            continue;
        }
        if let Ok(found) = scan_file(&entry.path()) {
            faces.extend(found.into_iter().filter(|f| f.embeddable && f.truetype));
        }
    }
    faces.sort_by_key(|face| face.label().to_lowercase());
    faces
}

/// Whether an OS/2 `fsType` allows embedding: neither "restricted" nor "bitmap only".
fn embeddable(fs_type: u16) -> bool {
    fs_type & 0x0002 == 0 && fs_type & 0x0200 == 0
}

// -------------------------------------------------------------------------- the font

/// One face of a font file, read far enough to embed it.
#[derive(Debug, Clone)]
pub struct TrueTypeFont {
    file_data: Vec<u8>,
    tables: Tables,
    is_collection: bool,
    /// `head.unitsPerEm`, never zero.
    pub units_per_em: u16,
    /// `head`'s bounding box, in font units.
    pub bbox: [i16; 4],
    /// `head.macStyle`; bit 1 is italic.
    pub mac_style: u16,
    /// `hhea.ascender`, in font units.
    pub ascent: i16,
    /// `hhea.descender`, in font units.
    pub descent: i16,
    /// `maxp.numGlyphs`.
    pub num_glyphs: u16,
    /// Advance width of every glyph, in font units.
    pub advances: Vec<u16>,
    /// Font family name.
    pub family: String,
    /// The full name the font gives itself.
    pub full_name: String,
    /// PostScript name, filtered down to what a PDF name may hold.
    pub ps_name: String,
    /// OS/2 `fsType`, the embedding licence.
    pub fs_type: u16,
    /// Cap height in font units; `0.7 * ascent` when the font does not say.
    pub cap_height: i16,
    /// OS/2 `usWeightClass`.
    pub weight: u16,
    /// `post.italicAngle`, in degrees.
    pub italic_angle: f64,
    /// `post.isFixedPitch`.
    pub fixed_pitch: bool,
    /// Character map: code point -> glyph id.
    pub cmap: BTreeMap<u32, u32>,
}

/// One table's bytes, stopping at the end of the file the way Python slices.
fn table_of<'a>(file_data: &'a [u8], tables: &Tables, tag: &str) -> &'a [u8] {
    match tables.get(tag) {
        Some(&(offset, length)) => clamped(file_data, offset as usize, length as usize),
        None => &[],
    }
}

/// The PostScript name, filtered down to what a PDF name may hold.
///
/// The `name` table's own PostScript name wins, then the full name, then `Font`; a name
/// the filter leaves empty falls back to `Font` too.
fn postscript_name(from_table: Option<&String>, full_name: &str) -> String {
    let source = match from_table {
        Some(text) if !text.is_empty() => text.as_str(),
        _ if !full_name.is_empty() => full_name,
        _ => "Font",
    };
    let filtered: String = source.chars().filter(|c| is_ps_char(*c)).collect();
    if filtered.is_empty() {
        "Font".to_owned()
    } else {
        filtered
    }
}

/// Code point -> glyph id, from the best character map the font has.
///
/// The subtables are tried in this program's own order of preference; a subtable in a
/// format this reader does not know is passed over for the next one.
fn read_cmap(cmap: &[u8]) -> Result<BTreeMap<u32, u32>> {
    const PREFERRED: [(u16, u16); 8] = [
        (3, 10),
        (0, 6),
        (0, 4),
        (3, 1),
        (0, 3),
        (0, 2),
        (0, 1),
        (0, 0),
    ];
    let mut subtables: BTreeMap<(u16, u16), usize> = BTreeMap::new();
    for i in 0..usize::from(u16(cmap, 2)?) {
        let at = 4 + 8 * i;
        subtables.insert(
            (u16(cmap, at)?, u16(cmap, at + 2)?),
            u32(cmap, at + 4)? as usize,
        );
    }
    for key in PREFERRED {
        let Some(&offset) = subtables.get(&key) else {
            continue;
        };
        match u16(cmap, offset)? {
            4 => return cmap_format4(cmap, offset),
            12 => return cmap_format12(cmap, offset),
            _ => {}
        }
    }
    Err(TrueTypeError::NoCharacterMap)
}

impl TrueTypeFont {
    /// The text with every character this face has no glyph for taken out; line breaks stay.
    pub fn supported_part(&self, text: &str) -> String {
        text.chars()
            .filter(|c| matches!(c, '\r' | '\n') || self.cmap.contains_key(&u32::from(*c)))
            .collect()
    }

    /// Read one face of a font file.
    pub fn new(data: impl Into<Vec<u8>>, index: usize) -> Result<Self> {
        let file_data: Vec<u8> = data.into();
        let offsets = face_offsets(&file_data)?;
        let Some(&offset) = offsets.get(index) else {
            return Err(TrueTypeError::FaceOutOfRange(index));
        };
        let read = |at: usize, length: usize| Ok(clamped(&file_data, at, length));
        let tables = directory(&read, offset)?;
        for tag in ["head", "hhea", "hmtx", "maxp", "cmap"] {
            if !tables.contains_key(tag) {
                return Err(TrueTypeError::MissingTable(tag));
            }
        }
        if !tables.contains_key("glyf") {
            return Err(TrueTypeError::NoOutlines);
        }
        let table = |tag: &str| table_of(&file_data, &tables, tag);

        let head = table("head");
        let units_per_em = match u16(head, 18)? {
            0 => 1000,
            units => units,
        };
        let bbox = [
            i16(head, 36)?,
            i16(head, 38)?,
            i16(head, 40)?,
            i16(head, 42)?,
        ];
        let mac_style = u16(head, 44)?;

        let hhea = table("hhea");
        let ascent = i16(hhea, 4)?;
        let descent = i16(hhea, 6)?;
        let metrics = usize::from(u16(hhea, 34)?);
        let num_glyphs = u16(table("maxp"), 4)?;

        let hmtx = table("hmtx");
        let mut advances: Vec<u16> = (0..metrics)
            .map(|i| u16(hmtx, 4 * i))
            .collect::<Result<_>>()?;
        // a font may give its trailing glyphs no metrics of their own: they share the last
        let last = advances.last().copied().unwrap_or(0);
        advances.resize(advances.len().max(usize::from(num_glyphs)), last);

        let names = if tables.contains_key("name") {
            names(table("name"))?
        } else {
            BTreeMap::new()
        };
        let pick = |first: u16, second: u16| match names.get(&first) {
            Some(text) if !text.is_empty() => text.clone(),
            _ => names.get(&second).cloned().unwrap_or_default(),
        };
        let family = pick(16, 1);
        let full_name = names.get(&4).cloned().unwrap_or_default();
        let ps_name = postscript_name(names.get(&6), &full_name);

        let (mut weight, mut fs_type, mut cap_height) = (400, 0, 0);
        if tables.contains_key("OS/2") {
            let os2 = table("OS/2");
            weight = u16(os2, 4)?;
            fs_type = u16(os2, 8)?;
            if u16(os2, 0)? >= 2 && os2.len() >= 90 {
                cap_height = i16(os2, 88)?;
            }
        }
        if cap_height == 0 {
            cap_height = (f64::from(ascent) * 0.7) as i16;
        }

        let post = if tables.contains_key("post") {
            table("post")
        } else {
            &[]
        };
        let (mut italic_angle, mut fixed_pitch) = (0.0, false);
        if post.len() >= 16 {
            italic_angle = f64::from(i32(post, 4)?) / 65536.0;
            fixed_pitch = u32(post, 12)? != 0;
        }

        let cmap = read_cmap(table("cmap"))?;

        Ok(Self {
            is_collection: offsets.len() > 1 || file_data.first_chunk::<4>() == Some(b"ttcf"),
            file_data,
            tables,
            units_per_em,
            bbox,
            mac_style,
            ascent,
            descent,
            num_glyphs,
            advances,
            family,
            full_name,
            ps_name,
            fs_type,
            cap_height,
            weight,
            italic_angle,
            fixed_pitch,
            cmap,
        })
    }

    /// Read one face of a font file from disk.
    pub fn from_file(path: &Path, index: usize) -> Result<Self> {
        let data = fs::read(path).map_err(|_| TrueTypeError::Unreadable)?;
        Self::new(data, index)
    }

    /// One table's bytes, stopping at the end of the file the way Python slices.
    pub fn table(&self, tag: &str) -> &[u8] {
        table_of(&self.file_data, &self.tables, tag)
    }

    /// Whether the licence allows embedding.
    pub fn embeddable(&self) -> bool {
        embeddable(self.fs_type)
    }

    /// Whether this face came out of a collection, so its program has to be rebuilt.
    pub fn is_collection(&self) -> bool {
        self.is_collection
    }

    /// A standalone `.ttf` of this face; a `.ttc` face is rebuilt with its own tables.
    pub fn program(&self) -> Vec<u8> {
        if !self.is_collection {
            return self.file_data.clone();
        }
        let tags: Vec<&String> = self.tables.keys().collect();
        let count = tags.len();
        let power = (0..16u32)
            .filter(|k| (1usize << k) <= count)
            .max()
            .unwrap_or(0);
        let entries = 1usize << power;
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(count as u16).to_be_bytes());
        out.extend_from_slice(&((16 * entries) as u16).to_be_bytes());
        out.extend_from_slice(&(power as u16).to_be_bytes());
        out.extend_from_slice(&((16 * count - 16 * entries) as u16).to_be_bytes());

        let start = 12 + 16 * count;
        let mut body: Vec<u8> = Vec::new();
        for tag in tags {
            let data = self.table(tag);
            let mut padded = data.to_vec();
            padded.resize(data.len().next_multiple_of(4), 0);
            let checksum = padded.as_chunks::<4>().0.iter().fold(0u32, |sum, word| {
                sum.wrapping_add(u32::from_be_bytes(*word))
            });
            out.extend(tag.chars().map(|c| c as u32 as u8));
            out.extend_from_slice(&checksum.to_be_bytes());
            out.extend_from_slice(&((start + body.len()) as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(&padded);
        }
        out.extend_from_slice(&body);
        out
    }
}

/// Whether a character may stay in a PostScript name written as a PDF name.
fn is_ps_char(c: char) -> bool {
    let code = c as u32;
    (33..127).contains(&code) && !"()<>[]{}/%#".contains(c)
}

/// A format 4 character map: segments of 16 bit codes.
fn cmap_format4(data: &[u8], offset: usize) -> Result<BTreeMap<u32, u32>> {
    let segments = usize::from(u16(data, offset + 6)?) / 2;
    let ends = offset + 14;
    let starts = offset + 16 + 2 * segments;
    let deltas = starts + 2 * segments;
    let ranges = starts + 4 * segments;
    let mut out = BTreeMap::new();
    for segment in 0..segments {
        let end = u32::from(u16(data, ends + 2 * segment)?);
        let start = u32::from(u16(data, starts + 2 * segment)?);
        let delta = i32::from(i16(data, deltas + 2 * segment)?);
        let range_offset = usize::from(u16(data, ranges + 2 * segment)?);
        // 0xFFFF is the terminator every format 4 map ends with, never a real character
        for code in start..=end.min(0xFFFE) {
            let glyph = if range_offset == 0 {
                ((code as i32 + delta) & 0xFFFF) as u32
            } else {
                let at = ranges + 2 * segment + range_offset + 2 * (code - start) as usize;
                let glyph = u32::from(u16(data, at).unwrap_or(0));
                if glyph == 0 {
                    0
                } else {
                    ((glyph as i32 + delta) & 0xFFFF) as u32
                }
            };
            if glyph != 0 {
                out.insert(code, glyph);
            }
        }
    }
    Ok(out)
}

/// A format 12 character map: groups of 32 bit codes.
fn cmap_format12(data: &[u8], offset: usize) -> Result<BTreeMap<u32, u32>> {
    let mut out = BTreeMap::new();
    for group in 0..u32(data, offset + 12)? as usize {
        let at = offset + 16 + 12 * group;
        let start = u32(data, at)?;
        let end = u32(data, at + 4)?;
        let glyph = u32(data, at + 8)?;
        let count = (i64::from(end) - i64::from(start) + 1).min(0x0011_0000);
        for step in 0..count.max(0) as u32 {
            out.insert(start.wrapping_add(step), glyph.wrapping_add(step));
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------------ embedding

/// Everything a Type0 (Identity-H) embedding of a whole font is made of.
///
/// The dictionaries themselves are written in stage B0, where the PDF object model
/// lives; every number in them is decided here.
#[derive(Debug, Clone, PartialEq)]
pub struct Type0Embedding {
    /// `/BaseFont` and `/FontName`, without the slash.
    pub ps_name: String,
    /// `/Flags` of the font descriptor.
    pub flags: i64,
    /// `/FontBBox`, in 1/1000 em.
    pub font_bbox: [i64; 4],
    /// `/ItalicAngle`, in degrees.
    pub italic_angle: f64,
    /// `/Ascent`, in 1/1000 em.
    pub ascent: i64,
    /// `/Descent`, in 1/1000 em.
    pub descent: i64,
    /// `/CapHeight`, in 1/1000 em.
    pub cap_height: i64,
    /// `/StemV`, guessed from the weight.
    pub stem_v: i64,
    /// The font program, which goes in `/FontFile2` with `/Length1` set to its length.
    pub program: Vec<u8>,
    /// `/W`, written as `[0 [w0 w1 ...]]`: the advance of every glyph in 1/1000 em.
    pub widths: Vec<i64>,
    /// `/DW`, the width of a glyph `/W` does not mention.
    pub default_width: i64,
    /// The `/ToUnicode` CMap stream.
    pub to_unicode: Vec<u8>,
}

/// The key this program writes into a descriptor to recognize its own embedding later;
/// the other two are names earlier versions used.
pub const EMBED_MARKERS: [&str; 3] = ["PDFTouchEmbedded", "EditPDFEmbedded", "PDFEditEmbedded"];

/// What recognizing an earlier embedding needs from one `/Font` entry of a page.
///
/// Walking the pages needs the object model and happens in stage B0; the rule is here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FontCandidate<'a> {
    /// `/Subtype`, without the slash.
    pub subtype: Option<&'a str>,
    /// `/BaseFont`, without the slash.
    pub base_font: Option<&'a str>,
    /// Whether the descendant font's descriptor carries one of [`EMBED_MARKERS`].
    pub ours: bool,
    /// `/FontFile2`'s `/Length1`.
    pub length1: Option<i64>,
}

impl Type0Embedding {
    /// Whether an existing font is the one this program embedded for the same font.
    pub fn matches(&self, candidate: &FontCandidate<'_>) -> bool {
        candidate.subtype == Some("Type0")
            && candidate.base_font == Some(self.ps_name.as_str())
            && candidate.ours
            && candidate.length1 == Some(self.program.len() as i64)
    }
}

/// Work out the Type0 embedding of a whole font.
pub fn embedding(font: &TrueTypeFont) -> Result<Type0Embedding> {
    if !font.embeddable() {
        let name = if font.full_name.is_empty() {
            font.ps_name.clone()
        } else {
            font.full_name.clone()
        };
        return Err(TrueTypeError::NotEmbeddable(name));
    }
    let scale = 1000.0 / f64::from(font.units_per_em);
    let italic = font.italic_angle != 0.0 || font.mac_style & 2 != 0;
    Ok(Type0Embedding {
        ps_name: font.ps_name.clone(),
        flags: 32 | i64::from(font.fixed_pitch) | if italic { 64 } else { 0 },
        font_bbox: font.bbox.map(|v| scaled(f64::from(v), scale)),
        italic_angle: font.italic_angle,
        ascent: scaled(f64::from(font.ascent), scale),
        descent: scaled(f64::from(font.descent), scale),
        cap_height: scaled(f64::from(font.cap_height), scale),
        stem_v: if font.weight < 600 { 80 } else { 140 },
        program: font.program(),
        widths: font
            .advances
            .iter()
            .map(|advance| scaled(f64::from(*advance), scale))
            .collect(),
        default_width: 1000,
        to_unicode: to_unicode_cmap(&font.cmap),
    })
}

/// A font unit value in 1/1000 em, rounded the way Python's `round` rounds: to even.
fn scaled(value: f64, scale: f64) -> i64 {
    (value * scale).round_ties_even() as i64
}

/// A `/ToUnicode` CMap mapping every glyph id to the lowest code point that reaches it.
pub fn to_unicode_cmap(cmap: &BTreeMap<u32, u32>) -> Vec<u8> {
    let mut lowest: BTreeMap<u32, u32> = BTreeMap::new();
    for (code, glyph) in cmap.iter().rev() {
        if (1..=0xFFFF).contains(glyph) {
            lowest.insert(*glyph, *code);
        }
    }
    let entries: Vec<String> = lowest
        .iter()
        .filter_map(|(glyph, code)| {
            // a lone surrogate has no UTF-16 of its own; Python raises there
            let mut units = [0u16; 2];
            let text = char::from_u32(*code)?.encode_utf16(&mut units);
            let hex: String = text.iter().map(|unit| format!("{unit:04X}")).collect();
            Some(format!("<{glyph:04X}> <{hex}>"))
        })
        .collect();

    let mut lines = vec![
        "/CIDInit /ProcSet findresource begin".to_owned(),
        "12 dict begin".to_owned(),
        "begincmap".to_owned(),
        "/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def".to_owned(),
        "/CMapName /Adobe-Identity-UCS def".to_owned(),
        "/CMapType 2 def".to_owned(),
        "1 begincodespacerange".to_owned(),
        "<0000> <FFFF>".to_owned(),
        "endcodespacerange".to_owned(),
    ];
    for block in entries.chunks(100) {
        lines.push(format!("{} beginbfchar", block.len()));
        lines.extend(block.iter().cloned());
        lines.push("endbfchar".to_owned());
    }
    lines.extend(
        [
            "endcmap",
            "CMapName currentdict /CMap defineresource pop",
            "end",
            "end",
        ]
        .map(str::to_owned),
    );
    lines.join("\n").into_bytes()
}
