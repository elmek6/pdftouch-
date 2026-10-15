# PDFTouch — Rust'a geçiş planı (uygulayıcı modeli için şartname)

Bu dosya sohbet özeti değil, **uygulanacak iş emridir**. Geçişi yapan model bu dosyayı
baştan sona okur, `.claude/CLAUDE.md`'deki kuralları (Türkçe sohbet, proje klasörü dışına
çıkmama, her adımda test + yerel commit, arayüz dili İngilizce, string anahtar yasağı)
aynen korur ve aşağıdaki aşamaları **sırayla** uygular. Aşama bitmeden sonrakine geçilmez.

Tarih: 2026-10-14. Hazırlayan oturumda ortam doğrulandı (aşağıdaki "Doğrulanmış ortam").

---

## Kullanıcının verdiği kararlar (2026-10-14) — tartışmaya kapalı

Bunlar kullanıcıya soruldu ve cevaplandı. Uygulayıcı model bu kararları yeniden sormaz.

1. **Amaç:** (a) diğer bilgisayara kolay kurulum, (b) hız ve küçük dağıtım boyutu,
   (c) Rust'ı dil olarak öğrenmek/kullanmak. Üçü birlikte geçerli.
2. **Hedef arayüz: saf Rust.** `egui` veya `slint`. Mevcut QWidget arayüzü yeniden yazılacak.
   Öneri ve gerekçe Bölüm 3'te: **`egui` + `eframe`** seçilmeli.
3. **Kapsam: aşamalı.** Her aşama sonunda çalışan bir program ve yerel commit olur.
   Kullanıcı istediği aşamada durabilir.
4. **Python sürümü silinmeyecek**, çalışır yedek olarak kalacak. Yani Rust çekirdek
   Python'a da açılmaya devam eder (PyO3) ve `pdfedit` paketi depoda yaşar.

Bu kararların sonucu: Yol A (Bölüm 4) **ve ardından** Yol B (Bölüm 7) uygulanır.
A5 artık bir "dur ve sor" noktası değil, ölçüm raporlayıp Yol B'ye geçiş noktasıdır.

### 2026-10-15 güncellemesi — kullanıcı kararı (öncekilerin üstünde)

5. **Rust kodu ayrı depoda:** `C:\DEPO-1\FIXED\pl\Rust\PDF Touch+`. Python projesi ve
   klasörü **olduğu gibi kalır, hiç dokunulmaz** (yalnızca kaynak olarak okunur).
6. **Aşama A2 (PyO3 + maturin + `Derle.bat`) iptal.** Gerekçe: Python projesini
   değiştirmeyi gerektiriyordu. Yerine doğrulama yöntemi: her çekirdek modül için
   Python ve Rust aynı girdilerle çalıştırılıp çıktıları satır satır karşılaştırılır
   (`cargo run --example dump_tokens` + scratchpad'deki geçici karşılaştırma betiği).
   Sıra: A0 → A1 → A3 → A4 → A5 → Yol B.

---

## 0. Doğrulanmış ortam (yeniden kurma, sadece denetle)

| Bileşen | Durum |
|---|---|
| rustc / cargo | 1.99.0 (stable-x86_64-pc-windows-msvc), `%USERPROFILE%\.cargo\bin` |
| rustup bileşenleri | `clippy`, `rustfmt`, `rust-src` kurulu |
| MSVC bağlayıcı | Visual Studio 2022 Community, MSVC toolset 14.37.32822 — var |
| Windows SDK | `Program Files (x86)\Windows Kits\10` — var |
| VSCode eklentileri | `rust-lang.rust-analyzer`, `tamasfe.even-better-toml`, `vadimcn.vscode-lldb`, `fill-labs.dependi` |
| Derleme denemesi (çekirdek) | `lopdf 0.42`, `pdfium-render 0.8.37`, `ttf-parser 0.25`, `windows 0.58` birlikte temiz derlendi (1 dk 38 sn) |
| Derleme denemesi (arayüz) | `eframe 0.33.3` + `egui 0.33` + `rfd 0.16` temiz derlendi (1 dk 48 sn). Bağımlılıkları arasında `accesskit_windows 0.29` (erişilebilirlik) ve `arboard 3.6` (pano) geliyor. |

`cargo` PATH'e winget kurulumundan sonra geldi; yeni bir kabukta `cargo --version`
çalışmıyorsa `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` ekle.

## 1. Mevcut kod envanteri (geçişin ölçeği)

Toplam ~7.900 satır Python: paket ~5.700, testler ~2.200.

| Katman | Satır | Rust'a uygunluk |
|---|---|---|
| `core/` (Qt'siz: lexer, interpreter, editor, clipboard, fonts, truetype, insert, objinfo, matrix, imagedoc, kinds) | ~1.800 | **Yüksek** — saf bayt/veri işi, Rust'ın en güçlü olduğu alan |
| `ui/printing.py` + `print_dialog.py` yerleşim hesabı (Qt'siz kısım) | ~250 | Yüksek |
| `ui/` geri kalanı (main_window, page_view, dialogs, properties, thumbnails, document, winprint, settings, icons) | ~3.700 | **Düşük** — bkz. Bölüm 3, en büyük risk |
| `tests/` | ~2.200 | Orta — çekirdek testleri birebir taşınır, UI testleri taşınamaz |

Bağımlılıklar: `pikepdf>=10` (QPDF), `pypdfium2>=5` (PDFium), `PySide6>=6.8` (Qt Widgets),
`Pillow>=11`, `pyinstaller>=6`. Mevcut `dist\PDFTouch` klasörü **150,2 MB**.

## 2. Crate eşlemesi

| Python | Rust | Not |
|---|---|---|
| `pypdfium2` | `pdfium-render 0.8` | **Düşük risk.** `PdfPageObjectType` numaralandırması doğrudan `FPDF_PAGEOBJ_*` değerleridir; yorumlayıcımızın "PDFium ile aynı sıra" değişmezi birebir korunur. Çalışma anında `pdfium.dll` gerekir (crate dinamik bağlanır), DLL dağıtıma eklenir. |
| `pikepdf` (QPDF) | `lopdf 0.42` | **Yüksek risk.** QPDF 20 yıllık, bozuk gerçek dünya PDF'lerinde dayanıklı; `lopdf` saf Rust ama şifreleme, nesne akışları (object streams), hasarlı dosya kurtarma ve linearization tarafında çok daha az denenmiş. Bkz. Bölüm 6 risk maddesi. |
| `Pillow` | `image 0.25` | Düşük risk. `PIL info` sözlüğüne bağlı yerler elden geçecek. |
| `core/truetype.py` | `ttf-parser 0.25` veya mevcut okuyucunun doğrudan çevirisi | TTF/TTC tablo okuma. Type0 gömme mantığı bizim kodumuz, aynen çevrilir. |
| `ui/winprint.py` (GDI/winspool) | `windows 0.58` (`Win32_Graphics_Gdi`, `Win32_Graphics_Printing`) | Python'daki ctypes sarmalayıcısından **daha iyi**: tipli, doğrudan API. |
| `PySide6` (Qt Widgets) | **Doğrudan karşılığı yok** | Bkz. Bölüm 3. |
| `pytest` | `cargo test` | Çekirdek testleri doğal olarak taşınır. |

## 3. Arayüzün durumu — planın en kritik kararı

Mevcut arayüz **tamamen QWidget** tabanlıdır: menü çubuğu, araç çubukları, `QTreeWidget`
özellik paneli, özel `paintEvent` ile sayfa çizimi ve tutamaçla boyutlandırma, `PageStrip`
tembel yüklemeli sürekli kaydırma, yerel yazdırma/dosya diyalogları, kabuk entegrasyonu.

Rust'ta QWidget bağlayıcısı **yoktur**:

- **CXX-Qt (KDAB)** — bakımlı, ama kendi karşılaştırma tablosunda QWidgets desteği
  "limited" işaretli ve proje geniş QWidget API'sini bağlamayı **planlamadığını** açıkça
  söylüyor; hedefi QML/Qt Quick. Önerdiği yol "modeller Rust'ta, widget kodu C++'ta kalsın".
- **qmetaobject-rs** — QML/Qt Quick bağlayıcısı, QWidgets desteklemiyor.
- **qtrs** — cxx üzerine kurulu yeni bir Qt6 Widgets bağlayıcısı; bakım durumu ve kapsamı
  bu proje büyüklüğü için kanıtlanmış değil. Üzerine bahse girilmez.

Sonuç: **arayüz "taşınamaz", sıfırdan başka bir paradigmada yeniden yazılır.** Kullanıcı
saf Rust arayüz istedi (Karar 2), dolayısıyla CXX-Qt/C++ ve Tauri seçenekleri elendi.

### `egui` mi `slint` mi — `egui` seçilmeli

| Ölçüt | `egui` + `eframe` | `slint` |
|---|---|---|
| Sayfa görünümü: bitmap + seçim dikdörtgenleri + tutamaçla boyutlandırma + sürükleme | `Painter` ve `Response` ile doğal; `page_view.py`'nin `paintEvent` + fare mantığı neredeyse bire bir karşılığını bulur | Bildirimli model yüzünden zorlama; onlarca nesnenin hit-test'i ve tutamaçları elle kurulur |
| Menü çubuğu / araç çubuğu | `egui::menu` + `TopBottomPanel` hazır; Foxit sırası (File…Help) korunabilir | Elle kurulur |
| Paneller (Properties ağacı, Thumbnails) | `SidePanel` + `collapsing` ile ağaç; `ScrollArea` tembel yükleme destekler (`show_rows`) | Elle kurulur |
| `PageStrip` sürekli kaydırma, görünmeyen sayfanın bitmap'ini bırakma | `ScrollArea` + doku (texture) yaşam döngüsü elle yönetilebilir | Mümkün ama daha dolambaçlı |
| Erişilebilirlik | `accesskit_windows` bağımlılık olarak geliyor (ekran okuyucu desteği kısmen var) | Kendi çözümü var |
| Dosya diyalogları | `rfd 0.16` ile **yerel** Windows aç/kaydet penceresi | `rfd` ile aynı |

Gerekçe tek cümlede: bu uygulama tuval merkezli bir nesne editörüdür, immediate-mode
çizim modeli (`egui`) mevcut `page_view.py` mimarisine bildirimli modelden çok daha yakındır.

### Saf Rust arayüzün hazır gelmeyen kalemleri (iş olarak sayılmalı)

- **Yerel görünüm yok.** `egui` kendi çizdiği bir arayüzdür; Windows'un yerel widget'larına
  benzemez. Foxit 2009 hissi birebir tutturulamaz, yaklaşılır. Kullanıcı bunu kabul etti.
- **Yazdırma penceresi yok.** `print_dialog.py`'nin karşılığı elle çizilir; yazdırmanın
  kendisi `windows` crate (GDI/winspool) ile yapılır. `printing.py`'nin Qt'siz yerleşim
  hesabı zaten test edilebilir durumda, aynen çevrilir.
- **Pano özel biçimi.** `eframe`'in getirdiği `arboard` düz metin/görüntü yapar ama
  **özel pano biçimi (`CLIP_MIME`) desteklemez**. Nesne kopyala/yapıştır için
  `clipboard-win` crate'i ya da `windows` crate ile `RegisterClipboardFormat` gerekir.
- **Kabuk entegrasyonu** (`shell_integration.py`): `windows` crate + kayıt defteri, elle.

## 4. Yol A — Çekirdeği taşı (ilk yarı, buradan başla)

Fikir: `core/` Rust'a taşınır, **mevcut PySide6 arayüzü olduğu gibi çalışmaya devam eder**;
Rust çekirdek PyO3 ile Python'a açılır. Kullanıcı hiçbir şey kaybetmez, her aşamada
çalışan bir program vardır, 132 test boyunca geçerli kalır.

Bu yarı, Karar 4 (Python yedek kalacak) yüzünden geçici bir basamak değil **kalıcı bir
üründür**: Yol B bittiğinde de PyO3 köprüsü ve `pdfedit` paketi depoda çalışır durumda durur.

### Aşama A0 — İskelet
- `src/rust/pdftouch-core/` oluştur: `Cargo.toml`, `src/lib.rs`, `.gitignore`'a `src/rust/target/`.
- Çalışma alanı (workspace) kök `Cargo.toml`'u `src/rust/` içinde olsun. **Proje köküne dosya koyma.**
- `cargo clippy -- -D warnings` ve `cargo fmt --check` temiz geçsin.
- Commit: "Rust çekirdek iskeleti".

### Aşama A1 — `lexer` (en izole, en çok kazanç)
- `core/lexer.py`'deki `Tok` numaralandırması ve bayt aralıklı tokenizasyonu Rust'a çevir.
  Rust `enum` burada Python'daki `Enum + auto()` disiplininin doğal karşılığıdır.
- `tests/test_lexer.py`'deki her vakayı `#[test]` olarak yaz.
- **Doğrulama:** aynı içerik akışı için Python ve Rust aynı token aralıklarını vermeli;
  karşılaştırmayı geçici bir betikle yap, sonucu rapor et.
- Commit.

### Aşama A2 — PyO3 köprüsü ve ilk gerçek kullanım
- `pyo3` + `maturin` ekle; `pdftouch_core` adında bir uzantı modülü üret.
- `pdfedit/core/lexer.py`'yi, Rust modülü varsa onu kullanan, yoksa saf Python'a düşen
  ince bir sarmalayıcıya dönüştür. **Her iki yolda da `python -m pytest tests -q` tam geçsin.**
- `Derle.bat`'a Rust derleme adımı ekle (cargo yoksa anlaşılır hata ver, derlemeyi kesme).
- Commit. Bu aşama bittiğinde geçiş teknik olarak kanıtlanmış olur.

### Aşama A3 — `interpreter` + `editor`
- Sırayla çevir. **Değişmezleri koru** (Bölüm 5). `_splice`/`append` bayt mantığı aynı kalsın.
- Burada `lopdf`'e henüz ihtiyaç yok: cerrahi düzenleme bayt aralıklarıyla çalışır, PDF
  nesne modeline dokunmaz. Bu yüzden A3, Yol A'nın en kârlı ve en düşük riskli adımıdır.
- `tests/test_surgical.py`, `test_text_edit.py`, `test_insert.py` tam geçsin.
- Commit.

### Aşama A4 — `matrix`, `objinfo`, `fonts`, `truetype`, `insert`, `clipboard`
- Aynı yöntem, her modül kendi commit'i. `truetype` için `ttf-parser`, karşılaştırmalı test
  için `tests/ttf_util.py`'nin ürettiği fontu kullan (dışarıdan font arama **yasak**).
- Commit'ler.

### Aşama A5 — Ölçüm ve rapor (dur, ama karar sorma)
Çekirdek Rust'ta. Burada ölç ve kullanıcıya **rakamları** sun: büyük bir içerik akışında
lexer/interpreter süresi (Python vs Rust), test süresi, `dist` boyutundaki değişim.
Karar zaten verilmiş (Karar 2–3): rapordan sonra Yol B'ye geçilir. Kullanıcı o an
"burada kalalım" derse durulur — ama soru sorarak akışı bekletme, raporu ver ve devam et.

## 5. Taşınırken korunması ZORUNLU değişmezler

Bunlar acıyla kazanılmış; Rust'ta yeniden keşfedilmeye kalkılırsa haftalar gider.

1. **PDFium nesne sırası.** `interpreter` görünür nesneleri PDFium `get_objects` ile
   **birebir aynı sırada** çıkarmalı. Bozulursa sayfa salt-okunur olur. `pdfium-render`'da
   karşılığı `PdfPageObjects` üzerinden sıralı gezinmedir.
2. **Tek noktalı yollar.** PDFium `"x y m S"` biçimini nesne saymaz; yorumlayıcı da saymıyor.
   Rust çevirisinde bu eleme korunmalı.
3. **Metin opaklığı.** Metin nesnesi BT/ET içindedir, `q`/`Q` metnin içine konamaz. Opaklık
   yeni bir `gs` + eski değeri geri yükleyen ikinci `gs` ile yapılır (`editor._alpha_state`).
4. **Önbellek anahtarı `page_version(page)`.** Tek sayfa düzenlemesi yalnızca o sayfanın
   düzenini/render'ını geçersiz kılar; sayfa işlemleri `epoch`'u artırır.
5. **Sayfa işleminden sonra editörler yeniden oluşturulur**; eski `PageEditor` referansı
   tutulmaz. `PageEditor.original` her commit'te güncellenir, ilk dosya içeriği değildir.
6. **String anahtar yasağı.** Rust'ta zaten doğal: sabit küme → `enum`, çok değer → `struct`.
   String yalnızca dış biçimlerde kalır (PDF operatörleri/anahtarları, glif adları, TTF
   tablo etiketleri). Ayar anahtarları için `Setting`/`PrintSetting` karşılığı bir `enum`
   ve addan üretilen değer mantığı korunur.
7. **Kişisel veri.** `tests/data/DHL01.pdf` ve `ss/` içeriği ekrana/çıktıya basılmaz,
   testlerde metin hash ile karşılaştırılır. Bu kural Rust testlerinde de aynen geçerli.

## 6. Riskler ve karşı önlemler

| Risk | Etki | Önlem |
|---|---|---|
| `lopdf`, QPDF kadar dayanıklı değil (şifreli, hasarlı, nesne akışlı PDF'ler) | Gerçek dosyalarda açılmama/bozulma | Yol A'da `lopdf` A5'e kadar hiç girmez. Girdiğinde: kullanıcının gerçek dosyalarıyla (önce `DHL01.pdf`) aç-kaydet-yeniden aç turu, bayt/hash karşılaştırması. Gerekirse QPDF'e C bağlayıcısı değerlendirilir. |
| QWidget karşılığı yok; `egui` yerel görünmez | Foxit 2009 hissi birebir tutturulamaz | Kullanıcı kabul etti (Karar 2). Arayüza Yol A boyunca hiç dokunulmaz; B1'de önce kabuk kurulur, his erken görülür |
| Yerel yazdırma diyalogu yok | Print Setup & Preview gerilemesi | `windows` crate ile elle; `printing.py`'nin Qt'siz yerleşim hesabı zaten test edilebilir, aynen çevrilir |
| 132 testin UI kısmı (`test_ui.py`, 889 satır) Rust'a taşınamaz | Rust arayüzde güvenlik ağı incelir | Python arayüz yedek olarak yaşadığı için `test_ui.py` geçerliliğini korur ve çekirdek sözleşmesini doğrulamaya devam eder (Karar 4'ün beklenmedik faydası). Rust tarafında mantık, çizimden ayrılıp (`BoxLayout` gibi saf fonksiyonlar) ayrıca test edilir |
| `arboard` özel pano biçimi desteklemiyor | Nesne kopyala/yapıştır (`CLIP_MIME`) çalışmaz | `clipboard-win` ya da `windows` crate ile `RegisterClipboardFormat`; B7'de ele alınır |
| `egui` sürüm yükseltmelerinde kırıcı değişiklik sık | Bakım yükü | `Cargo.lock` commit edilir, sürüm sabitlenir, yükseltme ayrı commit'te yapılır |
| `pdfium.dll` dağıtımı | Çalışmayan exe | DLL dağıtım klasörüne kopyalanır, `Derle.bat` denetler |
| Yarım kalmış geçiş | İki dilde bakım yükü | Her aşama tek başına çalışır ve commit edilir; durulduğu yer geçerli bir durumdur |

## 7. Yol B — Saf Rust arayüz (ikinci yarı, A5'ten sonra)

Yığın: `eframe 0.33` + `egui 0.33` + `rfd` (dosya diyalogları) + `windows` (yazdırma,
kabuk, pano) + `pdfium-render` (render) + `lopdf` (PDF nesne modeli). Her aşama kendi
commit'i; her aşama sonunda `cargo run` ile açılan, **o aşamaya kadarki işlevi gerçekten
yapan** bir program olmalı. "Sonra bağlarız" diye boş menü bırakma.

### B0 — Belge katmanı (`document.py` karşılığı, arayüzsüz)
`lopdf` (düzenleme) + `pdfium-render` (render) ikilisi. Taşınacak mantık: tek sayfa
değişikliğinden sonra yalnızca o sayfanın tek sayfalık PDF olarak PDFium'a yüklenmesi
(`_overlays`, `_single_page`; form alanlı sayfada tüm dosya), sayfa işlemlerinde tüm dosya.
`page_version`/`epoch` önbellek anahtarı (Değişmez 4) ve `Snapshot`/`DocSnapshot` geri alma.
**Burada `lopdf` ilk kez devreye girer** — Bölüm 6'nın birinci riski burada sınanır:
`DHL01.pdf` ile aç → kaydet → yeniden aç turu, hash karşılaştırması. Testler `cargo test`.

### B1 — Kabuk: pencere, menü çubuğu, araç çubuğu, durum çubuğu
Foxit menü sırası (File, Edit, Object, Document, View, Filter, Window, Help), arayüz dili
İngilizce. İkonlar `assets/icons/` FatCow setinden, `egui` dokusu olarak yüklenir.
Çoklu belge: `MainWindow.docs`/`OpenDoc`/`switch_to(i)` karşılığı; belge listesi menü
çubuğunun sağında. Bu aşama sonunda dosya açılabilir ve sayfa sayısı görünebilir.

### B2 — Sayfa görünümü (en büyük tek kalem)
`page_view.py` karşılığı: PDFium bitmap'i `egui` dokusu olarak çizim, zoom/kaydırma,
nesne seçimi (tek ve çoklu), sürükleme, tutamaçla boyutlandırma, filtre. `PageStrip`:
sayfa başına bir görünüm, sürekli kaydırma, görünmeyen sayfanın dokusunun bırakılması.
Hit-test ve tutamaç geometrisi **saf fonksiyon** olarak yazılıp ayrıca test edilmeli
(çizimden ayrı). Değişmez 1, 2 ve 4 burada tekrar doğrulanır.

### B3 — Paneller
`properties.py` (soldaki ağaç panel, `Prop`/`InfoField` karşılığı) ve `thumbnails.py`
(küçük resimler). Araç çubuğundaki aç-kapa düğmeleri ve ters görünümlü panel düğmeleri.

### B4 — Düzenleme akışı ve diyaloglar
`main_window.py`'nin düzenleme akışı + `dialogs.py` (sayfa diyalogları). Add Text /
görüntü / çizgi / dikdörtgen ekleme (`insert`), metin düzenleme, opaklık (Değişmez 3).
Geri al/yinele. Sayfa işlemlerinden sonra editörlerin yeniden oluşturulması (Değişmez 5).

### B5 — Ayarlar
`settings.py` karşılığı: `Setting`/`PrintSetting` enum'ları Rust `enum`'u olur, değer
addan üretilir (`HIDDEN_KINDS` → `hiddenKinds`). Kayıtlı değerde enum `.name`'i saklanır,
eski küçük harfli değerler de okunur. Depolama: `QSettings` yerine kayıt defteri
(`windows` crate) ya da `%LOCALAPPDATA%\PDFTouch` altında dosya — **mevcut `QSettings('PDFTouch')`
değerlerini okuyup devralması tercih edilir**, kullanıcı ayarlarını kaybetmesin.

### B6 — Yazdırma
`printing.py`'nin yerleşim hesabı (Qt'siz, `BoxLayout`/`Fit`/`Scaling`/`RangeMode`) birebir
çevrilir ve testleri (`test_printing.py`, 219 satır) `cargo test`'e taşınır — bu dosya
taşınabilen en değerli test kümesi. Sonra `winprint.py` yerine `windows` crate ile
GDI/winspool, ardından elle çizilen Print Setup & Preview penceresi.

### B7 — Pano ve kabuk entegrasyonu
`CLIP_MIME` özel biçimi (`clipboard-win` ya da `RegisterClipboardFormat`), düz metin,
tek görüntünün pikselleri. Yapıştırma sırası **PDFTouch nesneleri > görüntü > metin**.
`shell_integration.py` karşılığı (kayıt defteri, "ile birlikte aç").

### B8 — Paketleme
`cargo build --release`, `pdfium.dll`'in çıktı klasörüne kopyalanması, `Derle.bat`'ın
hem Python exe'sini hem Rust exe'sini üretmesi, masaüstü kısayolunun güncellenmesi.
Boyut ölçülür ve raporlanır (beklenti: 150,2 MB → ~25-30 MB).

### Beklenti ve maliyet
Kazanç: tek klasör/küçük dağıtım (diğer bilgisayara kurulum derdi biter — Amaç a),
hızlı açılış ve büyük içerik akışlarında belirgin hız (Amaç b), Rust öğrenimi (Amaç c).
Maliyet: ~3.700 satır arayüzün yeniden tasarımı ve yazımı; `test_ui.py`'nin Rust tarafında
karşılığının olmaması; `egui` ile yerel görünümden uzaklaşma.

## 8. Her aşamada uyulacak çalışma düzeni

```
cd src
python -m pytest tests -q -p no:cacheprovider      # Python tarafı hep yeşil kalmalı
cargo test --manifest-path rust/Cargo.toml          # Rust tarafı
cargo clippy --manifest-path rust/Cargo.toml -- -D warnings
Derle.bat                                           # exe yeniden üretilir
```
Sonra Türkçe mesajla **yerel** commit. Push yok. Uzun komutlara `timeout 90` ekle.
Modal pencere testleri dondurur: `w.doc.dirty = False` yapmadan `new_document()`/`close()`
çağırma.
