"""Dogrulama betigi (arama): Python search.py > compile_pattern ile Rust FindPattern ayni mi?

Her vaka bir sorgu, uc secenek (Regular expression / Match case / Whole words) ve bir
metin. Python tarafi `compile_pattern(...).finditer` ile bos olmayan eslesmeleri (search_page
gibi) karakter araligi olarak basar; Rust tarafi
`cargo run -p pdftouch-pdfium --example dump_arama` ayni satirlari basmali. Metinler
sentetiktir (sabit liste + tohumlu rastgele), disaridan dosya okunmaz; ciktida yalnizca
araliklar var.

Bilinen sapmalar BILINEN_SAPMALAR'da adiyla durur (docs/DURUM.md > Bilinen sapmalar):
Python `re` ile Rust `regex` sozdizimi her yerde ayni degil (geri basvuru, look-around
Rust'ta yok; Rust'ta hata, Python'da eslesme).
"""
import random
import subprocess
import sys
from pathlib import Path

PY_SRC = Path(r"C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src")
RUST = Path(r"C:\DEPO-1\FIXED\pl\Rust\PDF Touch+")
sys.path.insert(0, str(PY_SRC))

from pdfedit.core.search import SearchError, SearchOptions, compile_pattern  # noqa: E402

TEXTS = [
    "Page 1 alpha beta",
    "alpha alphabet ALPHA Alpha_1 alpha.",
    "Istanbul ISTANBUL istanbul İstanbul ıstanbul",
    "Straße STRASSE strasse ß ẞ",
    "the cat concatenates cats; Cat\r\nCAT\tcat",
    "a ab abc a_b a-b ab-a",
    "x1 x12 12x 1.5 1,5 -1 +1",
    "ÇAĞRI çağrı Çağrı ŞEKER şeker Ğğ Üü Öö",
    "",
    "   ",
    "aaa aaaa a",
    "price: $5 (five) [x] {y} a.b a*b a+b",
    "αβγ ΑΒΓ σς Σ",
    "日本語 テキスト 日本",
]

QUERIES = [
    "alpha", "ALPHA", "a", "ab", "cat", "istanbul", "İstanbul", "ı", "i", "I",
    "strasse", "ß", "çağrı", "ŞEKER", "1", "x1", "a.b", "a*b", "$5", "(five)",
    "σ", "Σ", "日本", " ", "a b",
    # regular expressions
    r"\d+", r"\w+", r"a|ab", r"ab|a", r"a*", r"x*", r"cat(s)?", r"[A-Z]+", r"\bcat\b",
    r"\s+", r".", r"^a", r"a$", r"(?i)ALPHA", r"[", r"a{2}", r"a{2,}", r"\.",
    r"(\w)\1", r"(?<=a)b", r"a(?=b)", r"[^\W\d]+", r"-?\d+(\.\d+)?", r"ç|Ç",
]

# a case: (regex, match case, whole words); Python accepts look-around and back
# references, Rust does not: an error on one side only, known
BILINEN_SAPMALAR = {
    r"(\w)\1": "geri basvuru Rust regex'te yok (Rust: ERROR)",
    r"(?<=a)b": "look-behind Rust regex'te yok (Rust: ERROR)",
    r"a(?=b)": "look-ahead Rust regex'te yok (Rust: ERROR)",
    r"(?i)ALPHA": "Whole words deseni sarinca (?i) ortada kalir; Python 3.11+ hata verir, Rust arar",
}


def cases():
    rnd = random.Random(20261025)
    out = []
    for query in QUERIES:
        for text in TEXTS:
            for flags in range(8):
                out.append((bool(flags & 1), bool(flags & 2), bool(flags & 4), query, text))
    alphabet = "aAbB_ 1.-çÇıİiI"
    for _ in range(3000):
        text = "".join(rnd.choice(alphabet) for _ in range(rnd.randint(0, 16)))
        query = "".join(rnd.choice(alphabet) for _ in range(rnd.randint(1, 3)))
        flags = rnd.randrange(8)
        out.append((False, bool(flags & 2), bool(flags & 4), query, text))
    return out


def dump_python(regex, case, whole, query, text):
    try:
        pattern = compile_pattern(query, SearchOptions(regex=regex, match_case=case, whole_word=whole))
    except SearchError:
        return "ERROR"
    return " ".join("%d-%d" % m.span() for m in pattern.finditer(text) if m.end() > m.start())


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else ".")
    folder.mkdir(parents=True, exist_ok=True)
    all_cases = cases()
    lines = []
    for regex, case, whole, query, text in all_cases:
        flags = "".join("1" if f else "0" for f in (regex, case, whole))
        lines.append("%s\t%s\t%s" % (flags, query.encode("utf-8").hex(), text.encode("utf-8").hex()))
    (folder / "cases.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")

    rust = subprocess.run(
        ["cargo", "run", "-q", "--release", "-p", "pdftouch-pdfium", "--example", "dump_arama", "--", str(folder)],
        cwd=RUST, capture_output=True, text=True, encoding="utf-8",
    )
    if rust.returncode != 0:
        print(rust.stderr)
        sys.exit(1)
    rust_lines = rust.stdout.splitlines()

    known = 0
    differ = 0
    for number, (regex, case, whole, query, text) in enumerate(all_cases):
        py = "%d: %s" % (number, dump_python(regex, case, whole, query, text))
        rs = rust_lines[number] if number < len(rust_lines) else "<yok>"
        if py == rs:
            continue
        if regex and query in BILINEN_SAPMALAR:
            known += 1
            continue
        differ += 1
        if differ <= 40:
            print("FARK regex=%d case=%d whole=%d sorgu=%s metin=%s" % (regex, case, whole, ascii(query), ascii(text)))
            print("  python:", py)
            print("  rust:  ", rs)
    print("%d vaka" % len(all_cases))
    if known:
        print("bilinen sapma (docs/DURUM.md): %d satir" % known)
    if differ:
        print("%d GERCEK FARK" % differ)
        sys.exit(1)
    print("GERCEK FARK YOK" if known else "FARK YOK")


if __name__ == "__main__":
    main()
