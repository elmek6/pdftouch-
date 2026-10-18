# Şartname — kalan aşamalar (B0/4 → B8)

Bu dosya sohbet özeti değil, **uygulanacak iş emridir**. Kurallar ve 7 değişmez
`.claude/CLAUDE.md`'de, nerede kaldığımız `docs/DURUM.md`'de. Aşamalar **sırayla**
uygulanır, aşama bitmeden sonrakine geçilmez; her aşama kendi commit'i olur.

2026-10-18'de bu dosyadan **biten aşamaların şartnamesi çıkarıldı** (A0–A5 ve B0/1–B0/3:
ortam denetimi, kod envanteri, `egui`/`slint` karşılaştırması, çekirdek modüllerin iş
emirleri). Hepsi uygulandı ve doğrulandı; gerekirse `git log`'da. Kalan aşamalar
aşağıda, karar gerekçeleri yalnızca **hâlâ geçerli** olduğu ölçüde duruyor.

## Yığın

`eframe 0.33` + `egui 0.33` (arayüz) + `rfd` (dosya diyalogları) + `windows` (yazdırma,
kabuk, pano) + `pdfium-render 0.8` (render) + `lopdf 0.45` (PDF nesne modeli).
`pdftouch-core` **sıfır bağımlılıkta** kalır; yeni crate eklemek kullanıcı kararıdır.

Çalışma anında `pdfium.dll` gerekir (`pdfium-render` dinamik bağlanır), `vendor/`
altında durur ve dağıtıma eklenir. `PdfPageObjectType` numaralandırması doğrudan
`FPDF_PAGEOBJ_*` değerleridir, yani **1. değişmez** (PDFium nesne sırası) birebir
korunabilir.

Her aşama sonunda `cargo run` ile açılan, **o aşamaya kadarki işlevi gerçekten yapan**
bir program olmalı. "Sonra bağlarız" diye boş menü bırakma.

## Saf Rust arayüzün hazır gelmeyen kalemleri (iş olarak sayılır)

- **Yerel görünüm yok.** `egui` kendi çizdiği bir arayüzdür; Windows'un yerel
  widget'larına benzemez. Foxit 2009 hissi birebir tutturulamaz, yaklaşılır
  (kullanıcı kabul etti).
- **Yazdırma penceresi yok.** `print_dialog.py`'nin karşılığı elle çizilir; yazdırmanın
  kendisi `windows` crate (GDI/winspool) ile yapılır.
- **Pano özel biçimi.** `eframe`'in getirdiği `arboard` düz metin/görüntü yapar ama
  **özel pano biçimi (`CLIP_MIME`) desteklemez**: `clipboard-win` ya da `windows` crate
  ile `RegisterClipboardFormat` gerekir.
- **Kabuk entegrasyonu** (`shell_integration.py`): `windows` crate + kayıt defteri, elle.

## B0/4 — PDFium: render, nesne sınırları, kaplamalar

`pdftouch-doc`'un `Viewer` trait'i (`page_changed`/`file_changed`) bu aşamada dolar.

- Sayfa render'ı (bitmap), nesne sınırları, `editable()`. **1. değişmez** burada sınanır:
  yorumlayıcının çıkardığı görünür nesne sırası PDFium `get_objects` ile birebir aynı
  olmalı; değilse sayfa salt-okunur gösterilir. **2. değişmez** (tek noktalı yollar
  nesne sayılmaz) aynı sınavın parçasıdır.
- `_single_page` kaplamaları ve `MAX_OVERLAYS`: tek sayfa düzenlemesinden sonra yalnızca
  o sayfa tek sayfalık PDF olarak yüklenir; form alanlı sayfada tüm dosya. Kaplama
  başarısız olursa belge tüm dosyayı yeniden yükler.
- PDFium'un açamadığı sayfa boş ve salt okunur gösterilir.
- `vendor/pdfium.dll` git dışıdır; `Derle.bat` varlığını denetler.
- Python karşılığı: `ui/document.py`'nin PDFium yarısı, `tests/test_overlay.py`,
  `tests/test_surgical.py`'nin sıra testleri.

## B0/2b — görüntü çözme (sonraya bırakıldı, kararı açık)

`insert::add_image`'in beklediği görüntü XObject'i (`image_xobject`: JPEG'i olduğu gibi
`DCTDecode` gömme, gerisini piksele çözüp `FlateDecode` + alfa varsa `/SMask`) ve
`imagedoc.py` (görüntü dosyasını kare başına bir sayfa olan PDF gibi göstermek).
**Başlamadan kullanıcıya sorulacak karar** `docs/DURUM.md`'de.

## B1 — Kabuk: pencere, menü çubuğu, araç çubuğu, durum çubuğu

Foxit menü sırası (File, Edit, Object, Document, View, Filter, Window, Help), arayüz
dili basit İngilizce. İkonlar `assets/icons/` FatCow setinden, `egui` dokusu olarak
yüklenir; atıf `assets/icons/LICENSE.txt` ve Help > About'ta. Çoklu belge:
`MainWindow.docs`/`OpenDoc`/`switch_to(i)` karşılığı; belge listesi menü çubuğunun
sağında. Bu aşama sonunda dosya açılabilir ve sayfa sayısı görünebilir.

## B2 — Sayfa görünümü (en büyük tek kalem)

`page_view.py` karşılığı: PDFium bitmap'i `egui` dokusu olarak çizim, zoom/kaydırma,
nesne seçimi (tek ve çoklu), sürükleme, tutamaçla boyutlandırma, filtre. `PageStrip`:
sayfa başına bir görünüm, sürekli kaydırma, görünmeyen sayfanın dokusunun bırakılması
(`ScrollArea::show_rows` tembel yükleme destekler). Hit-test ve tutamaç geometrisi
**saf fonksiyon** olarak yazılıp çizimden ayrı test edilmeli. 1., 2. ve 4. değişmez
burada tekrar doğrulanır.

## B3 — Paneller

`properties.py` (soldaki ağaç panel, `Prop`/`InfoField` karşılığı; `SidePanel` +
`collapsing`) ve `thumbnails.py` (küçük resimler). Araç çubuğundaki aç-kapa düğmeleri
ve ters görünümlü panel düğmeleri.

## B4 — Düzenleme akışı ve diyaloglar

`main_window.py`'nin düzenleme akışı + `dialogs.py` (sayfa diyalogları). Add Text /
görüntü / çizgi / dikdörtgen ekleme (`insert`), metin düzenleme, opaklık
(**3. değişmez**: `q`/`Q` metnin içine konmaz, iki `gs`). Geri al/yinele. Sayfa
işlemlerinden sonra editörlerin yeniden oluşturulması (**5. değişmez**).

## B5 — Ayarlar

`pdftouch-settings` anahtar adlarını ve tiplerini tutuyor (`Setting`/`PrintSetting`
enum'ları, değer addan üretilir: `HIDDEN_KINDS` → `hiddenKinds`; kayıtlı değerde enum
`.name`'i saklanır, eski küçük harfli değerler de okunur). Bu aşamada **depolama**
gelir: `%LOCALAPPDATA%\PDFTouch` altında dosya (biçim elle yazılır, `serde`/`toml`
eklenmez) + Python'un `QSettings('PDFTouch')` değerlerini **okuyup devralma**
(`windows` crate, kayıt defteri) — kullanıcı ayarlarını kaybetmesin.

## B6 — Yazdırma

`pdftouch-print` yerleşim aritmetiğini (`BoxLayout`/`Fit`/`Scaling`/`RangeMode`) tutuyor
ve testleri `cargo test`'te. Bu aşamada `winprint.py` yerine `windows` crate ile
GDI/winspool çizim ve yazıcı sürücüsü, ardından elle çizilen Print Setup & Preview
penceresi gelir. Birim: sayfa/yazdırma mm, nesne konumları pt.

## B7 — Pano ve kabuk entegrasyonu

`CLIP_MIME` özel biçimi (`clipboard-win` ya da `RegisterClipboardFormat`), düz metin,
tek görüntünün pikselleri; `clipboard.rs`'in `to_bytes`/`from_bytes` yarısı. Yapıştırma
sırası **PDFTouch nesneleri > görüntü > metin**. Çizim/dikdörtgen için resim konmaz
(kullanıcı kararı). `shell_integration.py` karşılığı (kayıt defteri, "ile birlikte aç").

## B8 — Paketleme

`cargo build --release`, `pdfium.dll`'in çıktı klasörüne kopyalanması, `Derle.bat`'ın
exe'yi üretmesi ve masaüstü kısayolunu yenilemesi. Dağıtım boyutu ölçülüp raporlanır
(A5'te B8'e bırakılan kalem; Python `dist` klasörü 150,2 MB, beklenti ~25-30 MB).

## Açık riskler ve karşı önlemler

| Risk | Etki | Önlem |
|---|---|---|
| `lopdf`, QPDF kadar dayanıklı değil (şifreli, hasarlı, nesne akışlı PDF'ler) | Gerçek dosyalarda açılmama/bozulma | B0 testleri kodla üretilen dosyalarla geçti; B0/4'te gerçek bir dosyayla aç-kaydet-yeniden aç turu yapılır, içerik akışları ve nesne sayısı karşılaştırılır (8. sapma: dosya hash'i değil) |
| `arboard` özel pano biçimi desteklemiyor | Nesne kopyala/yapıştır (`CLIP_MIME`) çalışmaz | B7'de `clipboard-win` ya da `windows` crate |
| `egui` sürüm yükseltmelerinde kırıcı değişiklik sık | Bakım yükü | `Cargo.lock` commit edilir, sürüm sabitlenir, yükseltme ayrı commit'te |
| `pdfium.dll` dağıtımı | Çalışmayan exe | DLL dağıtım klasörüne kopyalanır, `Derle.bat` denetler |
| `test_ui.py` (1027 satır) Rust'a taşınamaz | Rust arayüzde güvenlik ağı incelir | Python arayüz yedek olarak yaşadığı için `test_ui.py` çekirdek sözleşmesini doğrulamaya devam eder; Rust tarafında mantık çizimden ayrılıp saf fonksiyon olarak test edilir |
| Yarım kalmış geçiş | İki dilde bakım yükü | Her aşama tek başına çalışır ve commit edilir; durulduğu yer geçerli bir durumdur |

## Her aşamada uyulacak çalışma düzeni

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
Derle.bat                                  (kullanıcının çift tıkladığı tek giriş)
```
Sonra Türkçe mesajla **yerel** commit. Push yok, uzak depo yok. `cargo` PATH'te
değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`. Uzun komutlara
`timeout 90` ekle.
