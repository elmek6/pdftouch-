# Avare işler — paralel agent'lara verilebilecek, birbirinden bağımsız küçük işler

Bu dosya **ana oturumun yolunu kesmeyen** işleri tutar. Her iş tek başına anlaşılır, tek başına
doğrulanır ve tek bir commit'le kapanır. Arayüzün kendisi (egui ve Slint kabuğu) buraya girmez.
2026-10-25'te temizlendi: biten işler (AV-1…AV-8, AV-12 → B5'in `store.rs`'i, AV-18) silindi,
anlatıları `git log`'da. Bir iş bitince satırı buradan silinir, `DURUM.md`'ye tek satır yazılır.

## Kurallar (zorunlu)

1. Önce `AGENTS.md` → `docs/DURUM.md` oku; doğrulama betikleri için `tools/README.md`.
2. Türkçe konuş, commit mesajı Türkçe; arayüz metni basit İngilizce.
3. **İşi üstlendiğini önce commit et:** `Durum: boş` → `Durum: alındı (<kısa ad>)`. Bitince
   `Durum: bitti (<commit>)`. İki agent aynı işe girmez.
4. **Yalnızca işin "Dokunulacak dosyalar" listesine dokun.** Başkası gerekiyorsa işi bırak, nedenini
   "Takıldı"ya yaz. Yeni crate açarsan katmanını `AGENTS.md` tablosuna ve
   `crates/pdftouch-app/tests/layers.rs`'e de yaz.
5. Proje klasörü dışına çıkma; tek istisna Python sürümünü **okumak**
   (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`). İnternetten indirme yok; örnek dosya **kodla üretilir**.
6. Kişisel veri (`tests/data/DHL01.pdf`, `ss/`) basılmaz, kopyalanmaz; metin hash ile karşılaştırılır.
7. String anahtar yok (6. değişmez): sabit küme → `enum`, çok değer → `struct`.
8. Bitirmeden önce `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
   temiz. Uzun komutlara `timeout 90`.
9. Yerel commit, push yok. Kalıp: `AV-<n>: <tek satır>` + gövde + doğrulama satırı.
10. Testsiz iş bitmiş sayılmaz; yeni betik `FARK YOK` (ya da bilinen sapma + `GERCEK FARK YOK`) basar
    ve `tools/README.md`'ye bir paragraf + çalıştırma satırı + beklenen çıktı eklenir.
11. Takılırsan uydurma: işi `Durum: boş`a çevir, "Takıldı"ya iki satır yaz.

**Yapma:** `Derle.bat`, `Cargo.lock`, `.gitignore`, `.claude/` değiştirmek; köke dosya koymak;
Python projesine yazmak; yeni bağımlılık eklemek (kullanıcı kararı); `vendor/pdfium.dll`'i depoya
koymak (PDFium'lu testler DLL yokken atlanıp geçmeli); crate'lerin `src/` dosyalarını değiştirmek
(örnek dökümcü `examples/` eklemek serbest); birden çok işi tek commit'e karıştırmak.

Dökümcü biçimi: var olanları izle (`crates/pdftouch-core/examples/dump_truetype.rs`): float **ham
bit**, metin hex. Python tarafında Qt'ye bağlı bir şey gerekiyorsa `QApplication` açılmaz; o vaka
derleme konmaz ve nedeni betiğin başındaki "sözleşmeler"e yazılır. **Elle kopyalanmış beklenen değer
karşılaştırma sayılmaz.**

## İşler

### AV-9 — `tools/karsilastir_yazdirma.py` · orta · Durum: boş

`pdftouch-print`'in yerleşim aritmetiği Python'la yalnızca elle karşılaştırıldı. Python karşılığı
`src/pdfedit/ui/printing.py`'nin Qt'siz kısmı. Karşılaştır: `select_pages` (aralık kipi, alt küme,
geçerli sayfa), `grid`, `place`, `layout`, `with_copies`, `render_scale`, `fmt_mm`; vakalar sayfa
sayısı × kip × ölçek × n-up × kenar boşluğu çarpımı.
**Dokunulacak:** `tools/karsilastir_yazdirma.py`, `crates/pdftouch-print/examples/dump_yazdirma.rs`,
`tools/README.md`, `docs/avare.md`.

### AV-10 — `tools/karsilastir_ayarlar.py` · kolay · Durum: boş

`pdftouch-settings`'in saklanan adları Python'dakilerle birebir mi? Python: `src/pdfedit/ui/settings.py`
ve anahtarların kullanıldığı yerler; adlar **Python kaynağından okunarak** alınır. Karşılaştır: her
`Setting`/`PrintSetting` için saklanan ad, `from_stored_name` (harf büyüklüğü duyarsız), varsayılanlar.
`Theme` ve `Window` Python'da yok (bilinen fark).
**Dokunulacak:** `tools/karsilastir_ayarlar.py`, `crates/pdftouch-settings/examples/dump_ayarlar.rs`,
`tools/README.md`, `docs/avare.md`.

### AV-11 — doğrulama turu ve `tools/README.md` tablosu · kolay · Durum: boş

`tools/`'taki bütün `karsilastir_*.py` betiklerini sırayla çalıştır (`timeout 600`, çıktı klasörü
`%TEMP%\pdftouch-dogrulama`), hepsi `exit=0` vermeli. Vermeyen olursa düzeltmeye kalkma, "Takıldı"ya
yaz. `tools/README.md`'nin "Son doğrulama turu" tablosunu gerçek vaka/satır sayılarıyla ve tarihle yenile.
**Dokunulacak:** `tools/README.md`, `docs/avare.md`.

### AV-13 — belge ↔ kod tutarlılığı · kolay · Durum: boş

`DURUM.md > Dosya düzeni` gerçek `crates/*/src/*` ile aynı mı, "Açık kalemler" ile "Aşama durumu"
çelişiyor mu, `AGENTS.md` katman tablosu `Cargo.toml` bağımlılıklarıyla uyuşuyor mu? Yalnızca sayı ve
dosya adı düzelt, anlatıyı değiştirme; her uyumsuzluğu commit mesajına yaz.
**Dokunulacak:** `docs/DURUM.md`, `docs/avare.md`.

### AV-14 — `tools/karsilastir_tek_sayfa.py` · orta · Durum: boş

`PdfFile::single_page` (Python `Document._single_page`) iki tarafta aynı sayfa sözlüğünü kuruyor mu?
Karşılaştır (yapı olarak, nesne numarası ve dosya baytı değil — 8. sapma): miras alınan `/MediaBox`,
`/CropBox`, `/Rotate`, `/Resources`; `/Contents` (bayt birebir), `/Group`, `/UserUnit`; `/Annots`
(`/P`, `/Dest`, `/A`, `/AA`, `/Popup`, `/IRT`, `/Parent`, `/StructParent`, `/PA` atılmış);
`/OCProperties`; `/AcroForm` + `/Widget` olan sayfada iki tarafta da "kopyalanamaz". Vakalar: miras
kutu, kendi kutusu, dönmüş sayfa, iki açıklama, form alanı / alansız widget / widget'sız AcroForm,
bozuk `/Annots`, çok akışlı sayfa, şifreli dosya.
**Dokunulacak:** `tools/karsilastir_tek_sayfa.py`, `crates/pdftouch-pdf/examples/dump_tek_sayfa.rs`,
`tools/README.md`, `docs/avare.md`.

### AV-15 — `tools/karsilastir_bitmap.py` · orta · Durum: boş

Aynı ölçek ve biçimde iki tarafın PDFium pikselleri bayt birebir mi? Python `Document.render(page,
scale, annotations)`; Rust `PdfiumViewer::render` → `Bitmap`'in elle yazılmış FNV-1a hash'i ve
ölçüleri (yeni bağımlılık yok). Vakalar kendi üreticinle (`karsilastir_render.py`'den içe aktarma)
× ölçek {0,5, 1, 2} × açıklamalı/açıklamasız + düzenleme sonrası kaplama. Satır dolgusu farkıysa
satır satır `width*3` bayt karşılaştır ve sözleşmeye yaz; pikseller gerçekten farklıysa düzeltme,
`DURUM.md`'ye sapma maddesi ekle.
**Dokunulacak:** `tools/karsilastir_bitmap.py`, `crates/pdftouch-pdfium/examples/dump_bitmap.rs`,
`tools/README.md`, `docs/DURUM.md` (sapma çıkarsa), `docs/avare.md`.

### AV-16 — `tools/karsilastir_gorunum.py` · zor · Durum: boş

`crates/pdftouch-app/src/view.rs`'in (`object_rect`, `hits`, `band_hits`, `handle_at`,
`resize_scale`, `resized_rect`, `resize_matrix`, `drag_offset`) Python `PageView` aritmetiğiyle ham
bit karşılaştırması. Python tarafında `PageView` kurulmadan (Qt penceresi açmadan) çağırmanın yolu
bulunmalı ve betiğin başına yazılmalı; yolu yoksa "Takıldı"ya yaz. Vakalar: nesne sınırları × zoom
{0,5, 1, 2,5} × tıklama ızgarası × gizli tür kümeleri × tutamaç sürükleme, dönmüş/kırpılmış sayfa.
`view.rs` değişmez; fark çıkarsa durup ana oturuma yaz.
**Dokunulacak:** `tools/karsilastir_gorunum.py`, `crates/pdftouch-app/examples/dump_gorunum.rs`,
`tools/README.md`, `docs/avare.md`.

### AV-17 — `tools/karsilastir_serit.py` · orta · Durum: boş

Şerit aritmetiği Slint geçişinde `crates/pdftouch-app/src/strip.rs`'e yazıldı (`tests/strip.rs`);
Python `page_view.py > PageStrip` (`position`, `visible_pages`, `most_visible`, `release_far`,
`KEEP = 1.5`, `scroll_to`) ve `thumbnails.py > _fit` ile betik karşılaştırması yok. AV-16'daki Qt
uyarısı burada da geçerli. `strip.rs` değişmez.
**Dokunulacak:** `tools/karsilastir_serit.py`, `crates/pdftouch-app/examples/dump_serit.rs`,
`tools/README.md`, `docs/avare.md`.

## Takıldı

(Bir iş yarıda kaldıysa buraya iki satır: hangi iş, nerede tıkandı.)
