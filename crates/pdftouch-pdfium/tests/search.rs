//! How a search query is read: plain or a regular expression, letter case, whole words.
//! The rules are the Python original's `core/search.py > compile_pattern`.

use pdftouch_pdfium::{FindOptions, FindPattern};

fn found(query: &str, options: FindOptions, text: &str) -> Vec<String> {
    FindPattern::new(query, options)
        .unwrap()
        .matches(text, 100)
        .into_iter()
        .map(|range| text[range].to_owned())
        .collect()
}

const PLAIN: FindOptions = FindOptions {
    regex: false,
    match_case: false,
    whole_word: false,
};

#[test]
fn a_plain_query_ignores_letter_case_and_is_not_a_pattern() {
    assert_eq!(found("cat", PLAIN, "Cat cAT dog"), ["Cat", "cAT"]);
    assert_eq!(found("a.c", PLAIN, "abc a.c"), ["a.c"], "the dot is a dot");
    assert_eq!(
        found("(x", PLAIN, "f(x)"),
        ["(x"],
        "no regular expression error"
    );
}

#[test]
fn match_case_keeps_upper_and_lower_case_apart() {
    let cased = FindOptions {
        match_case: true,
        ..PLAIN
    };
    assert_eq!(found("Cat", cased, "Cat cat CAT"), ["Cat"]);
    let regex = FindOptions {
        regex: true,
        ..cased
    };
    assert_eq!(found("[A-Z]at", regex, "Cat cat Bat"), ["Cat", "Bat"]);
}

#[test]
fn whole_words_pass_over_matches_inside_a_word() {
    let word = FindOptions {
        whole_word: true,
        ..PLAIN
    };
    assert_eq!(
        found("cat", word, "cat concat cats cat_ (cat) cat"),
        ["cat", "cat", "cat"]
    );
    assert_eq!(found("ça", word, "ça çam"), ["ça"], "letters beyond ASCII");
    assert_eq!(found("7", word, "7 17 7a 7"), ["7", "7"]);
    // a rejected match does not hide one that starts a character later
    let regex = FindOptions {
        regex: true,
        ..word
    };
    assert_eq!(found("a+b", regex, "xaab ab"), ["ab"]);
    assert_eq!(found("ab|b", regex, "ab"), ["ab"]);
    // a query that starts or ends with a non-word character
    assert_eq!(found("-x", word, "a-x -x"), ["-x"]);
}

#[test]
fn empty_matches_and_bad_patterns() {
    let regex = FindOptions {
        regex: true,
        ..PLAIN
    };
    assert!(found("x*", regex, "abc").is_empty(), "only empty matches");
    assert_eq!(found("x*", regex, "axxb"), ["xx"]);
    assert!(FindPattern::new("(unclosed", regex).is_err());
    let pattern = FindPattern::new("a", PLAIN).unwrap();
    assert_eq!(pattern.matches("aaaa", 2).len(), 2, "the limit holds");
    assert!(pattern.matches("", 10).is_empty());
}

#[test]
fn whole_words_try_the_other_alternatives_like_python() {
    let word = FindOptions {
        regex: true,
        whole_word: true,
        ..PLAIN
    };
    // Python's look-ahead fails on `a` and takes `ab`
    assert_eq!(found("a|ab", word, "a ab abc ab-a"), ["a", "ab", "ab", "a"]);
    assert_eq!(
        found("cat", word, "cat,cat"),
        ["cat", "cat"],
        "one separator, two words"
    );
}

#[test]
fn turkish_i_is_one_letter_when_case_is_ignored() {
    // Python's `re` takes i, I, İ and ı for one another
    let text = "Istanbul istanbul İstanbul ıstanbul";
    assert_eq!(found("istanbul", PLAIN, text).len(), 4);
    assert_eq!(found("ı", PLAIN, "IiİıX").len(), 4);
    let regex = FindOptions {
        regex: true,
        ..PLAIN
    };
    assert_eq!(found("[A-Z]+", regex, "İSTANBUL").len(), 1);
    assert_eq!(found("[a-h]", regex, "İı").len(), 0, "a range without i");
    assert_eq!(
        found(r"\p{Latin}", regex, "x").len(),
        1,
        "escapes untouched"
    );
    assert_eq!(found(r"(?i:x)", regex, "X").len(), 1, "flags untouched");
    let cased = FindOptions {
        match_case: true,
        ..PLAIN
    };
    assert_eq!(found("i", cased, "IiİıX"), ["i"]);
}
