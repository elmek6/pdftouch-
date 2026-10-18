//! The TrueType font files the tests are built from, so no font is ever read from the
//! system. Shared by `truetype.rs` here and by the font embedding tests of
//! `pdftouch-pdf`, which include this file by path.

// each test binary that includes this file uses a different part of the builder
#![allow(dead_code)]

use std::collections::BTreeMap;

use pdftouch_core::truetype::TrueTypeFont;

// ------------------------------------------------------------------- font builder

/// How the test font is put together; every field has a value a real font could have.
pub struct Builder {
    pub chars: Vec<char>,
    pub family: String,
    pub style: String,
    pub ps_name: String,
    pub units_per_em: u16,
    pub advance: u16,
    pub metrics: Option<u16>,
    pub glyph_count: Option<u16>,
    pub fs_type: u16,
    pub weight: u16,
    pub cap_height: i16,
    pub os2_version: u16,
    pub italic_angle: i32,
    pub fixed_pitch: u32,
    pub mac_style: u16,
    pub cmap_format: u16,
    pub drop: Vec<&'static str>,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            chars: "AB ".chars().collect(),
            family: "Kutu".to_owned(),
            style: "Regular".to_owned(),
            ps_name: "Kutu-Regular".to_owned(),
            units_per_em: 1000,
            advance: 600,
            metrics: None,
            glyph_count: None,
            fs_type: 0,
            weight: 400,
            cap_height: 700,
            os2_version: 3,
            italic_angle: 0,
            fixed_pitch: 0,
            mac_style: 0,
            cmap_format: 4,
            drop: Vec::new(),
        }
    }
}

pub fn be16(value: u16) -> [u8; 2] {
    value.to_be_bytes()
}

impl Builder {
    /// Glyph ids: `.notdef` is 0, every character follows in order.
    pub fn mapping(&self) -> BTreeMap<u32, u16> {
        let mut chars: Vec<char> = self.chars.clone();
        chars.sort_unstable();
        chars.dedup();
        chars
            .into_iter()
            .enumerate()
            .map(|(i, c)| (c as u32, i as u16 + 1))
            .collect()
    }

    pub fn glyph_count(&self) -> u16 {
        self.glyph_count
            .unwrap_or_else(|| self.mapping().len() as u16 + 1)
    }

    /// A format 4 character map with one segment per character.
    pub fn cmap(&self) -> Vec<u8> {
        let mapping = self.mapping();
        let codes: Vec<u16> = mapping.keys().map(|c| *c as u16).collect();
        let segments = codes.len() + 1;
        let mut sub = Vec::new();
        sub.extend(be16(self.cmap_format));
        sub.extend(be16((16 + 8 * segments) as u16));
        sub.extend(be16(0));
        sub.extend(be16(2 * segments as u16));
        sub.extend(be16(0));
        sub.extend(be16(0));
        sub.extend(be16(0));
        for code in codes.iter().chain(&[0xFFFF]) {
            sub.extend(be16(*code)); // endCode
        }
        sub.extend(be16(0)); // reservedPad
        for code in codes.iter().chain(&[0xFFFF]) {
            sub.extend(be16(*code)); // startCode
        }
        for code in &codes {
            let glyph = mapping[&u32::from(*code)];
            sub.extend(be16(glyph.wrapping_sub(*code)));
        }
        sub.extend(be16(1)); // the terminator maps 0xFFFF to glyph 0
        for _ in 0..segments {
            sub.extend(be16(0)); // idRangeOffset
        }

        let mut out = Vec::new();
        out.extend(be16(0));
        out.extend(be16(1));
        out.extend(be16(3));
        out.extend(be16(1));
        out.extend(12u32.to_be_bytes());
        out.extend(sub);
        out
    }

    /// A `name` table with the Windows English records the reader looks for.
    pub fn name(&self) -> Vec<u8> {
        let records: [(u16, &str); 4] = [
            (1, &self.family),
            (2, &self.style),
            (4, &format!("{} {}", self.family, self.style)),
            (6, &self.ps_name),
        ];
        let mut head = Vec::new();
        let mut strings = Vec::new();
        head.extend(be16(0));
        head.extend(be16(records.len() as u16));
        head.extend(be16((6 + 12 * records.len()) as u16));
        for (id, text) in records {
            let raw: Vec<u8> = text.encode_utf16().flat_map(be16).collect();
            head.extend(be16(3));
            head.extend(be16(1));
            head.extend(be16(0x409));
            head.extend(be16(id));
            head.extend(be16(raw.len() as u16));
            head.extend(be16(strings.len() as u16));
            strings.extend(raw);
        }
        head.extend(strings);
        head
    }

    /// The whole font file, with the table offsets shifted by `base` for a collection.
    pub fn build(&self, base: usize) -> Vec<u8> {
        let glyphs = self.glyph_count();
        let metrics = self.metrics.unwrap_or(glyphs);

        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&be16(self.units_per_em));
        for (i, value) in [0i16, -200, 600, 800].into_iter().enumerate() {
            head[36 + 2 * i..38 + 2 * i].copy_from_slice(&value.to_be_bytes());
        }
        head[44..46].copy_from_slice(&be16(self.mac_style));

        let mut hhea = vec![0u8; 36];
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[34..36].copy_from_slice(&be16(metrics));

        let mut maxp = vec![0u8; 32];
        maxp[4..6].copy_from_slice(&be16(glyphs));

        let mut hmtx = Vec::new();
        for _ in 0..metrics {
            hmtx.extend(be16(self.advance));
            hmtx.extend(be16(50));
        }

        let mut os2 = vec![0u8; 96];
        os2[0..2].copy_from_slice(&be16(self.os2_version));
        os2[4..6].copy_from_slice(&be16(self.weight));
        os2[8..10].copy_from_slice(&be16(self.fs_type));
        os2[88..90].copy_from_slice(&self.cap_height.to_be_bytes());

        let mut post = vec![0u8; 32];
        post[4..8].copy_from_slice(&self.italic_angle.to_be_bytes());
        post[12..16].copy_from_slice(&self.fixed_pitch.to_be_bytes());

        let all: Vec<(&str, Vec<u8>)> = vec![
            ("OS/2", os2),
            ("cmap", self.cmap()),
            ("glyf", vec![0; 16]),
            ("head", head),
            ("hhea", hhea),
            ("hmtx", hmtx),
            ("loca", vec![0; 8]),
            ("maxp", maxp),
            ("name", self.name()),
            ("post", post),
        ];
        let tables: Vec<(&str, Vec<u8>)> = all
            .into_iter()
            .filter(|(tag, _)| !self.drop.contains(tag))
            .collect();

        let count = tables.len();
        let power = (0..16u32).filter(|k| (1usize << k) <= count).max().unwrap();
        let entries = 1usize << power;
        let mut out = Vec::new();
        out.extend(0x0001_0000u32.to_be_bytes());
        out.extend(be16(count as u16));
        out.extend(be16((16 * entries) as u16));
        out.extend(be16(power as u16));
        out.extend(be16((16 * count - 16 * entries) as u16));

        let start = 12 + 16 * count;
        let mut body: Vec<u8> = Vec::new();
        for (tag, data) in &tables {
            out.extend(tag.bytes());
            out.extend(0u32.to_be_bytes()); // checksum: the reader never looks
            out.extend(((base + start + body.len()) as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            body.extend(data);
            body.resize(body.len().next_multiple_of(4), 0);
        }
        out.extend(body);
        out
    }
}

/// A plain `.ttf`.
pub fn ttf(builder: &Builder) -> Vec<u8> {
    builder.build(0)
}

/// A `.ttc` collection of the given faces.
pub fn ttc(faces: &[Builder]) -> Vec<u8> {
    let head = 12 + 4 * faces.len();
    let mut offsets = Vec::new();
    let mut body: Vec<u8> = Vec::new();
    for face in faces {
        offsets.push((head + body.len()) as u32);
        body.extend(face.build(head + body.len()));
    }
    let mut out = Vec::new();
    out.extend(b"ttcf");
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend((faces.len() as u32).to_be_bytes());
    for offset in offsets {
        out.extend(offset.to_be_bytes());
    }
    out.extend(body);
    out
}

pub fn font(builder: &Builder) -> TrueTypeFont {
    TrueTypeFont::new(ttf(builder), 0).expect("the builder makes a readable font")
}
