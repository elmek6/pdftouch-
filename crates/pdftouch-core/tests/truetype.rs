//! Reading TrueType fonts and embedding them whole.
//!
//! Verified against the Python `truetype.py` with the `dump_truetype` example over 46
//! generated font files; these tests keep the behaviour pinned from here on. Every font
//! here is built in code, so no font is ever read from the system.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pdftouch_core::truetype::{
    FontCandidate, TrueTypeError, TrueTypeFont, embedding, scan_data, scan_folder, to_unicode_cmap,
};

// ------------------------------------------------------------------- font builder

/// How the test font is put together; every field has a value a real font could have.
struct Builder {
    chars: Vec<char>,
    family: String,
    style: String,
    ps_name: String,
    units_per_em: u16,
    advance: u16,
    metrics: Option<u16>,
    glyph_count: Option<u16>,
    fs_type: u16,
    weight: u16,
    cap_height: i16,
    os2_version: u16,
    italic_angle: i32,
    fixed_pitch: u32,
    mac_style: u16,
    cmap_format: u16,
    drop: Vec<&'static str>,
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

fn be16(value: u16) -> [u8; 2] {
    value.to_be_bytes()
}

impl Builder {
    /// Glyph ids: `.notdef` is 0, every character follows in order.
    fn mapping(&self) -> BTreeMap<u32, u16> {
        let mut chars: Vec<char> = self.chars.clone();
        chars.sort_unstable();
        chars.dedup();
        chars
            .into_iter()
            .enumerate()
            .map(|(i, c)| (c as u32, i as u16 + 1))
            .collect()
    }

    fn glyph_count(&self) -> u16 {
        self.glyph_count
            .unwrap_or_else(|| self.mapping().len() as u16 + 1)
    }

    /// A format 4 character map with one segment per character.
    fn cmap(&self) -> Vec<u8> {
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
    fn name(&self) -> Vec<u8> {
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
    fn build(&self, base: usize) -> Vec<u8> {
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
fn ttf(builder: &Builder) -> Vec<u8> {
    builder.build(0)
}

/// A `.ttc` collection of the given faces.
fn ttc(faces: &[Builder]) -> Vec<u8> {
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

fn font(builder: &Builder) -> TrueTypeFont {
    TrueTypeFont::new(ttf(builder), 0).expect("the builder makes a readable font")
}

// --------------------------------------------------------------------- reading

#[test]
fn a_font_reads_its_metrics_names_and_character_map() {
    let font = font(&Builder::default());
    assert_eq!(font.units_per_em, 1000);
    assert_eq!(font.bbox, [0, -200, 600, 800]);
    assert_eq!((font.ascent, font.descent), (800, -200));
    assert_eq!(font.num_glyphs, 4); // .notdef, space, A, B
    assert_eq!(font.family, "Kutu");
    assert_eq!(font.full_name, "Kutu Regular");
    assert_eq!(font.ps_name, "Kutu-Regular");
    assert_eq!(font.advances, vec![600; 4]);
    assert_eq!(font.cmap, [(32, 1), (65, 2), (66, 3)].into_iter().collect());
    assert!(!font.is_collection());
}

#[test]
fn glyphs_past_the_last_metric_share_its_advance() {
    let font = font(&Builder {
        metrics: Some(2),
        glyph_count: Some(6),
        ..Builder::default()
    });
    assert_eq!(font.advances, vec![600; 6]);
}

#[test]
fn a_font_with_no_metrics_at_all_advances_by_zero() {
    let font = font(&Builder {
        metrics: Some(0),
        glyph_count: Some(3),
        ..Builder::default()
    });
    assert_eq!(font.advances, vec![0; 3]);
}

#[test]
fn units_per_em_of_zero_reads_as_a_thousand() {
    assert_eq!(
        font(&Builder {
            units_per_em: 0,
            ..Builder::default()
        })
        .units_per_em,
        1000
    );
}

#[test]
fn a_font_that_gives_no_cap_height_gets_seven_tenths_of_its_ascent() {
    // OS/2 version 1 does not reach sCapHeight, so the value in the table is not read
    let font = font(&Builder {
        os2_version: 1,
        ..Builder::default()
    });
    assert_eq!(font.cap_height, 560);
}

#[test]
fn a_postscript_name_keeps_only_what_a_pdf_name_may_hold() {
    let font = font(&Builder {
        ps_name: "Ku(tu) A/B#C".to_owned(),
        ..Builder::default()
    });
    assert_eq!(font.ps_name, "KutuABC");
}

#[test]
fn a_postscript_name_the_filter_empties_falls_back_to_font() {
    let font = font(&Builder {
        ps_name: "()".to_owned(),
        family: " ".to_owned(),
        style: " ".to_owned(),
        ..Builder::default()
    });
    assert_eq!(font.ps_name, "Font");
}

#[test]
fn the_post_table_gives_the_slant_and_the_pitch() {
    let font = font(&Builder {
        italic_angle: -12 * 65536,
        fixed_pitch: 1,
        ..Builder::default()
    });
    assert_eq!(font.italic_angle, -12.0);
    assert!(font.fixed_pitch);
}

#[test]
fn a_font_missing_what_every_font_must_have_is_refused() {
    let missing = |tag: &'static str| {
        TrueTypeFont::new(
            ttf(&Builder {
                drop: vec![tag],
                ..Builder::default()
            }),
            0,
        )
        .expect_err("the table is missing")
    };
    assert_eq!(missing("head"), TrueTypeError::MissingTable("head"));
    assert_eq!(missing("cmap"), TrueTypeError::MissingTable("cmap"));
    assert_eq!(missing("glyf"), TrueTypeError::NoOutlines);
}

#[test]
fn a_character_map_this_reader_does_not_know_is_no_character_map() {
    assert_eq!(
        TrueTypeFont::new(
            ttf(&Builder {
                cmap_format: 6,
                ..Builder::default()
            }),
            0
        )
        .expect_err("no map this reader knows"),
        TrueTypeError::NoCharacterMap
    );
}

#[test]
fn a_truncated_file_is_refused_and_so_is_a_face_that_is_not_there() {
    let data = ttf(&Builder::default());
    assert_eq!(
        TrueTypeFont::new(&data[..10], 0).expect_err("too short"),
        TrueTypeError::Truncated
    );
    assert_eq!(
        TrueTypeFont::new(data, 1).expect_err("one face only"),
        TrueTypeError::FaceOutOfRange(1)
    );
}

// ------------------------------------------------------------------ collections

#[test]
fn a_collection_face_is_rebuilt_as_a_standalone_font() {
    let faces = [
        Builder {
            family: "Bir".to_owned(),
            ps_name: "Bir-Regular".to_owned(),
            ..Builder::default()
        },
        Builder {
            family: "Iki".to_owned(),
            ps_name: "Iki-Bold".to_owned(),
            chars: "ABC ".chars().collect(),
            ..Builder::default()
        },
    ];
    let data = ttc(&faces);
    let second = TrueTypeFont::new(data.clone(), 1).expect("the second face");
    assert!(second.is_collection());
    assert_eq!(second.ps_name, "Iki-Bold");

    // the rebuilt program is a font of its own, and reads back the same
    let program = second.program();
    assert_ne!(program, data);
    assert_eq!(program.first_chunk::<4>(), Some(&[0, 1, 0, 0]));
    let reread = TrueTypeFont::new(program, 0).expect("the rebuilt face is a font");
    assert_eq!(reread.cmap, second.cmap);
    assert_eq!(reread.advances, second.advances);
    assert_eq!(reread.ps_name, second.ps_name);
    assert!(!reread.is_collection());
}

#[test]
fn a_plain_font_is_its_own_program() {
    let data = ttf(&Builder::default());
    assert_eq!(
        TrueTypeFont::new(data.clone(), 0)
            .expect("a font")
            .program(),
        data
    );
}

// --------------------------------------------------------------------- scanning

#[test]
fn a_scan_lists_every_face_without_reading_the_outlines() {
    let faces = scan_data(
        &PathBuf::from("x.ttc"),
        &ttc(&[
            Builder::default(),
            Builder {
                family: "Iki".to_owned(),
                style: "Bold".to_owned(),
                fs_type: 2,
                ..Builder::default()
            },
        ]),
    )
    .expect("a readable collection");
    assert_eq!(faces.len(), 2);
    assert_eq!(faces[0].label(), "Kutu Regular");
    assert!(faces[0].embeddable && faces[0].truetype);
    assert_eq!(faces[1].index, 1);
    assert!(!faces[1].embeddable);
}

#[test]
fn a_face_with_no_outlines_is_listed_but_marked() {
    let faces = scan_data(
        &PathBuf::from("x.ttf"),
        &ttf(&Builder {
            drop: vec!["loca"],
            ..Builder::default()
        }),
    )
    .expect("a readable font");
    assert!(!faces[0].truetype);
}

#[test]
fn a_folder_scan_keeps_the_usable_faces_in_name_order() {
    let folder = std::env::temp_dir().join("pdftouch-truetype-test");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a writable temp folder");
    let write = |name: &str, data: Vec<u8>| {
        std::fs::write(folder.join(name), data).expect("the file must be writable");
    };
    write(
        "b.ttf",
        ttf(&Builder {
            family: "Zeta".to_owned(),
            ..Builder::default()
        }),
    );
    write(
        "a.ttf",
        ttf(&Builder {
            family: "alfa".to_owned(),
            ..Builder::default()
        }),
    );
    write(
        "c.ttf",
        ttf(&Builder {
            family: "Gama".to_owned(),
            fs_type: 2, // the licence forbids embedding
            ..Builder::default()
        }),
    );
    write("d.txt", ttf(&Builder::default())); // not a font file name
    write("e.ttf", b"not a font at all".to_vec());

    let labels: Vec<String> = scan_folder(&folder).iter().map(FaceLabel::of).collect();
    assert_eq!(labels, vec!["alfa Regular", "Zeta Regular"]);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A tiny helper so the assertion above reads as a list of labels.
trait FaceLabel {
    fn of(&self) -> String;
}

impl FaceLabel for pdftouch_core::truetype::FaceInfo {
    fn of(&self) -> String {
        self.label()
    }
}

// -------------------------------------------------------------------- embedding

#[test]
fn an_embedding_scales_every_measure_to_a_thousandth_of_an_em() {
    let embed = embedding(&font(&Builder {
        units_per_em: 2000,
        advance: 500,
        ..Builder::default()
    }))
    .expect("an embeddable font");
    assert_eq!(embed.ps_name, "Kutu-Regular");
    assert_eq!(embed.font_bbox, [0, -100, 300, 400]);
    assert_eq!((embed.ascent, embed.descent), (400, -100));
    assert_eq!(embed.cap_height, 350);
    assert_eq!(embed.widths, vec![250; 4]);
    assert_eq!(embed.default_width, 1000);
    assert_eq!(embed.flags, 32);
    assert_eq!(embed.stem_v, 80);
}

#[test]
fn a_measure_exactly_between_two_values_rounds_to_the_even_one() {
    // 1000/2000 of 5 is 2.5 and of 15 is 7.5; Python's round gives 2 and 8
    let widths = |advance: u16| {
        embedding(&font(&Builder {
            units_per_em: 2000,
            advance,
            ..Builder::default()
        }))
        .expect("an embeddable font")
        .widths[0]
    };
    assert_eq!(widths(5), 2);
    assert_eq!(widths(15), 8);
}

#[test]
fn the_flags_say_fixed_pitch_and_italic() {
    let flags = |builder: Builder| embedding(&font(&builder)).expect("embeddable").flags;
    assert_eq!(
        flags(Builder {
            fixed_pitch: 1,
            ..Builder::default()
        }),
        33
    );
    assert_eq!(
        flags(Builder {
            italic_angle: -12 * 65536,
            ..Builder::default()
        }),
        96
    );
    // macStyle bit 1 is italic as well, even with no slant in post
    assert_eq!(
        flags(Builder {
            mac_style: 2,
            ..Builder::default()
        }),
        96
    );
}

#[test]
fn a_heavy_font_gets_a_thicker_stem() {
    assert_eq!(
        embedding(&font(&Builder {
            weight: 700,
            ..Builder::default()
        }))
        .expect("embeddable")
        .stem_v,
        140
    );
}

#[test]
fn a_font_whose_licence_forbids_embedding_is_refused() {
    for fs_type in [0x0002, 0x0200] {
        let font = font(&Builder {
            fs_type,
            ..Builder::default()
        });
        assert!(!font.embeddable());
        assert!(matches!(
            embedding(&font),
            Err(TrueTypeError::NotEmbeddable(_))
        ));
    }
    // the other bits are permissions this program does not mind
    for fs_type in [0x0004, 0x0008] {
        assert!(
            font(&Builder {
                fs_type,
                ..Builder::default()
            })
            .embeddable()
        );
    }
}

#[test]
fn an_embedding_recognizes_the_copy_it_made_earlier() {
    let embed = embedding(&font(&Builder::default())).expect("embeddable");
    let length = embed.program.len() as i64;
    let same = FontCandidate {
        subtype: Some("Type0"),
        base_font: Some("Kutu-Regular"),
        ours: true,
        length1: Some(length),
    };
    assert!(embed.matches(&same));
    assert!(!embed.matches(&FontCandidate {
        ours: false,
        ..same
    }));
    assert!(!embed.matches(&FontCandidate {
        subtype: Some("TrueType"),
        ..same
    }));
    assert!(!embed.matches(&FontCandidate {
        base_font: Some("Baska"),
        ..same
    }));
    assert!(!embed.matches(&FontCandidate {
        length1: Some(length + 1),
        ..same
    }));
    assert!(!embed.matches(&FontCandidate::default()));
}

// ------------------------------------------------------------------- to_unicode

#[test]
fn the_to_unicode_map_names_every_glyph_by_its_lowest_code_point() {
    let cmap = [(0x41, 7), (0x61, 7), (0x42, 8)].into_iter().collect();
    let text = String::from_utf8(to_unicode_cmap(&cmap)).expect("the CMap is ASCII");
    assert!(text.starts_with("/CIDInit /ProcSet findresource begin\n"));
    assert!(text.contains("2 beginbfchar\n<0007> <0041>\n<0008> <0042>\nendbfchar"));
    assert!(!text.contains("0061")); // 0x41 is lower than 0x61, so it wins
    assert!(text.ends_with("\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend"));
}

#[test]
fn glyph_zero_and_glyphs_past_two_bytes_are_left_out() {
    let cmap = [(0x41, 0), (0x42, 0x1_0000), (0x43, 9)]
        .into_iter()
        .collect();
    let text = String::from_utf8(to_unicode_cmap(&cmap)).expect("the CMap is ASCII");
    assert!(text.contains("1 beginbfchar\n<0009> <0043>\nendbfchar"));
}

#[test]
fn a_code_point_past_the_basic_plane_takes_two_units() {
    let cmap = [(0x1_F600, 5)].into_iter().collect();
    let text = String::from_utf8(to_unicode_cmap(&cmap)).expect("the CMap is ASCII");
    assert!(text.contains("<0005> <D83DDE00>"));
}

#[test]
fn the_entries_are_written_a_hundred_to_a_block() {
    let cmap: BTreeMap<u32, u32> = (0..250u32).map(|i| (0x100 + i, i + 1)).collect();
    let text = String::from_utf8(to_unicode_cmap(&cmap)).expect("the CMap is ASCII");
    assert_eq!(text.matches("beginbfchar").count(), 3);
    assert_eq!(text.matches("100 beginbfchar").count(), 2);
    assert_eq!(text.matches("50 beginbfchar").count(), 1);
}

#[test]
fn an_empty_map_still_makes_a_valid_cmap() {
    let text = String::from_utf8(to_unicode_cmap(&BTreeMap::new())).expect("the CMap is ASCII");
    assert!(!text.contains("beginbfchar"));
    assert!(text.contains("1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange"));
}
