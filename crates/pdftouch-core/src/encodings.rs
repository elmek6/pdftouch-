//! Single-byte encoding tables and the glyph names a `/Differences` array may use.
//!
//! The Python original gets the encodings from the standard library
//! (`bytes([code]).decode('cp1252')`) and the glyph names from a small `_GLYPHS` table.
//! Rust has no encoding tables in its standard library, so they are spelled out here --
//! generated from the very codecs the Python version uses, so both sides agree code by
//! code. The tables cover 0x80..=0xFF; below that every encoding here is ASCII.

/// How a simple font turns one byte into one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BaseEncoding {
    /// `/WinAnsiEncoding` (cp1252). The default, as in the Python original: a font with
    /// no `/Encoding`, or one this program does not know, is read as cp1252.
    #[default]
    WinAnsi,
    /// `/MacRomanEncoding`.
    MacRoman,
    /// `/StandardEncoding`, which the Python original reads as Latin-1.
    ///
    /// Latin-1 is not what the specification says Adobe's StandardEncoding is, but it is
    /// what the Python version does, and the two must agree; a font that really uses
    /// StandardEncoding almost always carries a `/ToUnicode` map that wins anyway.
    Standard,
}

impl BaseEncoding {
    /// The encoding an `/Encoding` or `/BaseEncoding` name selects.
    ///
    /// An absent or unknown name means [`BaseEncoding::WinAnsi`], as in the Python
    /// original. The name comes without its slash.
    pub fn from_name(name: Option<&str>) -> Self {
        match name {
            Some("MacRomanEncoding") => Self::MacRoman,
            Some("StandardEncoding") => Self::Standard,
            _ => Self::WinAnsi,
        }
    }

    /// The name of this encoding, without the slash.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WinAnsi => "WinAnsiEncoding",
            Self::MacRoman => "MacRomanEncoding",
            Self::Standard => "StandardEncoding",
        }
    }

    /// The character a code stands for, or `None` where the encoding leaves it undefined.
    ///
    /// cp1252 leaves five codes undefined (0x81, 0x8D, 0x8F, 0x90, 0x9D); the Python
    /// original skips exactly those, because decoding them raises `UnicodeDecodeError`.
    /// Codes below 0x20 are returned as well, although the font loader only asks about
    /// 0x20..=0xFF, just as the Python original does.
    pub fn decode(self, code: u8) -> Option<char> {
        if code < 0x80 {
            return Some(char::from(code));
        }
        let high = usize::from(code - 0x80);
        match self {
            Self::WinAnsi => WIN_ANSI_HIGH.get(high).copied().flatten(),
            Self::MacRoman => MAC_ROMAN_HIGH.get(high).copied().flatten(),
            Self::Standard => Some(char::from(code)),
        }
    }
}

/// The character a `/Differences` glyph name writes, if this program knows the name.
///
/// Glyph names are an external format, so they stay text (Invariant 6).
pub fn glyph(name: &str) -> Option<char> {
    GLYPHS
        .binary_search_by(|(known, _)| (*known).cmp(name))
        .ok()
        .and_then(|i| GLYPHS.get(i))
        .map(|entry| entry.1)
}

/// cp1252 above ASCII; five codes are undefined, as in the Python original.
const WIN_ANSI_HIGH: [Option<char>; 128] = [
    Some('\u{20ac}'),
    None,
    Some('\u{201a}'),
    Some('\u{0192}'), // 0x80
    Some('\u{201e}'),
    Some('\u{2026}'),
    Some('\u{2020}'),
    Some('\u{2021}'), // 0x84
    Some('\u{02c6}'),
    Some('\u{2030}'),
    Some('\u{0160}'),
    Some('\u{2039}'), // 0x88
    Some('\u{0152}'),
    None,
    Some('\u{017d}'),
    None, // 0x8C
    None,
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{201c}'), // 0x90
    Some('\u{201d}'),
    Some('\u{2022}'),
    Some('\u{2013}'),
    Some('\u{2014}'), // 0x94
    Some('\u{02dc}'),
    Some('\u{2122}'),
    Some('\u{0161}'),
    Some('\u{203a}'), // 0x98
    Some('\u{0153}'),
    None,
    Some('\u{017e}'),
    Some('\u{0178}'), // 0x9C
    Some('\u{00a0}'),
    Some('\u{00a1}'),
    Some('\u{00a2}'),
    Some('\u{00a3}'), // 0xA0
    Some('\u{00a4}'),
    Some('\u{00a5}'),
    Some('\u{00a6}'),
    Some('\u{00a7}'), // 0xA4
    Some('\u{00a8}'),
    Some('\u{00a9}'),
    Some('\u{00aa}'),
    Some('\u{00ab}'), // 0xA8
    Some('\u{00ac}'),
    Some('\u{00ad}'),
    Some('\u{00ae}'),
    Some('\u{00af}'), // 0xAC
    Some('\u{00b0}'),
    Some('\u{00b1}'),
    Some('\u{00b2}'),
    Some('\u{00b3}'), // 0xB0
    Some('\u{00b4}'),
    Some('\u{00b5}'),
    Some('\u{00b6}'),
    Some('\u{00b7}'), // 0xB4
    Some('\u{00b8}'),
    Some('\u{00b9}'),
    Some('\u{00ba}'),
    Some('\u{00bb}'), // 0xB8
    Some('\u{00bc}'),
    Some('\u{00bd}'),
    Some('\u{00be}'),
    Some('\u{00bf}'), // 0xBC
    Some('\u{00c0}'),
    Some('\u{00c1}'),
    Some('\u{00c2}'),
    Some('\u{00c3}'), // 0xC0
    Some('\u{00c4}'),
    Some('\u{00c5}'),
    Some('\u{00c6}'),
    Some('\u{00c7}'), // 0xC4
    Some('\u{00c8}'),
    Some('\u{00c9}'),
    Some('\u{00ca}'),
    Some('\u{00cb}'), // 0xC8
    Some('\u{00cc}'),
    Some('\u{00cd}'),
    Some('\u{00ce}'),
    Some('\u{00cf}'), // 0xCC
    Some('\u{00d0}'),
    Some('\u{00d1}'),
    Some('\u{00d2}'),
    Some('\u{00d3}'), // 0xD0
    Some('\u{00d4}'),
    Some('\u{00d5}'),
    Some('\u{00d6}'),
    Some('\u{00d7}'), // 0xD4
    Some('\u{00d8}'),
    Some('\u{00d9}'),
    Some('\u{00da}'),
    Some('\u{00db}'), // 0xD8
    Some('\u{00dc}'),
    Some('\u{00dd}'),
    Some('\u{00de}'),
    Some('\u{00df}'), // 0xDC
    Some('\u{00e0}'),
    Some('\u{00e1}'),
    Some('\u{00e2}'),
    Some('\u{00e3}'), // 0xE0
    Some('\u{00e4}'),
    Some('\u{00e5}'),
    Some('\u{00e6}'),
    Some('\u{00e7}'), // 0xE4
    Some('\u{00e8}'),
    Some('\u{00e9}'),
    Some('\u{00ea}'),
    Some('\u{00eb}'), // 0xE8
    Some('\u{00ec}'),
    Some('\u{00ed}'),
    Some('\u{00ee}'),
    Some('\u{00ef}'), // 0xEC
    Some('\u{00f0}'),
    Some('\u{00f1}'),
    Some('\u{00f2}'),
    Some('\u{00f3}'), // 0xF0
    Some('\u{00f4}'),
    Some('\u{00f5}'),
    Some('\u{00f6}'),
    Some('\u{00f7}'), // 0xF4
    Some('\u{00f8}'),
    Some('\u{00f9}'),
    Some('\u{00fa}'),
    Some('\u{00fb}'), // 0xF8
    Some('\u{00fc}'),
    Some('\u{00fd}'),
    Some('\u{00fe}'),
    Some('\u{00ff}'), // 0xFC
];

/// mac_roman above ASCII; every code is defined.
const MAC_ROMAN_HIGH: [Option<char>; 128] = [
    Some('\u{00c4}'),
    Some('\u{00c5}'),
    Some('\u{00c7}'),
    Some('\u{00c9}'), // 0x80
    Some('\u{00d1}'),
    Some('\u{00d6}'),
    Some('\u{00dc}'),
    Some('\u{00e1}'), // 0x84
    Some('\u{00e0}'),
    Some('\u{00e2}'),
    Some('\u{00e4}'),
    Some('\u{00e3}'), // 0x88
    Some('\u{00e5}'),
    Some('\u{00e7}'),
    Some('\u{00e9}'),
    Some('\u{00e8}'), // 0x8C
    Some('\u{00ea}'),
    Some('\u{00eb}'),
    Some('\u{00ed}'),
    Some('\u{00ec}'), // 0x90
    Some('\u{00ee}'),
    Some('\u{00ef}'),
    Some('\u{00f1}'),
    Some('\u{00f3}'), // 0x94
    Some('\u{00f2}'),
    Some('\u{00f4}'),
    Some('\u{00f6}'),
    Some('\u{00f5}'), // 0x98
    Some('\u{00fa}'),
    Some('\u{00f9}'),
    Some('\u{00fb}'),
    Some('\u{00fc}'), // 0x9C
    Some('\u{2020}'),
    Some('\u{00b0}'),
    Some('\u{00a2}'),
    Some('\u{00a3}'), // 0xA0
    Some('\u{00a7}'),
    Some('\u{2022}'),
    Some('\u{00b6}'),
    Some('\u{00df}'), // 0xA4
    Some('\u{00ae}'),
    Some('\u{00a9}'),
    Some('\u{2122}'),
    Some('\u{00b4}'), // 0xA8
    Some('\u{00a8}'),
    Some('\u{2260}'),
    Some('\u{00c6}'),
    Some('\u{00d8}'), // 0xAC
    Some('\u{221e}'),
    Some('\u{00b1}'),
    Some('\u{2264}'),
    Some('\u{2265}'), // 0xB0
    Some('\u{00a5}'),
    Some('\u{00b5}'),
    Some('\u{2202}'),
    Some('\u{2211}'), // 0xB4
    Some('\u{220f}'),
    Some('\u{03c0}'),
    Some('\u{222b}'),
    Some('\u{00aa}'), // 0xB8
    Some('\u{00ba}'),
    Some('\u{03a9}'),
    Some('\u{00e6}'),
    Some('\u{00f8}'), // 0xBC
    Some('\u{00bf}'),
    Some('\u{00a1}'),
    Some('\u{00ac}'),
    Some('\u{221a}'), // 0xC0
    Some('\u{0192}'),
    Some('\u{2248}'),
    Some('\u{2206}'),
    Some('\u{00ab}'), // 0xC4
    Some('\u{00bb}'),
    Some('\u{2026}'),
    Some('\u{00a0}'),
    Some('\u{00c0}'), // 0xC8
    Some('\u{00c3}'),
    Some('\u{00d5}'),
    Some('\u{0152}'),
    Some('\u{0153}'), // 0xCC
    Some('\u{2013}'),
    Some('\u{2014}'),
    Some('\u{201c}'),
    Some('\u{201d}'), // 0xD0
    Some('\u{2018}'),
    Some('\u{2019}'),
    Some('\u{00f7}'),
    Some('\u{25ca}'), // 0xD4
    Some('\u{00ff}'),
    Some('\u{0178}'),
    Some('\u{2044}'),
    Some('\u{20ac}'), // 0xD8
    Some('\u{2039}'),
    Some('\u{203a}'),
    Some('\u{fb01}'),
    Some('\u{fb02}'), // 0xDC
    Some('\u{2021}'),
    Some('\u{00b7}'),
    Some('\u{201a}'),
    Some('\u{201e}'), // 0xE0
    Some('\u{2030}'),
    Some('\u{00c2}'),
    Some('\u{00ca}'),
    Some('\u{00c1}'), // 0xE4
    Some('\u{00cb}'),
    Some('\u{00c8}'),
    Some('\u{00cd}'),
    Some('\u{00ce}'), // 0xE8
    Some('\u{00cf}'),
    Some('\u{00cc}'),
    Some('\u{00d3}'),
    Some('\u{00d4}'), // 0xEC
    Some('\u{f8ff}'),
    Some('\u{00d2}'),
    Some('\u{00da}'),
    Some('\u{00db}'), // 0xF0
    Some('\u{00d9}'),
    Some('\u{0131}'),
    Some('\u{02c6}'),
    Some('\u{02dc}'), // 0xF4
    Some('\u{00af}'),
    Some('\u{02d8}'),
    Some('\u{02d9}'),
    Some('\u{02da}'), // 0xF8
    Some('\u{00b8}'),
    Some('\u{02dd}'),
    Some('\u{02db}'),
    Some('\u{02c7}'), // 0xFC
];

/// The glyph names a `/Differences` array may use, sorted for binary search.
///
/// A straight copy of the Python original's `_GLYPHS` table: ASCII, Turkish and the
/// common Latin-1 glyph names. A name that is not here means the code has no
/// character, which drops it from the font's encoding (see [`glyph`]).
const GLYPHS: [(&str, char); 118] = [
    ("A", 'A'),
    ("Adieresis", '\u{00c4}'),
    ("B", 'B'),
    ("C", 'C'),
    ("Ccedilla", '\u{00c7}'),
    ("D", 'D'),
    ("E", 'E'),
    ("F", 'F'),
    ("G", 'G'),
    ("Gbreve", '\u{011e}'),
    ("H", 'H'),
    ("I", 'I'),
    ("Idotaccent", '\u{0130}'),
    ("J", 'J'),
    ("K", 'K'),
    ("L", 'L'),
    ("M", 'M'),
    ("N", 'N'),
    ("O", 'O'),
    ("Odieresis", '\u{00d6}'),
    ("P", 'P'),
    ("Q", 'Q'),
    ("R", 'R'),
    ("S", 'S'),
    ("Scedilla", '\u{015e}'),
    ("T", 'T'),
    ("U", 'U'),
    ("Udieresis", '\u{00dc}'),
    ("V", 'V'),
    ("W", 'W'),
    ("X", 'X'),
    ("Y", 'Y'),
    ("Z", 'Z'),
    ("a", 'a'),
    ("adieresis", '\u{00e4}'),
    ("ampersand", '&'),
    ("asterisk", '*'),
    ("at", '@'),
    ("b", 'b'),
    ("backslash", '\u{005c}'),
    ("bar", '|'),
    ("braceleft", '{'),
    ("braceright", '}'),
    ("bracketleft", '['),
    ("bracketright", ']'),
    ("bullet", '\u{2022}'),
    ("c", 'c'),
    ("ccedilla", '\u{00e7}'),
    ("colon", ':'),
    ("comma", ','),
    ("copyright", '\u{00a9}'),
    ("d", 'd'),
    ("degree", '\u{00b0}'),
    ("dollar", '$'),
    ("dotlessi", '\u{0131}'),
    ("e", 'e'),
    ("eacute", '\u{00e9}'),
    ("eight", '8'),
    ("emdash", '\u{2014}'),
    ("endash", '\u{2013}'),
    ("equal", '='),
    ("euro", '\u{20ac}'),
    ("exclam", '!'),
    ("f", 'f'),
    ("five", '5'),
    ("four", '4'),
    ("g", 'g'),
    ("gbreve", '\u{011f}'),
    ("germandbls", '\u{00df}'),
    ("greater", '>'),
    ("h", 'h'),
    ("hyphen", '-'),
    ("i", 'i'),
    ("j", 'j'),
    ("k", 'k'),
    ("l", 'l'),
    ("less", '<'),
    ("m", 'm'),
    ("n", 'n'),
    ("nine", '9'),
    ("numbersign", '#'),
    ("o", 'o'),
    ("odieresis", '\u{00f6}'),
    ("one", '1'),
    ("p", 'p'),
    ("parenleft", '('),
    ("parenright", ')'),
    ("percent", '%'),
    ("period", '.'),
    ("plus", '+'),
    ("q", 'q'),
    ("question", '?'),
    ("quotedbl", '"'),
    ("quotedblleft", '\u{201c}'),
    ("quotedblright", '\u{201d}'),
    ("quoteright", '\u{2019}'),
    ("quotesingle", '\u{0027}'),
    ("r", 'r'),
    ("registered", '\u{00ae}'),
    ("s", 's'),
    ("scedilla", '\u{015f}'),
    ("semicolon", ';'),
    ("seven", '7'),
    ("six", '6'),
    ("slash", '/'),
    ("space", ' '),
    ("t", 't'),
    ("three", '3'),
    ("two", '2'),
    ("u", 'u'),
    ("udieresis", '\u{00fc}'),
    ("underscore", '_'),
    ("v", 'v'),
    ("w", 'w'),
    ("x", 'x'),
    ("y", 'y'),
    ("z", 'z'),
    ("zero", '0'),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_the_same_in_every_encoding() {
        for code in 0x20..0x80 {
            let ch = Some(char::from(code));
            assert_eq!(BaseEncoding::WinAnsi.decode(code), ch);
            assert_eq!(BaseEncoding::MacRoman.decode(code), ch);
            assert_eq!(BaseEncoding::Standard.decode(code), ch);
        }
    }

    #[test]
    fn win_ansi_leaves_five_codes_undefined() {
        let undefined: Vec<u8> = (0x80..=0xFF)
            .filter(|&c| BaseEncoding::WinAnsi.decode(c).is_none())
            .collect();
        assert_eq!(undefined, [0x81, 0x8D, 0x8F, 0x90, 0x9D]);
    }

    #[test]
    fn the_high_tables_differ_where_they_should() {
        assert_eq!(BaseEncoding::WinAnsi.decode(0x80), Some('\u{20ac}')); // euro
        assert_eq!(BaseEncoding::MacRoman.decode(0x80), Some('\u{c4}')); // A dieresis
        assert_eq!(BaseEncoding::Standard.decode(0x80), Some('\u{80}')); // Latin-1: itself
        assert_eq!(BaseEncoding::MacRoman.decode(0xF5), Some('\u{131}')); // dotless i
    }

    #[test]
    fn mac_roman_defines_every_code() {
        assert!((0x80..=0xFF).all(|c| BaseEncoding::MacRoman.decode(c).is_some()));
    }

    #[test]
    fn an_unknown_encoding_name_means_win_ansi() {
        assert_eq!(BaseEncoding::from_name(None), BaseEncoding::WinAnsi);
        assert_eq!(
            BaseEncoding::from_name(Some("MacExpertEncoding")),
            BaseEncoding::WinAnsi
        );
        assert_eq!(
            BaseEncoding::from_name(Some("MacRomanEncoding")),
            BaseEncoding::MacRoman
        );
        assert_eq!(
            BaseEncoding::from_name(Some("MacRomanEncoding")).as_str(),
            "MacRomanEncoding"
        );
    }

    #[test]
    fn glyph_names_are_sorted_and_found() {
        assert!(GLYPHS.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(glyph("space"), Some(' '));
        assert_eq!(glyph("scedilla"), Some('\u{15f}'));
        assert_eq!(glyph("zero"), Some('0'));
        assert_eq!(glyph("A"), Some('A'));
        assert_eq!(glyph("Space"), None);
        assert_eq!(glyph(""), None);
    }
}
