# Python testlerinin Rust karşılıkları

Python kaynak ağacındaki gerçek konum `src/tests/`'tir (AVARE_ISLER.md'de önceki
`src/pdfedit/tests/` yolu yanlıştı). Satır sayıları Python test dosyalarından sayılmıştır.

| Python testi | Satır | Rust karşılığı / bağlı aşama |
|---|---:|---|
| `test_clipboard.py` | 216 | `crates/pdftouch-core/tests/clipboard.rs` |
| `test_image.py` | 186 | Henüz yok — B0/2 (görüntü çözme ve belge oluşturma); UI/yapıştırma kısımları B6/B7 |
| `test_insert.py` | 197 | `crates/pdftouch-core/tests/insert.rs`, `crates/pdftouch-core/tests/truetype.rs` |
| `test_lexer.py` | 51 | `crates/pdftouch-core/tests/lexer.rs`, `crates/pdftouch-core/tests/interpreter.rs` (tek noktalı yol) |
| `test_overlay.py` | 115 | Henüz yok — B0/4 (PDFium render, overlay ve yeniden yükleme) |
| `test_pages.py` | 192 | Kısmi — `crates/pdftouch-core/src/pagerange.rs` içindeki birim testleri saf aralık/enum davranışını kapsar; sayfa işlemleri ve belge bilgisi B0/3, render/iletişim kutusu B0/4/B6 |
| `test_printing.py` | 253 | Kısmi — `crates/pdftouch-print/tests/printing.rs` Qt'siz sayfa seçimi/yerleşim/kopya testlerini kapsar; yazıcı, iletişim kutusu ve sürücü testleri B6 |
| `test_shell_integration.py` | 117 | Henüz yok — B8 (Windows kabuk/kayıt defteri entegrasyonu) |
| `test_surgical.py` | 239 | Kısmi — `crates/pdftouch-core/tests/editor.rs`, `crates/pdftouch-core/tests/interpreter.rs`; PDFium sıra/render doğrulaması B0/4 |
| `test_text_edit.py` | 104 | `crates/pdftouch-core/tests/editor.rs` |
| `test_ui.py` | 1027 | **Rust karşılığı olmayacak** — şartname gereği PySide6 arayüz testi Rust UI testlerine taşınmaz |
