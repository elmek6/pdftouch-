# SLINT_GECIS — arayüzü egui'den Slint'e taşıma (dal: `slint-gecis`)

Başlangıç 2026-10-23, karar kullanıcıdan: egui Windows'ta "yerel" hissettirmiyor (kaydırma, metin
girişi, menü, erişilebilirlik). `main` egui ile çalışır kalır; bu dal **eşitliğe varmadan** `main`'e
girmez. Geçiş bitince bu dosya `DURUM.md`'ye tek satır olarak katlanıp silinir. Görsel ölçüt
**Python sürümüdür** (`Phyton\PDFTouch\src\pdfedit\ui`, yalnızca okunur). 2026-10-25'te bir kez
temizlendi; `SLINT_YAKINLIK.md` (görsel yakınlık yan dalı, birleşti) buraya katıldı.

**Yeni oturuma yazılacak prompt:**
> `docs/SLINT_GECIS.md`'yi ve `AGENTS.md`'yi oku. Dal `slint-gecis`. "Kalan işler"in ilk bitmemiş
> kaleminden devam et. Her adım sonu fmt + clippy `-D warnings` + test + yerel commit.

## Kararlar

- Slint 1.18 (software renderer, winit, accessibility); yalnızca L4'te (`tests/layers.rs > CONFINED`).
- Pencere çerçevesiz (`no-frame`, kenardan 6 px boyutlandırma); başlık çubuğu, sekmeler (başlıkta,
  Python gibi), menü çubuğu ve küçült/büyüt/kapat Slint'te çizilir.
- Lisans (GPLv3 / royalty-free masaüstü): **kullanıcı seçecek**, About'a atıf girer.

## Yapı (kod nerede)

- İkili `pdftouch-slint` (`src/slint_main.rs`), egui `pdftouch` yanında yaşar.
- `src/slintapp.rs` + `ui/main.slint`: Slint'i bilen tek yer (egui'deki `app.rs`'in karşılığı):
  modelleri doldurur (`sync`), geri çağrıları `Controller`'a bağlar, `Effect`leri uygular.
- egui'siz mantık (S1): `controller.rs`, `gesture.rs` (sayfa fare durum makinesi), `marks.rs`
  (kaplama → `Mark` listesi), `strip.rs` (sürekli kaydırma aritmetiği), `panelstate.rs`,
  `dialogform.rs` (diyaloglar veri olarak, tek `FormDialog` çizer), `printform.rs`, `keymap.rs`.
- **Üretilmiş bloklar** `main.slint`'te elle düzenlenmez: menü çubuğu (`slintmenu::skeleton()`) ve
  bağlam menüsü (`context_skeleton()`). Menü değişince:
  `UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1`.
- Kısayollar MenuItem'da değil `keymap.rs` + pencere `FocusScope`'unda; metin kutusu odaktayken
  kopyala/seç tuşları kutuda kalır. Menü satırında `&` yazmak için `&&`.
- Renkler `Colors` global'inde, Python adlarıyla (pencere `#f0f0f0`, sayfa alanı `#a0a0a0`, vurgu
  `#3399ff`, hover `#e5f1fb`, işaretli `#cce4f7`, sekme şeridi `#dde3ea`, ağaç dönüşümlü `#f6f6f6`).
  Yazı tipi Segoe UI 12 px, ipucu gecikmesi 150 ms.

## Biten aşamalar (tek satır; ayrıntı `git log slint-gecis`)

- **S0** deneme → GO, software renderer. **S1** mantık egui'den ayrıldı (egui hâlâ çalışıyor).
- **S2** kabuk: menü + iki araç çubuğu + durum çubuğu `Action` listesinden, aç/kaydet, çoklu belge,
  pencere boyutu, "ile aç", kapatırken Unsaved sorusu.
- **S3** sekme şeridi (yatay/dikey), sayfa fare etkileşimi (seç/taşı/boyutla/bant/çiz/it), kaplamalar,
  bağlam menüsü, **sürekli kaydırma** (yalnızca geçerli sayfa etkileşimli, öteki sayfalar resim).
- **S4** küçük resim paneli (kare başı `PER_FRAME`, görünürler önce) + özellik listesi (grup daraltma,
  satır düzenleme) + sürüklenebilir ayırıcılar.
- **S5** bütün diyaloglar `FormDialog` ile: Password, Settings, Color, Add Text, Edit Object, sayfa
  pencereleri (+ önizleme), Print + Print Setup & Preview + ilerleme, About, Shortcuts.
- **S6 (çoğu)** sürükle-bırak, Find/Go to odak, Ctrl+Tab, zoom kutusu yazılabilir, ikon tonlama,
  erişilebilirlik adları, Alt+harf menü, başlıkta program ikonu + sistem menüsü, açılışta
  genişliğe sığdırma, koordinat etiketi + "Continuous scrolling" kutusu.
- **Bul çubuğu** (2026-10-25): Python `findbar.py` gibi sayfaların altında sarı çubuk (Ctrl+F ya
  da araç çubuğu kutusuna yazınca açılır; yazarken 250 ms sonra arar; Regular expression / Match
  case / Whole words; "3 of 12", kırmızı "No matches"; Esc/✕ kapatır, vurgular silinir). Pencerede
  denendi. Y5 (çubuk altı `#d4d4d4`, ayırıcı `#c8c8c8`) zaten vardı. **Y7**: Open düğmesinde 11 px
  ok (`ToolItem.menu`), tıklanınca Recent Files listesi; pencerede denendi.

## Kalan işler (kolaydan zora)

1. **Pencerede gözle deneme turu** (belge açık hâl fareyle büyük ölçüde denenmedi): özellik grubu
   daraltma, dönüşümlü satırlar, koyu tema (ikonlar, başlık/menü/sekme renkleri), dikey sekme,
   küçült / kenardan boyut / Windows snap / çift tıkla büyüt, sürükle-bırak, Find/Go to odak,
   Ctrl+Tab, ipuçları (gerçek fareyle; sahte girdi hover'ı tetiklemiyor), hover/pasif durumlar,
   yazdırma önizlemesinde sürükleme (Auto-Center kapalı), gerçek yazdırma.
2. **Yüksek DPI:** küçük resimler artık ekran ölçeğinde çiziliyor (`StripState::set_density`,
   `Shell::thumbnail_at`; 2026-10-25, testli, pencerede gözle denenmedi). Gizli öğenin yer kaplaması
   (`visible: false` ama `width` duruyor) başka yerde varsa `width: 0` düzeltmesi.
3. **Görsel kalanlar (Python ölçütü):** Open düğmesinde fare bekleyince Recent listesinin kendiliğinden
   açılması (Python `HOVER_MENU_DELAY`; okla açılma 2026-10-25'te yapıldı), bul çubuğu koyu tema
   renkleri gözle denenmedi, durum çubuğu kutularının biçimi (Slint `LineEdit`),
   başlık sekmelerinde klavye gezintisi, diyalogların Fusion görünümüyle karşılaştırılması.
4. **Bilinen Slint kısıtları (sapma):** seçili nesne çizgisi kesikli değil (`Rectangle` kesik kenar
   bilmez); sekme sürükle-sırala yok (egui'de de yoktu).
5. **S7 kesme:** eşitlik listesi tamamsa egui ikilisi, `eframe` ve egui'li kod/testler silinir;
   `pdftouch-slint` → `pdftouch`; AGENTS.md (kullanıcı kararı 2, L4 satırı, "`app.rs` egui bilir"
   cümleleri), `lib.rs` belge yorumu; `DURUM.md` Maliyet (satır, derleme süresi, exe, RAM);
   `Derle.bat` baştan sona, program elle denenir; `main`'e birleştirme **kullanıcı onayıyla**.

**Devir notu (2026-10-25 akşam, 60 dk'lık oturum):** `a17141a` arama seçenekleri
(`pdftouch_pdfium::FindOptions/FindPattern`), `82d5a20` bul çubuğu, `727af17` çubuk ikonları,
`95564ea` Y7. Yeni agent için önerilen sıra:
1. Kalan iş 1 (gözle deneme turu); pencere deneme aracı aşağıda, betik her oturumda scratchpad'e
   yeniden yazılır (~40 satır PowerShell).
2. Open düğmesinde fare bekleyince Recent'in açılması (Kalan iş 3'ün ilk kalemi). Slint tuzağı:
   `Timer.restart()` hiç başlamamış zamanlayıcıya bir şey yapmaz; `running = true` + `restart()`
   (bkz. `find-timer`).
3. Arama için Python karşılaştırma betiği (`tools/karsilastir_arama.py`, avare işi olabilir):
   Python `core/search.py > compile_pattern` ile `FindPattern::matches` aynı metinde aynı aralıkları
   vermeli. Bilinen fark adayı: "Whole words" Rust'ta look-around yerine "reddet, bir karakter
   ileriden yeniden ara"; seçenekli (`a|ab`) desenlerde Python geri izleyip başka uzunluk bulabilir.
4. egui'de ayrı bul çubuğu yok (yalnızca araç çubuğunda üç kutu); S7'de egui silineceği için yapılmaz.

## Eşitlik listesi (S7 öncesi hepsi gözle denenmiş olmalı)

Foxit menü sırası ve tüm `Ready` komutlar · View/Edit kipi · çoklu belge + sekmeler (yatay/dikey) ·
zoom/sığdır/tam ekran · nesne seçme/taşıma/boyutlandırma/sil/öne-arkaya/renk/opaklık · metin, çizgi,
dikdörtgen, görüntü ekleme (dosya, pano) · sayfa işlemleri · geri al/yinele · küçük resimler ·
özellik ağacı · arama (+Regex) · pano (nesne/metin/görüntü) · yazdırma ve önizleme · ayarlar
(Explorer girdisi, PDF görüntüleyici, sekme yerleşimi) · parola · sürükle-bırak · açık/koyu tema ·
pencere boyutunun saklanması · exe ikonu · Help > About/Shortcuts.

## Pencere deneme aracı

- Scratchpad'e PowerShell betiği: `SetProcessDPIAware` **şart** (yoksa 150%'de görüntü kırpık),
  `GetWindowRect` + `PrintWindow(h, dc, 2)` ile **yalnızca uygulama penceresi** (tam ekran yok),
  `SetCursorPos` + `mouse_event` ile tık, `SendKeys` ile tuş.
- Deneme PDF'i kodla üretilir (ör. 60 sayfa, sayfa no + mavi çubuk); kişisel veri kullanılmaz.
- Python'la yan yana bakmak için: `pythonw -m pdfedit a.pdf` (çalışma dizini `Phyton\PDFTouch\src`,
  `PYTHONDONTWRITEBYTECODE=1`).
- Denemeden sonra açılan pencereler kapatılır.

## Ölçüm

S0: software renderer exe 13,5 MB, pencere kurulumu 27 ms, boş pencere ~33 MB RAM. Güncel değerler
`DURUM.md > Maliyet`'te.
