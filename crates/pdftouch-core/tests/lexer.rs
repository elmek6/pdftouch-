//! Tokenizer edge cases found in real-world files (synthetic streams, no sample needed).
//!
//! Ported from the Python `tests/test_lexer.py`. The single-point-path case in that file
//! belongs to the interpreter and arrives with it.

use pdftouch_core::lexer::{
    ContentError, Dict, InlineImage, Instruction, Name, Object, PdfString, fmt_num, op, serialize,
    tokenize,
};

fn ops(data: &[u8]) -> Vec<String> {
    tokenize(data)
        .expect("stream must tokenize")
        .into_iter()
        .map(|i| i.op)
        .collect()
}

fn one(data: &[u8]) -> Instruction {
    let mut instructions = tokenize(data).expect("stream must tokenize");
    assert_eq!(
        instructions.len(),
        1,
        "expected a single instruction: {instructions:?}"
    );
    instructions.remove(0)
}

fn operands(data: &[u8]) -> Vec<Object> {
    one(data).operands
}

fn inline(instruction: &Instruction) -> &InlineImage {
    instruction.inline.as_ref().expect("BI must carry an image")
}

// ------------------------------------------------------------------ inline images

#[test]
fn inline_image_mask_without_space_before_ei() {
    // 10x2 image mask: 2 bytes per row, 4 bytes of data; last data byte runs into EI
    let data = b"q BI /W 10 /H 2 /IM true /Decode [1 0] ID \xfc\x00\x7e\x7eEI Q";
    let instructions = tokenize(data).unwrap();
    assert_eq!(ops(data), ["q", "BI", "Q"]);
    assert_eq!(inline(&instructions[1]).data, b"\xfc\x00\x7e\x7e");
    let end = instructions[1].end;
    assert_eq!(&data[end - 2..end], b"EI");
}

#[test]
fn inline_image_data_containing_ei_bytes() {
    // unfiltered RGB 1x2: the pixel bytes spell " EI " but the size says where data ends
    let pixels = b" EI \x00\x00";
    let mut data = b"BI /W 1 /H 2 /BPC 8 /CS /RGB ID ".to_vec();
    data.extend_from_slice(pixels);
    data.extend_from_slice(b"\nEI 0 g");
    let instructions = tokenize(&data).unwrap();
    assert_eq!(ops(&data), ["BI", "g"]);
    assert_eq!(inline(&instructions[0]).data, pixels);
}

#[test]
fn inline_image_filtered_uses_scan() {
    let data = b"BI /W 4 /H 4 /BPC 8 /CS /G /F /AHx ID 00ff00ff>\nEI Q";
    assert_eq!(ops(data), ["BI", "Q"]);
    assert_eq!(inline(&tokenize(data).unwrap()[0]).data, b"00ff00ff>");
}

#[test]
fn inline_image_filtered_without_space_before_ei() {
    let data = b"BI /W 4 /H 4 /BPC 8 /CS /G /F /AHx ID 00ff00ff>EI Q";
    assert_eq!(ops(data), ["BI", "Q"]);
    assert_eq!(inline(&tokenize(data).unwrap()[0]).data, b"00ff00ff>");
}

#[test]
fn inline_image_without_ei_is_an_error() {
    let data = b"BI /W 1 /H 1 /BPC 8 /CS /G /F /Fl ID xyz";
    assert_eq!(tokenize(data), Err(ContentError::InlineImageWithoutEi));
}

#[test]
fn inline_image_params_are_kept_in_order() {
    let data = b"BI /W 10 /H 2 /IM true /Decode [1 0] ID \xfc\x00\x7e\x7eEI";
    let instructions = tokenize(data).unwrap();
    let keys: Vec<&str> = inline(&instructions[0])
        .params
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(keys, ["W", "H", "IM", "Decode"]);
    assert_eq!(
        inline(&instructions[0]).params.get("Decode"),
        Some(&Object::Array(vec![Object::Int(1), Object::Int(0)]))
    );
    // BI carries no operands even when numbers precede it
    assert!(instructions[0].operands.is_empty());
}

#[test]
fn inline_image_at_the_very_end_of_the_stream() {
    let data = b"BI /W 10 /H 2 /IM true ID \xfc\x00\x7e\x7e EI";
    let instructions = tokenize(data).unwrap();
    assert_eq!(inline(&instructions[0]).data, b"\xfc\x00\x7e\x7e");
    assert_eq!(instructions[0].end, data.len());
}

// ------------------------------------------------------------------ byte ranges

#[test]
fn byte_range_starts_at_the_first_operand() {
    let instruction = one(b"10 20 Td");
    assert_eq!((instruction.start, instruction.end), (0, 8));
    assert_eq!(instruction.op, "Td");
}

#[test]
fn byte_range_starts_at_the_operator_when_there_are_no_operands() {
    let data = b"  q  ";
    let instruction = one(data);
    assert_eq!((instruction.start, instruction.end), (2, 3));
    assert_eq!(&data[instruction.start..instruction.end], b"q");
}

#[test]
fn byte_ranges_cover_every_instruction_exactly() {
    let data = b"q 1 0 0 1 10 20 cm /F1 12 Tf (hi) Tj Q";
    let instructions = tokenize(data).unwrap();
    assert_eq!(ops(data), ["q", "cm", "Tf", "Tj", "Q"]);
    for instruction in &instructions {
        let slice = &data[instruction.start..instruction.end];
        assert!(
            slice.ends_with(instruction.op.as_bytes()),
            "{:?} must end with its operator",
            String::from_utf8_lossy(slice)
        );
    }
    // the ranges are ordered and never overlap
    for pair in instructions.windows(2) {
        assert!(pair[0].end <= pair[1].start);
    }
}

#[test]
fn comments_are_skipped_but_still_delimit_instructions() {
    let data = b"q % a comment with ( and / in it\nQ";
    assert_eq!(ops(data), ["q", "Q"]);
    let instructions = tokenize(data).unwrap();
    assert_eq!(instructions[1].start, data.len() - 1);
}

// ------------------------------------------------------------------ objects

#[test]
fn numbers_keep_integer_and_real_apart() {
    assert_eq!(
        operands(b"1 -2 +3 4.5 -.5 6. 0 S"),
        [
            Object::Int(1),
            Object::Int(-2),
            Object::Int(3),
            Object::Real(4.5),
            Object::Real(-0.5),
            Object::Real(6.0),
            Object::Int(0),
        ]
    );
}

#[test]
fn keywords_become_values_not_operators() {
    assert_eq!(
        operands(b"true false null S"),
        [Object::Bool(true), Object::Bool(false), Object::Null]
    );
}

#[test]
fn names_resolve_hash_escapes() {
    assert_eq!(operands(b"/F1 gs"), [Object::Name(Name::new("F1"))]);
    assert_eq!(operands(b"/A#20B gs"), [Object::Name(Name::new("A B"))]);
    // an incomplete escape stays literal, exactly as the Python regex leaves it
    assert_eq!(operands(b"/A#2 gs"), [Object::Name(Name::new("A#2"))]);
    // a name ends at a delimiter without needing whitespace
    assert_eq!(
        operands(b"/F1[1]gs"),
        [
            Object::Name(Name::new("F1")),
            Object::Array(vec![Object::Int(1)])
        ]
    );
}

#[test]
fn literal_strings_handle_escapes_and_nesting() {
    assert_eq!(
        operands(br"(a\(b\)c) Tj"),
        [Object::Str(PdfString::literal(b"a(b)c".to_vec()))]
    );
    assert_eq!(
        operands(b"(a(b)c) Tj"),
        [Object::Str(PdfString::literal(b"a(b)c".to_vec()))]
    );
    assert_eq!(
        operands(br"(\n\r\t\b\f\\) Tj"),
        [Object::Str(PdfString::literal(
            b"\n\r\t\x08\x0c\\".to_vec()
        ))]
    );
    // octal escapes, including a short one and one that wraps past a byte
    assert_eq!(
        operands(br"(\101\7\400) Tj"),
        [Object::Str(PdfString::literal(b"A\x07\x00".to_vec()))]
    );
    // an unknown escape drops the backslash
    assert_eq!(
        operands(br"(\q) Tj"),
        [Object::Str(PdfString::literal(b"q".to_vec()))]
    );
}

#[test]
fn a_backslash_before_a_line_break_continues_the_string() {
    assert_eq!(
        operands(b"(a\\\r\nb) Tj"),
        [Object::Str(PdfString::literal(b"ab".to_vec()))]
    );
    assert_eq!(
        operands(b"(a\\\nb) Tj"),
        [Object::Str(PdfString::literal(b"ab".to_vec()))]
    );
    // a bare line break is kept
    assert_eq!(
        operands(b"(a\nb) Tj"),
        [Object::Str(PdfString::literal(b"a\nb".to_vec()))]
    );
}

#[test]
fn an_unterminated_string_is_an_error() {
    assert_eq!(tokenize(b"(abc Tj"), Err(ContentError::UnterminatedString));
    assert_eq!(tokenize(br"(abc\"), Err(ContentError::UnterminatedString));
}

#[test]
fn hex_strings_ignore_junk_and_pad_an_odd_digit() {
    assert_eq!(
        operands(b"<48656C6C6F> Tj"),
        [Object::Str(PdfString::hex(b"Hello".to_vec()))]
    );
    assert_eq!(
        operands(b"<48 65\n6C> Tj"),
        [Object::Str(PdfString::hex(b"Hel".to_vec()))]
    );
    assert_eq!(
        operands(b"<4> Tj"),
        [Object::Str(PdfString::hex(b"\x40".to_vec()))]
    );
    assert_eq!(
        tokenize(b"<48 Tj"),
        Err(ContentError::UnterminatedHexString)
    );
}

#[test]
fn dictionaries_and_arrays_nest() {
    assert_eq!(
        operands(b"<< /A [1 (two) /Three] /B << /C null >> >> BDC"),
        [Object::Dict(Dict::from([
            (
                "A",
                Object::Array(vec![
                    Object::Int(1),
                    Object::Str(PdfString::literal(b"two".to_vec())),
                    Object::Name(Name::new("Three")),
                ])
            ),
            ("B", Object::Dict(Dict::from([("C", Object::Null)]))),
        ]))]
    );
}

#[test]
fn a_duplicate_dictionary_key_keeps_its_place_and_takes_the_last_value() {
    let operands = operands(b"<< /A 1 /B 2 /A 3 >> BDC");
    let Object::Dict(dict) = &operands[0] else {
        panic!("expected a dictionary")
    };
    assert_eq!(
        dict.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
        ["A", "B"]
    );
    assert_eq!(dict.get("A"), Some(&Object::Int(3)));
}

#[test]
fn an_operator_inside_an_array_is_an_error() {
    assert_eq!(
        tokenize(b"[1 Tj] TJ"),
        Err(ContentError::OperatorInArray("Tj".to_owned()))
    );
    assert_eq!(tokenize(b"[1 2"), Err(ContentError::UnterminatedArray));
}

#[test]
fn a_stray_closing_delimiter_is_an_error() {
    assert_eq!(
        tokenize(b"q ) Q"),
        Err(ContentError::UnexpectedByte { byte: b')', at: 2 })
    );
}

#[test]
fn trailing_operands_without_an_operator_are_dropped() {
    // the Python tokenizer only emits an instruction when an operator closes it
    assert_eq!(ops(b"q 1 0 0 1 10 20"), ["q"]);
}

// ------------------------------------------------------------------ serialization

#[test]
fn numbers_serialize_without_trailing_zeros() {
    assert_eq!(fmt_num(0.0), b"0");
    assert_eq!(fmt_num(-0.0000001), b"0");
    assert_eq!(fmt_num(1.5), b"1.5");
    assert_eq!(fmt_num(10.0), b"10");
    assert_eq!(fmt_num(100.0), b"100");
    assert_eq!(fmt_num(-2.25), b"-2.25");
    assert_eq!(fmt_num(1.0 / 3.0), b"0.333333");
}

#[test]
fn integers_never_grow_a_decimal_point() {
    assert_eq!(serialize(&Object::Int(1)), b"1");
    assert_eq!(serialize(&Object::Real(1.0)), b"1");
    assert_eq!(serialize(&Object::Bool(true)), b"true");
    assert_eq!(serialize(&Object::Null), b"null");
}

#[test]
fn strings_and_names_round_trip() {
    assert_eq!(serialize(&Object::Name(Name::new("F1"))), b"/F1");
    assert_eq!(
        serialize(&Object::Str(PdfString::literal(b"a(b)\\c\r\n".to_vec()))),
        br"(a\(b\)\\c\r\n)"
    );
    assert_eq!(
        serialize(&Object::Str(PdfString::hex(b"Hi".to_vec()))),
        b"<4869>"
    );
    let text = b"(a\\(b\\)c) Tj";
    assert_eq!(serialize(&operands(text)[0]), b"(a\\(b\\)c)");
}

#[test]
fn an_instruction_is_built_from_its_operands() {
    assert_eq!(
        op("Tf", &[Object::Name(Name::new("F1")), Object::Int(12)]),
        b"/F1 12 Tf"
    );
    assert_eq!(op("Q", &[]), b"Q");
    assert_eq!(
        op("Tj", &[Object::Str(PdfString::literal(b"hi".to_vec()))]),
        b"(hi) Tj"
    );
}

#[test]
fn rebuilt_instructions_tokenize_back_to_the_same_operands() {
    let data = b"q 1 0 0 1 10.5 -20 cm /F1 12 Tf [(a) 1 (b)] TJ << /A 1 >> BDC Q";
    for instruction in tokenize(data).unwrap() {
        if instruction.inline.is_some() {
            continue;
        }
        let rebuilt = op(&instruction.op, &instruction.operands);
        let again = tokenize(&rebuilt).unwrap();
        assert_eq!(again.len(), 1, "{:?}", String::from_utf8_lossy(&rebuilt));
        assert_eq!(again[0].op, instruction.op);
        assert_eq!(again[0].operands, instruction.operands);
    }
}

// ------------------------------------------------------------------ documented divergences

#[test]
fn an_integer_beyond_i64_becomes_a_real() {
    // The Python original keeps the exact value because its integers are unbounded; here
    // the value falls back to a real and loses precision when written back. PDF integers
    // are 32-bit, so a stream like this is already invalid. Checked against Python with
    // the dump_tokens example; this is the only difference found over 3863 cases.
    let operands = operands(b"99999999999999999999999999 S");
    assert_eq!(operands, [Object::Real(1e26)]);
    assert_eq!(serialize(&operands[0]), b"100000000000000004764729344");
}

#[test]
fn a_keyword_that_lost_its_slash_is_read_as_a_name() {
    // `/CS RGB` instead of `/CS /RGB`: Python stores the bare word as a plain string, which
    // its serializer then cannot write at all (TypeError). Reading it as a name keeps the
    // inline image size calculation working and makes the dictionary writable again.
    let operands = operands(b"<< /CS RGB >> BDC");
    assert_eq!(
        operands,
        [Object::Dict(Dict::from([(
            "CS",
            Object::Name(Name::new("RGB"))
        )]))]
    );
    assert_eq!(serialize(&operands[0]), b"<</CS /RGB>>");
}

#[test]
fn arrays_and_dictionaries_nested_without_end_are_refused_not_recursed_into() {
    // 20 000 open brackets once overflowed the stack; now they are an error.
    for opener in [&b"["[..], b"<<"] {
        let data = opener.repeat(20_000);
        assert!(pdftouch_core::lexer::tokenize(&data).is_err());
    }
    let mut ok = b"[".repeat(10);
    ok.extend_from_slice(&b"]".repeat(10));
    assert!(pdftouch_core::lexer::tokenize(&ok).is_ok());
}
