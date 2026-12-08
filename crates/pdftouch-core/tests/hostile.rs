//! Hostile input: no parser in the core may panic, whatever bytes it is given.
//!
//! A fixed-seed generator bends a few good inputs (flip, cut, insert, repeat a stretch) and
//! feeds them to every reader that takes bytes from a file. The answer may be an error; it
//! may never be a panic. Same seed, same inputs, so a failure can be run again.

use pdftouch_core::editor::{PageEditor, PageModel, ResourceCategory, TextEdit};
use pdftouch_core::fonts::parse_to_unicode;
use pdftouch_core::fonts::{CodeBytes, FontInfo};
use pdftouch_core::imagefile::parse_jpeg;
use pdftouch_core::interpreter::{Interpreter, NoResources, Resources};
use pdftouch_core::lexer::Name;
use pdftouch_core::lexer::tokenize;
use pdftouch_core::matrix::Matrix;
use pdftouch_core::pagerange::parse_page_range;
use pdftouch_core::truetype::{TrueTypeFont, scan_data};

/// xorshift64: small, fixed, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Bytes that stress the readers: delimiters, escapes, digits, signs and high bytes.
const SPICE: &[u8] = b"()<>[]{}/%\\#\r\n \t.-+0123456789ABEIDT*'\"\0\xff\x80";

fn bend(seed: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut data = seed.to_vec();
    for _ in 0..=rng.below(6) {
        match rng.below(5) {
            0 if !data.is_empty() => {
                let at = rng.below(data.len());
                data[at] ^= 1 << rng.below(8);
            }
            1 => {
                let keep = rng.below(data.len() + 1);
                data.truncate(keep);
            }
            2 => {
                let at = rng.below(data.len() + 1);
                let byte = SPICE[rng.below(SPICE.len())];
                data.insert(at, byte);
            }
            3 if !data.is_empty() => {
                let from = rng.below(data.len());
                let to = (from + rng.below(32)).min(data.len());
                let piece = data[from..to].to_vec();
                let at = rng.below(data.len() + 1);
                data.splice(at..at, piece);
            }
            _ if !data.is_empty() => {
                let at = rng.below(data.len());
                data[at] = SPICE[rng.below(SPICE.len())];
            }
            _ => {}
        }
    }
    data
}

const CONTENT: &[&[u8]] = &[
    b"q 1 0 0 1 10 20 cm 0 0 100 50 re f Q",
    b"BT /F1 12 Tf 72 700 Td (Hello \\(world\\)) Tj [(A) -120 (B)] TJ ET",
    b"/GS1 gs 1 0 0 RG 2 w 10 10 m 50 50 l 90 10 l h S",
    b"q 100 0 0 100 0 0 cm BI /W 2 /H 2 /BPC 8 /CS /G ID \x00\x01\x02\x03 EI Q",
    b"/Im1 Do <48656C6C6F> Tj /A#20B gs << /K [1 2 (x)] /N /V >> BDC EMC",
    b"0 0 m 10 10 20 20 30 30 c 1 2 3 cm 1e-9 0 0 1 0 0 Tm -.5 +.5 0. . -",
];

const CMAP: &[u8] = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
1 begincodespacerange <00> <FF> endcodespacerange\n\
2 beginbfchar <41> <0041> <42> <D83DDE00> endbfchar\n\
1 beginbfrange <61> <63> <0061> endbfrange\n\
1 beginbfrange <70> <72> [<0070> <0071> <0072>] endbfrange\n\
endcmap end end";

const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00\x01\x01\x01\x00\x48\x00\x48\x00\x00\
\xFF\xE1\x00\x20Exif\x00\x00II*\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\
\xFF\xC0\x00\x0B\x08\x00\x10\x00\x20\x01\x01\x11\x00\xFF\xDA\x00\x02";

/// A tiny TrueType file: the table directory and nothing the tables would need.
fn small_font() -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0, 0, 2, 0, 32, 0, 1, 0, 0];
    for (tag, offset, length) in [(*b"head", 44_u32, 8_u32), (*b"cmap", 52, 4)] {
        out.extend_from_slice(&tag);
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&length.to_be_bytes());
    }
    out.extend_from_slice(&[0; 16]);
    out
}

const ROUNDS: usize = 4000;

/// `HOSTILE_ROUNDS=400000` runs the same test far deeper.
fn rounds() -> usize {
    std::env::var("HOSTILE_ROUNDS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(ROUNDS)
}

#[test]
fn content_streams_never_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut read, mut objects) = (0, 0);
    for round in 0..rounds() {
        let seed = CONTENT[round % CONTENT.len()];
        let data = bend(seed, &mut rng);
        let Ok(instructions) = tokenize(&data) else {
            continue;
        };
        let found = Interpreter::new(&data, &instructions, &NoResources).run();
        read += 1;
        objects += found.objects.len();
        let _ = pdftouch_core::clipboard::references(&data);
        let _ = pdftouch_core::clipboard::rewrite(&data, &[]);
    }
    // the bending must leave most inputs readable, or the test proves nothing
    assert!(read > rounds() / 2, "only {read} inputs were read");
    assert!(objects > rounds() / 8, "only {objects} objects came out");
}

/// A page with one font and nothing else; it only has to hold still while the editor works.
struct Page(FontInfo);

impl Page {
    fn new() -> Self {
        Self(FontInfo {
            resource_name: "F1".to_owned(),
            base_font: "Helvetica".to_owned(),
            has_widths: true,
            cmap_supported: true,
            code_bytes: CodeBytes::One,
            default_width: 500.0,
            ..FontInfo::default()
        })
    }
}

impl Resources for Page {
    fn font(&self, name: &str) -> Option<&FontInfo> {
        (name == "F1").then_some(&self.0)
    }
}

impl PageModel for Page {
    type Resource = usize;

    fn add_resource(&mut self, _category: ResourceCategory, _resource: usize) -> Name {
        Name::new("Fpe1")
    }

    fn alpha_state(&mut self, _fill: f64, _stroke: f64) -> Name {
        Name::new("GSa1")
    }
}

#[test]
fn page_editor_never_panics() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for round in 0..rounds() / 2 {
        let seed = CONTENT[round % CONTENT.len()];
        let data = bend(seed, &mut rng);
        let Ok(mut editor) = PageEditor::new(Page::new(), data) else {
            continue;
        };
        let count = editor.objects().len();
        for index in 0..count + 1 {
            let edit = TextEdit {
                text: Some("edited".to_owned()),
                ..TextEdit::default()
            };
            let _ = editor.edit_text(index, &edit);
            let _ = editor.transform_object(index, Matrix::new(1.0, 0.0, 0.0, 1.0, 5.0, 5.0));
            let _ = editor.set_opacity(index, 0.5);
            let _ = pdftouch_core::clipboard::copy_object(
                &editor,
                index,
                [0.0, 0.0, 600.0, 800.0],
                None,
            );
            let _ = editor.delete_object(index);
        }
    }
}

#[test]
fn character_maps_never_panic() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for _ in 0..rounds() {
        let data = bend(CMAP, &mut rng);
        let _ = parse_to_unicode(&data);
    }
}

#[test]
fn jpeg_headers_never_panic() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for _ in 0..rounds() {
        let data = bend(JPEG, &mut rng);
        let _ = parse_jpeg(&data);
    }
}

#[test]
fn font_files_never_panic() {
    let mut rng = Rng(0x0F0F_1234_ABCD_9876);
    let seed = small_font();
    for _ in 0..rounds() {
        let data = bend(&seed, &mut rng);
        let _ = scan_data(std::path::Path::new("x.ttf"), &data);
        let _ = TrueTypeFont::new(data, 0);
    }
}

#[test]
fn page_ranges_never_panic() {
    let mut rng = Rng(0xCAFE_BABE_1357_9BDF);
    for _ in 0..rounds() {
        let text =
            String::from_utf8_lossy(&bend(b"1-3, 5, 7-, -2, 9 - 12,odd", &mut rng)).into_owned();
        for pages in [0, 1, 7, 100] {
            let _ = parse_page_range(&text, pages);
        }
    }
}

#[test]
fn truncated_lexer_and_jpeg_headers_never_panic() {
    // kesik ad kacisi, kesik hex dizgi/sozluk, EI'siz satir ici resim, kesik sayilar
    let streams: [&[u8]; 9] = [
        b"/A#",
        b"/A#4",
        b"/A#41",
        b"<",
        b"<41",
        b"<<",
        b"<</A",
        b"BI /W 1 ID ",
        b"+",
    ];
    for s in streams {
        let _ = tokenize(s);
    }
    // kesik JFIF / Exif / SOF bolumleri
    let jpegs: [&[u8]; 5] = [
        b"\xFF\xD8\xFF\xC0\x00\x02",
        b"\xFF\xD8\xFF\xC0\x00\x08\x08\x00\x01\x00\x01",
        b"\xFF\xD8\xFF\xE0\x00\x07JFIF\0",
        b"\xFF\xD8\xFF\xE1\x00\x08Exif\0\0",
        b"\xFF\xD8\xFF\xE1\x00\x0AExif\0\0MM",
    ];
    for j in jpegs {
        let _ = parse_jpeg(j);
    }
}

#[test]
fn truncated_cmaps_and_page_ranges_never_panic() {
    let cmaps: [&[u8]; 4] = [
        b"beginbfrange <0001> <0002> [<00",
        b"beginbfrange <0001> <0002> [",
        b"beginbfchar <0001> <00endbfchar",
        b"beginbfrange <0001> <0002> endbfrange",
    ];
    for c in cmaps {
        let _ = parse_to_unicode(c);
    }
    for r in ["+", "-", "", "+-", "1-", "-1", "+1_"] {
        let _ = parse_page_range(r, 5);
    }
}
