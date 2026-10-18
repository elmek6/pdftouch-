# Yapılacaklar — PDF Touch+ (Rust)

Bağlam ve kurallar: **.claude/CLAUDE.md**. Aşama şartnamesi: **RUST_GECIS.md**.
Biten işler `git log`'da ve testlerde. Python sürümü (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`)
çalışan yedek olarak duruyor ve **değiştirilmiyor**.

## Aşama durumu

| Aşama | Durum | Not |
|---|---|---|
| A0 iskelet | **bitti** | workspace, lint'ler, `Derle.bat`, lokal git |
| A1 `lexer` | **bitti** | 3863 vakada Python ile karşılaştırıldı, 1 belgelenmiş sapma |
| A2 PyO3 köprüsü | **iptal** | kullanıcı kararı 2026-10-15: Python projesine dokunulmuyor |
| A3 `interpreter` | **bitti** | 4069 vakada karşılaştırıldı, fark yok (1. ve 2. değişmez) |
| A3 `editor` | **bitti** | 1.100 senaryoda bayt birebir aynı; nesne modeli `PageModel` trait'inde |
| A4/1 `fonts` (kalanı) | **bitti** | 1.404 vakada karşılaştırıldı, 1 belgelenmiş sapma |
| A4/2 `objinfo` | **bitti** | 858 vakada karşılaştırıldı, fark yok |
| A4/3 `truetype` | **bitti** | 46 fontta karşılaştırıldı, fark yok |
| A4/4 `insert` | **bitti** | 1.560 eklemede bayt birebir aynı |
| A4/5 `clipboard` | **bitti** | 198 vakada karşılaştırıldı, fark yok — **A4 kapandı** |
| A5 ölçüm ve rapor | **bitti** | Sentetik derlemde Python/Rust hız ve satır sayısı ölçüldü; dağıtım boyutu B8'e bırakıldı |
| B0/1 nesne modeli | **bitti** | `pdftouch-pdf` crate'i: `Resources` + `PageModel`'in `lopdf` uygulaması, 22 test |
| B0/2a font gömme | **bitti** | `embed.rs`: Type0/CIDFont/tanımlayıcı sözlükleri + `find_embedded`; 13 test, `karsilastir_gomme.py` |
| B0/2b görüntü | **sonraya bırakıldı** | görüntü XObject'i (`image_xobject`) + `imagedoc.py`; çözücü kararı açık (aşağıda) |
| B0/3 belge katmanı | **bitti** | `pdftouch-doc`: `Document` (geri alma, sayfa işlemleri, sürüm/`epoch`, kaydetme) + `pdftouch-pdf/pages.rs`; 32 test, `karsilastir_belge.py` |
| B0/4 PDFium | bekliyor | render, nesne sınırları, `_single_page` kaplamaları, `vendor/pdfium.dll` |
| B1–B8 arayüz | bekliyor | `egui` kabuk, sayfa görünümü, paneller, yazdırma, pano, paketleme |
| Avare AV-1…AV-6 | **bitti** | `pdftouch-print` (B6 yerleşimi), `pdftouch-settings` (B5 adları), `pagerange.rs`, doğrulama turu, `assets/icons/` iskeleti, test envanteri |

Ön koşul olarak sırası dışında taşınanlar: `matrix`, `kinds` (yorumlayıcı bunlara
bağlıydı) ve `fonts`'un veri kısmı (`FontInfo` sorguları; kurulum kısmı A4/1'de geldi).

## `PageModel`: nesne modeli bağlandı (B0/1)

`editor.rs` ve `interpreter.rs`'in trait sınırında bekleyen **her kalemi**
`crates/pdftouch-pdf/src/page.rs`'te gerçek uygulamasına kavuştu: kurucu (`/Contents`
akışlarını `
` ile birleştirir, miras alınan `/Resources`'ı `/Parent` zincirini
izleyerek bulur), `add_resource`, `resource`, `add_clip_resource`, `alpha_state`,
`set_page_box`, `write_content`, `xobject_dict`, `ext_gstate`, `font`.

**B0/1'de bilinçli olarak yapılmayanlar** (sırası geldi, aşağıdaki maddelerde):

- ~~**Font gömme.**~~ **bitti** (B0/2a): `embed.rs` sözlükleri yazıyor, `find_embedded`
  sayfaları gezip çekirdeğin `Type0Embedding::matches` kuralını soruyor,
  `PdfFile::embed_font` ikisini birleştirip `insert::add_text`'in tutamacını veriyor.
- **Görüntü dosyasını çözüp XObject kurmak** ve `imagedoc.py`. → **B0/2b**, bilinçli
  olarak sonraya bırakıldı (kullanıcı kararı 2026-10-18: her şey tek seferde geçmek
  zorunda değil). **Açık karar:** `image` crate'i mi alınacak, yoksa JPEG olduğu gibi
  gömülüp yalnızca PNG mi kendimiz çözeceğiz? Ayrıntı: `docs/DURUM.md`.
- ~~**Sayfa işlemleri**, geri alma yığınları, `page_version`/`epoch`, belge bilgisi,
  sayfa çıkarma.~~ **bitti** (B0/3): `pdftouch-pdf/src/pages.rs` + `pdftouch-doc`.
  Render `Viewer` trait'inin arkasında bekliyor.
- **PDFium**: render, nesne sınırları, `editable()` (1. değişmez: nesne sırası),
  `_single_page` kaplamaları ve `MAX_OVERLAYS`. → **B0/4**
- Panonun Windows tarafı (`to_bytes`/`from_bytes`, düz metin ve tek görüntü biçimleri)
  → **B7**.

## Çekirdekte henüz karşılığı olmayanlar

- `imagedoc.py` ve görüntü XObject'i (B0/2b, sonraya bırakıldı).
- `document.py`'nin PDFium yarısı: render, nesne sınırları, `editable()`, kaplamalar
  (B0/4). Qt'siz yarısı bitti (`pdftouch-doc`), saf parçaları `pagerange.rs`'te.
- Arayüzün tamamı (`ui/`, ~5.600 satır). Yazdırmanın yerleşim yarısı ve ayar
  anahtarları avare işlerde geldi, kalanı B5/B6.

## Avare işlerden kalan uçlar

AV-1…AV-6 bitti (`ff3fcea`); taşınan kod aşamasına bağlanırken tamamlanacak kalanlar:

- **B6:** `print_document()`'ın Qt/Windows yarısı — `pdftouch-print` yalnızca yerleşim
  aritmetiğini tutuyor, çizim ve yazıcı sürücüsü B6'da `windows` crate'i ile gelir.
- **B5:** ayarların depolaması (kayıt defteri / `%LOCALAPPDATA%`) ve `QSettings`
  devralması — `pdftouch-settings` yalnızca anahtar adlarını ve tipleri tutuyor.
- **Sapma (küçük):** `parse_page_range` Python'un `int()`'i gibi **unicode rakam**
  kabul etmiyor (`'١٢'`). Python'da çalışır, Rust'ta "Invalid page range" olur.
  Arayüzden gelmesi beklenmez, düzeltilmesi B2'ye bırakıldı.

## Paralel çalışan agent'lara iş verilirse (kurallar)

1. Önce `.claude/CLAUDE.md` + `docs/DURUM.md` okunur. Türkçe konuşulur, commit Türkçe.
2. **Push yok.** İş bitince `Derle.bat`'ın yaptığı elle doğrulanır: `cargo fmt --check`,
   `cargo clippy --all-targets -- -D warnings`, `cargo test`.
3. Proje klasörü dışına erişilmez; tek istisna Python sürümünü **okumak**. Dışarıdan
   font/PDF/ikon indirme yasak, örnek gerekiyorsa kodla üretilir.
4. 6. değişmez geçerli: string anahtar yok.
5. Bir iş alınmadan önce bu dosyadaki satırı `alındı (<kısa ad>)` yapıp commit'lenir,
   böylece iki agent aynı işe girmez.
6. Ana oturumun elindeki dosyalara (o an yazılan aşamanın crate'i) girilmez;
   `Cargo.toml`'da yalnızca `members` satırı değiştirilir.

## Tekrarlanmayanlar

Bu dosya yalnızca **açık kalemleri** tutar. Tekrar etmemek için:

- Python ↔ Rust **bilinen sapmaları**, A5'ten sonra düzeltilecekler, Python testlerinin
  Rust karşılıkları ve kalan iş oranı: `docs/DURUM.md`.
- Python sürümünden devralınan **bilinen sınırlar**: `.claude/CLAUDE.md`.
- Biten işler: `git log` ve testler.
