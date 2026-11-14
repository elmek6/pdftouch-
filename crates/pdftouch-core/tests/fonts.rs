//! Reading a font out of a page's resource dictionary.
//!
//! The font dictionaries are written as PDF syntax and parsed with our own lexer, which
//! is what the comparison dumper does too, so a case here can be pasted into the corpus
//! of `tools/karsilastir_fontlar.py` unchanged.

use pdftouch_core::fonts::{
    CMapError, CodeBytes, FontDict, FontError, FontInfo, FontTable, parse_to_unicode,
};
use pdftouch_core::lexer::{Dict, Lexer, Object, Token};

/// A dictionary written as PDF syntax, `<< /Type /Font ... >>`.
fn dict(text: &str) -> Dict {
    match Lexer::new(text.as_bytes()).read_object() {
        Ok(Token::Object(Object::Dict(dict))) => dict,
        other => panic!("not a dictionary: {other:?}"),
    }
}

/// A font with no `/ToUnicode` map.
fn font(entries: &str) -> Result<FontInfo, FontError> {
    FontInfo::load(
        "F1",
        &FontDict {
            entries: dict(entries),
            ..FontDict::default()
        },
    )
}

/// A Type0 font, whose widths live in the descendant dictionary.
fn composite(entries: &str, descendant: &str, cmap: Option<&str>) -> Result<FontInfo, FontError> {
    FontInfo::load(
        "F2",
        &FontDict {
            entries: dict(entries),
            descendant: Some(dict(descendant)),
            to_unicode: cmap.map(|text| text.as_bytes().to_vec()),
        },
    )
}

/// The character of one code, as the simple encoding table has it.
fn simple(info: &FontInfo, code: u32) -> Option<&str> {
    info.simple_map.get(&code).map(String::as_str)
}

// --------------------------------------------------------------------- simple fonts

#[test]
fn a_simple_font_takes_its_widths_from_first_char_and_widths() {
    let info = font(
        "<< /Type /Font /Subtype /TrueType /BaseFont /Arial /Encoding /WinAnsiEncoding
            /FirstChar 65 /Widths [667 0 722]
            /FontDescriptor << /MissingWidth 500 /FontFile2 1 >> >>",
    )
    .expect("the font must load");

    assert_eq!(info.resource_name, "F1");
    assert_eq!(info.base_font, "Arial");
    assert!(!info.is_type0);
    assert_eq!(info.code_bytes, CodeBytes::One);
    assert!(info.has_widths);
    assert!(info.cmap_supported);
    assert!(info.embedded);
    assert!(!info.subset);
    assert_eq!(info.width(65), 667.0);
    assert_eq!(info.width(67), 722.0);
    assert_eq!(info.width(99), 500.0); // /MissingWidth
    assert_eq!(info.label(), "Arial (embedded)");
    // the zero width of code 66 means the glyph is not in the font
    assert_eq!(info.available_chars(), "AC");
    assert_eq!(info.decode(b"AC"), "AC");
    assert_eq!(info.encode("CA").expect("both glyphs are there"), b"CA");
}

#[test]
fn a_font_without_widths_is_a_standard_14_font() {
    let info =
        font("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>").expect("the font must load");
    assert!(!info.has_widths);
    assert_eq!(info.default_width, 0.0);
    assert!(info.widths.is_empty());
    assert!(!info.embedded);
    assert_eq!(info.label(), "Helvetica (not embedded)");
    // no widths means every code of the encoding can be written
    assert_eq!(info.encode("Aa").expect("cp1252 has both"), b"Aa");
}

#[test]
fn a_six_letter_prefix_marks_a_subset() {
    let subset = font("<< /BaseFont /ABCDEF+Arial >>").expect("loads");
    assert!(subset.subset);
    assert_eq!(subset.label(), "ABCDEF+Arial (not embedded, subset)");
    assert!(!font("<< /BaseFont /ABCDE+Arial >>").expect("loads").subset);
    assert!(!font("<< /BaseFont /abcdef+Arial >>").expect("loads").subset);
    assert!(
        !font("<< /BaseFont /ABCDEFG+Arial >>")
            .expect("loads")
            .subset
    );
    // the prefix is all the Python original asks for: nothing has to follow the plus
    assert!(font("<< /BaseFont /ABCDEF+ >>").expect("loads").subset);
    assert!(!font("<< >>").expect("loads").subset);
}

#[test]
fn an_embedded_font_is_one_with_any_font_file_key() {
    for key in ["FontFile", "FontFile2", "FontFile3"] {
        let info = font(&format!("<< /FontDescriptor << /{key} 7 >> >>")).expect("loads");
        assert!(info.embedded, "/{key} must count as embedded");
    }
    assert!(
        !font("<< /FontDescriptor << /Flags 4 >> >>")
            .expect("loads")
            .embedded
    );
}

// ----------------------------------------------------------------------- encodings

#[test]
fn the_base_encoding_decides_the_characters_above_ascii() {
    let win = font("<< /Encoding /WinAnsiEncoding >>").expect("loads");
    let mac = font("<< /Encoding /MacRomanEncoding >>").expect("loads");
    let standard = font("<< /Encoding /StandardEncoding >>").expect("loads");

    assert_eq!(simple(&win, 0x80), Some("\u{20ac}")); // euro
    assert_eq!(simple(&mac, 0x80), Some("\u{c4}")); // A dieresis
    assert_eq!(simple(&standard, 0x80), Some("\u{80}")); // Latin-1: itself
    // cp1252 leaves five codes undefined, so they have no character at all
    assert_eq!(simple(&win, 0x81), None);
    assert!(simple(&mac, 0x81).is_some());
    // codes below 32 are never in the table
    assert_eq!(simple(&win, 31), None);
    assert_eq!(simple(&win, 32), Some(" "));
}

#[test]
fn an_absent_or_unknown_encoding_means_win_ansi() {
    let absent = font("<< >>").expect("loads");
    let unknown = font("<< /Encoding /MacExpertEncoding >>").expect("loads");
    let table = font("<< /Encoding << /Type /Encoding >> >>").expect("loads");
    for info in [&absent, &unknown, &table] {
        assert_eq!(simple(info, 0x80), Some("\u{20ac}"));
    }
}

#[test]
fn an_encoding_dictionary_names_its_base_inside() {
    let info = font("<< /Encoding << /BaseEncoding /MacRomanEncoding >> >>").expect("loads");
    assert_eq!(simple(&info, 0x80), Some("\u{c4}"));
    // a /BaseEncoding that is not a name falls back to cp1252, as in the Python original
    let broken = font("<< /Encoding << /BaseEncoding 3 >> >>").expect("loads");
    assert_eq!(simple(&broken, 0x80), Some("\u{20ac}"));
}

#[test]
fn differences_replace_single_codes() {
    let info = font(
        "<< /Encoding << /BaseEncoding /WinAnsiEncoding
             /Differences [65 /Scedilla /gbreve 200 /Idotaccent] >> >>",
    )
    .expect("loads");
    assert_eq!(simple(&info, 65), Some("\u{15e}")); // S cedilla
    assert_eq!(simple(&info, 66), Some("\u{11f}")); // g breve, the code after it
    assert_eq!(simple(&info, 67), Some("C")); // untouched
    assert_eq!(simple(&info, 200), Some("\u{130}")); // I dot above
}

#[test]
fn a_glyph_name_this_program_does_not_know_empties_the_code() {
    let info = font("<< /Encoding << /Differences [65 /Alpha /B] >> >>").expect("loads");
    assert_eq!(simple(&info, 65), None); // /Alpha is not in the table: no character
    assert_eq!(simple(&info, 66), Some("B"));
    assert_eq!(info.decode(b"AB"), "\u{fffd}B");
}

#[test]
fn a_real_number_in_differences_is_truncated_towards_zero() {
    let info = font("<< /Encoding << /Differences [65.9 /B] >> >>").expect("loads");
    assert_eq!(simple(&info, 65), Some("B"));
}

#[test]
fn a_differences_array_that_is_not_an_array_fails_to_load() {
    assert_eq!(
        font("<< /Encoding << /Differences /A >> >>"),
        Err(FontError::NotAnArray("Differences"))
    );
    assert_eq!(
        font("<< /Encoding << /Differences [(A) /B] >> >>"),
        Err(FontError::NotANumber("Differences"))
    );
}

// ------------------------------------------------------------------ composite fonts

#[test]
fn a_type0_font_reads_two_byte_codes_and_the_w_array() {
    let info = composite(
        "<< /Subtype /Type0 /BaseFont /ABCDEF+Arial /Encoding /Identity-H >>",
        "<< /DW 1000 /W [3 [500 600] 10 12 700] >>",
        None,
    )
    .expect("the font must load");

    assert!(info.is_type0);
    assert_eq!(info.code_bytes, CodeBytes::Two);
    assert!(info.cmap_supported);
    assert!(!info.vertical);
    assert!(info.subset);
    assert_eq!(info.width(3), 500.0);
    assert_eq!(info.width(4), 600.0);
    assert_eq!(info.width(10), 700.0);
    assert_eq!(info.width(12), 700.0);
    assert_eq!(info.width(13), 1000.0); // /DW
    assert_eq!(info.codes(b"\x00\x03\x00\x04"), [3, 4]);
}

#[test]
fn a_type0_font_without_a_w_array_still_has_a_default_width() {
    let info =
        composite("<< /Subtype /Type0 /Encoding /Identity-H >>", "<< >>", None).expect("loads");
    assert_eq!(info.default_width, 1000.0);
    assert!(info.widths.is_empty());
    assert!(info.has_widths);
}

#[test]
fn identity_v_is_vertical_and_another_cmap_is_not_supported() {
    let vertical =
        composite("<< /Subtype /Type0 /Encoding /Identity-V >>", "<< >>", None).expect("loads");
    assert!(vertical.vertical);
    assert!(vertical.cmap_supported);

    let other = composite(
        "<< /Subtype /Type0 /BaseFont /Gothic /Encoding /UniJIS-UCS2-H >>",
        "<< >>",
        None,
    )
    .expect("loads");
    assert!(!other.cmap_supported);
    assert_eq!(other.encode("A").expect_err("no CMap, no text").chars, "A");
}

#[test]
fn a_type0_font_without_a_descendant_cannot_load() {
    let broken = FontInfo::load(
        "F2",
        &FontDict {
            entries: dict("<< /Subtype /Type0 /Encoding /Identity-H >>"),
            ..FontDict::default()
        },
    );
    assert_eq!(broken, Err(FontError::NoDescendantFont));
    assert_eq!(
        broken.unwrap_err().to_string(),
        "a Type0 font without a descendant font"
    );
}

#[test]
fn the_descendant_carries_the_descriptor_of_a_type0_font() {
    let info = composite(
        "<< /Subtype /Type0 /Encoding /Identity-H >>",
        "<< /FontDescriptor << /FontFile2 9 >> >>",
        None,
    )
    .expect("loads");
    assert!(info.embedded);
}

#[test]
fn a_broken_w_array_fails_to_load() {
    let cases = [
        ("<< /W [3] >>", FontError::TruncatedWidths),
        ("<< /W [3 10] >>", FontError::TruncatedWidths),
        ("<< /W [/A [500]] >>", FontError::NotANumber("W")),
        ("<< /W [3 [(x)]] >>", FontError::NotANumber("W")),
        ("<< /W /None >>", FontError::NotAnArray("W")),
        ("<< /DW /None >>", FontError::NotANumber("DW")),
    ];
    for (descendant, expected) in cases {
        let got = composite(
            "<< /Subtype /Type0 /Encoding /Identity-H >>",
            descendant,
            None,
        );
        assert_eq!(got, Err(expected), "{descendant}");
    }
}

#[test]
fn a_broken_simple_width_array_fails_to_load() {
    assert_eq!(
        font("<< /Widths /None >>"),
        Err(FontError::NotAnArray("Widths"))
    );
    assert_eq!(
        font("<< /Widths [(x)] >>"),
        Err(FontError::NotANumber("Widths"))
    );
    assert_eq!(
        font("<< /FirstChar /A /Widths [500] >>"),
        Err(FontError::NotANumber("FirstChar"))
    );
    assert_eq!(
        font("<< /Widths [500] /FontDescriptor << /MissingWidth /A >> >>"),
        Err(FontError::NotANumber("MissingWidth"))
    );
}

// ------------------------------------------------------------------ ToUnicode CMaps

/// A CMap body wrapped in the lines a real `/ToUnicode` stream carries around it.
fn cmap(body: &str) -> String {
    format!(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
         /CMapName /Adobe-Identity-UCS def\n{body}\nendcmap CMapName currentdict \
         /CMap defineresource pop end end"
    )
}

#[test]
fn bfchar_entries_map_one_code_each() {
    let map =
        parse_to_unicode(cmap("2 beginbfchar <0003> <0041> <0004> <0042> endbfchar").as_bytes())
            .expect("a valid CMap");
    assert_eq!(map[&3], "A");
    assert_eq!(map[&4], "B");
    assert_eq!(map.len(), 2);
}

#[test]
fn a_bfchar_destination_may_be_a_ligature_or_empty() {
    let map =
        parse_to_unicode(b"beginbfchar <01> <00660069> <02> <> endbfchar").expect("a valid CMap");
    assert_eq!(map[&1], "fi");
    assert_eq!(map[&2], "");
}

#[test]
fn a_surrogate_pair_is_one_character_and_a_lone_one_is_replaced() {
    let map = parse_to_unicode(b"beginbfchar <01> <d83dde00> <02> <d800> <03> <41> endbfchar")
        .expect("a valid CMap");
    assert_eq!(map[&1], "\u{1f600}");
    assert_eq!(map[&2], "\u{fffd}");
    assert_eq!(map[&3], "\u{fffd}"); // one byte is half a code unit
}

#[test]
fn a_bfrange_increments_the_last_byte_of_its_destination() {
    let map = parse_to_unicode(b"beginbfrange <0010> <0013> <0041> endbfrange").expect("valid");
    assert_eq!(
        (0x10..=0x13).map(|c| map[&c].clone()).collect::<Vec<_>>(),
        ["A", "B", "C", "D"]
    );
    assert_eq!(map.len(), 4);
}

#[test]
fn a_bfrange_destination_byte_wraps_at_256() {
    let map = parse_to_unicode(b"beginbfrange <0000> <0100> <00ff> endbfrange").expect("valid");
    assert_eq!(map[&0], "\u{ff}");
    assert_eq!(map[&1], "\u{0}"); // 0xFF + 1, wrapped: the high byte is left alone
    assert_eq!(map[&0x100], "\u{ff}"); // 0xFF + 0x100, wrapped again
}

#[test]
fn a_bfrange_may_list_its_destinations() {
    let map = parse_to_unicode(b"beginbfrange <01> <03> [<0041> <> <00660069>] endbfrange")
        .expect("valid");
    assert_eq!(map[&1], "A");
    assert_eq!(map[&2], "");
    assert_eq!(map[&3], "fi");
}

#[test]
fn a_listed_bfrange_ignores_its_own_upper_bound() {
    // the Python original walks the array, not the range: a longer array keeps going
    let map = parse_to_unicode(b"beginbfrange <01> <01> [<0041> <0042>] endbfrange").expect("ok");
    assert_eq!(map[&1], "A");
    assert_eq!(map[&2], "B");
}

#[test]
fn a_reversed_bfrange_maps_nothing() {
    let map = parse_to_unicode(b"beginbfrange <0013> <0010> <0041> endbfrange").expect("valid");
    assert!(map.is_empty());
}

#[test]
fn later_entries_win_and_the_count_is_ignored() {
    let map = parse_to_unicode(
        b"99 beginbfchar <01> <0041> endbfchar beginbfrange <01> <01> <0042> endbfrange",
    )
    .expect("valid");
    assert_eq!(map[&1], "B"); // the ranges are read after the chars, as in Python
}

#[test]
fn junk_between_entries_is_skipped() {
    let map =
        parse_to_unicode(b"beginbfchar <01> <0041> /Name 12 (text) <02> <0042> [ ] <03 endbfchar")
            .expect("valid");
    assert_eq!(map[&1], "A");
    assert_eq!(map[&2], "B");
    assert_eq!(map.len(), 2);
}

#[test]
fn an_unterminated_block_maps_nothing() {
    let map = parse_to_unicode(b"beginbfchar <01> <0041>").expect("valid");
    assert!(map.is_empty());
    // a block that does end is still read when a later one does not
    let map = parse_to_unicode(b"beginbfchar <01> <0041> endbfchar beginbfchar <02> <0042>")
        .expect("valid");
    assert_eq!(map.len(), 1);
}

#[test]
fn several_blocks_are_all_read() {
    let map = parse_to_unicode(
        b"beginbfchar <01> <0041> endbfchar beginbfchar <02> <0042> endbfchar
          beginbfrange <03> <04> <0043> endbfrange",
    )
    .expect("valid");
    assert_eq!(map.len(), 4);
    assert_eq!(map[&4], "D");
}

#[test]
fn an_odd_number_of_hex_digits_is_an_error() {
    assert_eq!(
        parse_to_unicode(b"beginbfchar <01> <041> endbfchar"),
        Err(CMapError::OddHexDigits)
    );
    assert_eq!(
        parse_to_unicode(b"beginbfrange <01> <02> <041> endbfrange"),
        Err(CMapError::OddHexDigits)
    );
}

#[test]
fn a_bfrange_with_an_empty_destination_is_an_error() {
    assert_eq!(
        parse_to_unicode(b"beginbfrange <01> <02> <> endbfrange"),
        Err(CMapError::EmptyRangeDestination)
    );
    // an empty destination is harmless when the range is empty, as in Python
    assert!(
        parse_to_unicode(b"beginbfrange <02> <01> <> endbfrange")
            .expect("valid")
            .is_empty()
    );
}

#[test]
fn a_code_wider_than_32_bits_is_an_error() {
    assert_eq!(
        parse_to_unicode(b"beginbfchar <1000000000> <0041> endbfchar"),
        Err(CMapError::CodeTooLarge)
    );
    // leading zeros are not width
    assert_eq!(
        parse_to_unicode(b"beginbfchar <00000000000041> <0041> endbfchar").expect("valid")[&0x41],
        "A"
    );
}

#[test]
fn a_cmap_that_cannot_be_read_takes_the_font_with_it() {
    let broken = composite(
        "<< /Subtype /Type0 /Encoding /Identity-H >>",
        "<< >>",
        Some("beginbfchar <01> <041> endbfchar"),
    );
    assert_eq!(broken, Err(FontError::CMap(CMapError::OddHexDigits)));
    assert_eq!(
        broken.unwrap_err().to_string(),
        "the /ToUnicode CMap has a hex string with an odd number of digits"
    );
}

#[test]
fn a_cid_subset_reads_its_text_through_the_cmap() {
    let info = composite(
        "<< /Subtype /Type0 /BaseFont /ABCDEF+Arial /Encoding /Identity-H >>",
        "<< /DW 1000 /W [3 [500 600]] >>",
        Some(&cmap("2 beginbfchar <0003> <0041> <0004> <0042> endbfchar")),
    )
    .expect("loads");

    assert_eq!(info.decode(b"\x00\x03\x00\x04"), "AB");
    assert_eq!(info.available_chars(), "AB");
    assert_eq!(info.encode("BA").expect("both glyphs"), b"\x00\x04\x00\x03");
    // a code the CMap does not mention cannot be read
    assert_eq!(info.decode(b"\x00\x09"), "\u{fffd}");
}

#[test]
fn a_tounicode_map_beats_the_simple_encoding() {
    let info = FontInfo::load(
        "F1",
        &FontDict {
            entries: dict("<< /Subtype /TrueType /Encoding /WinAnsiEncoding >>"),
            to_unicode: Some(b"beginbfchar <41> <0042> endbfchar".to_vec()),
            ..FontDict::default()
        },
    )
    .expect("loads");
    assert_eq!(info.decode(b"A"), "B"); // the CMap wins
    assert_eq!(simple(&info, 65), Some("A")); // the encoding table is still there
    assert_eq!(info.available_chars(), "B"); // but available_chars follows the CMap
}

// ----------------------------------------------------------------------- font table

#[test]
fn a_font_table_keeps_the_fonts_that_failed() {
    let table = FontTable::load([
        (
            "F1".to_owned(),
            FontDict {
                entries: dict("<< /BaseFont /Helvetica >>"),
                ..FontDict::default()
            },
        ),
        (
            "F2".to_owned(),
            FontDict {
                entries: dict("<< /Subtype /Type0 /Encoding /Identity-H >>"),
                ..FontDict::default()
            },
        ),
    ]);

    assert_eq!(table.len(), 2);
    assert!(!table.is_empty());
    assert_eq!(table.names().collect::<Vec<_>>(), ["F1", "F2"]);
    assert_eq!(table.get("F1").expect("F1 loaded").base_font, "Helvetica");
    assert_eq!(table.get("F1").expect("F1 loaded").resource_name, "F1");
    assert!(table.get("F2").is_none());
    assert_eq!(table.error("F2"), Some(&FontError::NoDescendantFont));
    assert!(table.error("F1").is_none());
    // a broken font is still a font the page refers to
    assert!(table.contains("F2"));
    assert!(!table.contains("F9"));
    assert_eq!(
        table.loaded().map(|(name, _)| name).collect::<Vec<_>>(),
        ["F1"]
    );
    // nothing at all is the empty table
    assert!(FontTable::default().is_empty());
}

/// One `bfrange` line must not ask for four billion entries (found by `tests/hostile.rs`).
#[test]
fn a_huge_bfrange_is_refused_not_expanded() {
    let huge = b"1 beginbfrange <00000000> <FFFFFFFF> <0041> endbfrange";
    assert_eq!(parse_to_unicode(huge), Err(CMapError::TooManyCodes));
    // many small ranges add up to the same thing
    let mut many = b"beginbfrange ".to_vec();
    for i in 0..10u32 {
        many.extend_from_slice(
            format!("<{:08X}> <{:08X}> <0041> ", i << 16, (i << 16) + 0xFFFF).as_bytes(),
        );
    }
    many.extend_from_slice(b"endbfrange");
    assert!(
        parse_to_unicode(&many).is_ok(),
        "ten full 16-bit ranges are still fine"
    );
    // and the whole 16-bit space is fine
    let full = b"beginbfrange <0000> <FFFF> <0041> endbfrange";
    assert_eq!(parse_to_unicode(full).map(|map| map.len()), Ok(65_536));
}

/// Found by `tests/hostile.rs` and read from the known debts: a `/W` range up to the largest
/// 32-bit code made four billion entries, and a huge `first` or `/Differences` code overflowed.
#[test]
fn a_huge_width_range_is_clipped_and_huge_codes_do_not_overflow() {
    let info = composite(
        "<< /Subtype /Type0 /BaseFont /X /Encoding /Identity-H >>",
        "<< /DW 1000 /W [0 4294967295 500  9223372036854775807 [1 2 3]] >>",
        None,
    )
    .expect("a readable font");
    assert_eq!(info.width(65), 500.0);
    assert_eq!(info.width(0xFFFF), 500.0);

    let info = font(
        "<< /Subtype /TrueType /BaseFont /X /Encoding << /Differences [9223372036854775807 /A /B /C] >> >>",
    );
    assert!(info.is_ok(), "{info:?}");
}
