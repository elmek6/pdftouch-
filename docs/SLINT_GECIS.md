# SLINT_GECIS — arayüzü egui'den Slint'e taşıma planı (branch: `slint-gecis`)

Başlangıç: 2026-10-23. Neden: egui Windows'ta "yerel" hissettirmiyor (kaydırma, metin girişi,
menü, erişilebilirlik). Karar kullanıcıdan (2026-10-23). `main` egui ile çalışır kalır;
bu branch **eşitliğe (parite) varmadan** `main`'e girmez.

Bu dosya geçiş bitince `DURUM.md`'ye tek satıra özetlenip silinir.

## SIRADAKİ OTURUM — buradan devam (2026-10-23 akşamı)

**Yeni oturuma yazılacak prompt** (aynen kopyala):

> `docs/SLINT_GECIS.md`'yi ve `AGENTS.md`'yi oku. Branch `slint-gecis`. Aşağıdaki "Yapılanlar" ve
> "S3 durumu > Kalanlar"a göre devam et. Kuralları (Türkçe konuş, her adım sonu fmt + clippy `-D warnings` +
> test kapısı + yerel commit, çökmeme kuralları, string anahtar yasağı) uygula.
> Başlık çubuğu: yerel. Renderer: software. Lisans: <GPLv3 / royalty-free> (kullanıcı seçecek).

### Devir (2026-10-25, ikinci oturum sonu)
Son işler: zoom kutusu + küçük resim bütçesi (`2cc3708`), kutulara erişilebilirlik adı. Sıradaki kalemler, kolaydan zora:
1. Pencerede gözle dene (belge açık hâli fareyle **hâlâ büyük ölçüde denenmedi**): özellik grubu daraltma, dönüşümlü satırlar, koyu tema (ikonlar açılıyor mu), dikey sekme, küçült/snap/kenardan boyut, sürükle-bırak, Find/Go to odak, Ctrl+Tab, ipuçları.
   **Pencere denemesi aracı:** scratchpad'e PowerShell betiği yazılır (`SetProcessDPIAware` şart, yoksa 150% ölçekte görüntü kırpık gelir): `GetWindowRect` + `PrintWindow(h, dc, 2)` ile yalnız pencere görüntüsü, `SetCursorPos`+`mouse_event` ile tık, `SendKeys` ile tuş. Çok sayfalı deneme PDF'i Python ile ham PDF yazılarak üretilir (60 sayfa, sayfa no + mavi çubuk).
2. ~~S5 About/Shortcuts~~, ~~Ctrl+Tab~~ — bitti (`58fe879`, `e2ae30e`).
3. ~~Durum çubuğu zoom kutusu düzenlenebilir~~ — bitti (2026-10-25): `Controller::submit_zoom_box` (Python `_zoom_text`: "150", "150%", "62,5", "Fit width/page"; geçersiz yazı yok sayılır), yanında `Path` ile çizilmiş açılır ok (fontta ▾ yok). Pencerede 75 / ok listesi / "fit page" denendi. Sapma: Python sığdırma kipinde kutuda "Fit width" yazar, bizde yüzde yazar.
4. ~~Küçük resim kare başı bütçe~~ — bitti (2026-10-25): `PER_FRAME` (3), görünürler önce, kalanlar 15 ms tikte (`State::thumbs_owed`, `StripState::is_fresh`). 60 sayfada açılış ve Ctrl+End denendi. **Gözlem:** sondaki küçük resimlerde (56–60) sayı yazısı hafif çift/gölgeli göründü, baştakilerde değil — incelenmedi. Olası neden: `Shell::thumbnail` 1× ölçekte çizer, `ThumbPanel` 150% ekranda `image-fit: fill` ile büyütür → küçük resmi pencere ölçeğiyle (`window.scale_factor()`) çizmek yüksek DPI kalemine girer.
5. Hata düzeltildi: durum çubuğundaki gizli sayfa adım düğmeleri (`visible: false`) yerleşimde yer kaplıyordu → `width: 0`. Aynı desen başka yerde varsa aynı düzeltme.
6. S6 kalanı: ikon tonlama **zaten bağlı** (`icon()` `lifted`, tema değişince `state.icons.clear()`); erişilebilirlik adları düğme/sekme/küçük resim/kutularda var. Kalan: hover/pasif durumların gözle denetimi, yüksek DPI (150%'de pencere düzgün görünüyor), seçili nesne çizgisi kesikli değil.
7. S7 kesme (egui silinir) — yalnız eşitlik listesi tamamlanınca ve `main`'e birleştirme kullanıcı onayıyla.

### Yapılanlar (commit'ler: `git log slint-gecis`)
- Branch `slint-gecis` açıldı; plan yazıldı; **S0** (scratchpad denemesi) → GO, software renderer.
- **S1a**: komut mantığı `controller.rs`'e (egui'siz) taşındı.
- **S1b** (bitti): egui'siz mantık modülleri — `pagedialog.rs`, `password.rs`, `printdialog.rs`
  (çizim: `dialogs.rs`, `printdialog_ui.rs`), `gesture.rs` (`Pointer`, `PageFrame`, `Overlay`,
  `Cursor`: sayfadaki fare durum makinesi + "ne çizilecek"), `panelstate.rs` (küçük resim şeridi
  `StripState<T>` resim türünden bağımsız, özellik listesi düzenleme durumu), Controller'a kutu/tuş
  kuralları (`submit_page_box`, `submit_find`, `clipboard_actions`, `shortcut_wanted`, `checked`,
  `tool_on`, `close_tab`, …). Yeni pencere-siz testler: `tests/dialogs.rs`, `gesture.rs`,
  `panelstate.rs` ve `controller.rs` eklemeleri. egui programı açılıp denendi.
- **S2** (bitti, 2026-10-23): kabuk + elle deneme; bkz. "S2 durumu".
- **S3** (yarı, 2026-10-23): sekme şeridi, sayfa fare etkileşimi, kaplamalar, bağlam menüsü; bkz. "S3 durumu".
- **S4** (bitti, 2026-10-24): küçük resim paneli (sağ) + özellik listesi (sol, yalnız Edit kipi) + sürüklenebilir ayırıcılar; bkz. "S4 durumu".

### S2 durumu
- `Cargo.toml`: `slint` (software renderer, winit, accessibility) + `slint-build`; ikinci `[[bin]]`
  `pdftouch-slint` (`src/slint_main.rs`); `layers.rs > CONFINED`'a `slint`, `slint-build`.
- `ui/main.slint`: pencere. **Menü çubuğu elle yazılmaz**: `slintmenu::skeleton()` yazar,
  `tests/slintmenu.rs` `ui/main.slint` içindeki `<menubar>` bloğunu karşılaştırır; menü değişirse:
  `UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1`. Menü satırları `items[n]`
  modelinden okunur (`slintmenu::slots()` n. satırın komutunu söyler); kısayol yazısı başlıkta
  `	` ile (Windows ayrı sütuna koyar). Kısayolları MenuItem değil `keymap.rs` + pencere
  `FocusScope`'u yakalar (metin kutusu odaktayken kopyala/seç tuşları kutuda kalır).
- `src/slintapp.rs`: yalnızca Slint'i bilen modül (egui'deki `app.rs`'in karşılığı): modelleri
  doldurur (`sync`), callback'leri Controller'a bağlar, `Effect`leri uygular.
- Ölçüm (2026-10-23): release exe ~22,1 MB (egui 12,7 MB), app release derlemesi ~234 sn (`DURUM.md > Maliyet`'e işlendi). Elle deneme S3 oturumunda yapıldı (aşağıda).
- **Çalışan**: `pdftouch-slint` açılıyor (debug exe 6 sn sonra ayakta, ~40 MB), 662 test (2026-10-23, S3 sonrası) + clippy
  temiz, menü bloğu üretilmiş ve testle korunuyor.

### S3 durumu
- `marks.rs` (egui'siz, `tests/marks.rs`): `gesture::Overlay` → düz `Mark` listesi (arama, hover, seçim kutusu, tutamaç, bant, çizim, hayalet). `slintapp.rs`: `pointer_event` (fare olayı → `Pointer`), `overlay` (hafif yazım: fare hareketinde yalnız kaplama + imleç, menü modelleri değişmedikçe yeniden yazılmaz), `tab_strip`, ok tuşlarıyla kaydırma/itme (`Pointer::nudge`), Ctrl+tekerlek zoom.
- `ui/main.slint`: `TabCell`, `MarkView`, sayfa `TouchArea`'sı (`page-event`), bağlam menüsü `ContextMenuArea` (**üretilmiş blok**, `slintmenu::context_skeleton()`; menü değişirse `UPDATE_SLINT_MENU=1 cargo test -p pdftouch-app --test slintmenu -- --test-threads=1`).
- **Elle denendi (pencere görüntüsüyle, debug exe):** Ctrl+N, Edit kipi, dikdörtgen çizme, seçme/taşıma/tutamaçla boyutlandırma (hayalet sürüklerken görünüyor), ok tuşu itmesi, Ctrl+tekerlek zoom, iki sekme arası geçiş, sekme × ile kapatma + Unsaved sorusu, pencere kapatırken Unsaved, File menüsü (simge + kısayol sütunu), sağ tık menüsü. Bulunan ve düzeltilen hatalar: açılışta klavye odağı yoktu (Ctrl+N çalışmıyordu → `FocusScope` `init`'te odak alır, sayfaya basınca geri alır); menü satırında `&` kısayol işareti sayılıp siliniyordu ("Print Setup & Preview") → `&&`.
- **Kalanlar (S3'ü bitirmek için):** sürekli kaydırma **yapıldı** (aşağıdaki karar notuna bakın; küçük resim paneliyle eşleşme S4'te), seçili nesne çizgisi kesikli değil (Slint `Rectangle` kesik kenar bilmez; düz çizgi), sekme ipuçları: **yapıldı, gözle doğrulanamadı** (2026-10-24: `HoverTip` + `Tip` global'i; araç/durum düğmelerine de bağlı; sahte fare girdisi hover'ı tetiklemedi, gerçek fareyle bakılmalı), dikey sekme şeridi elle denenmedi (Settings diyaloğu S5'te), sekme sürükle-sırala yok (egui'de de yoktu), Text aracı/Edit Object tıklaması `Dialog::AddText`/`EditObject`'e gider ama o pencereler S5'te ("henüz yok" der).

### S4 durumu
- `panelstate.rs` (egui'siz): `PropertyState::lines` (gruplar → düz satır listesi: başlık/bilgi/seçenek/renk/yazılan), `row_at` (satır no → `Row`); `tests/panelstate.rs`'e 1 test.
- `ui/main.slint`: `ThumbPanel` (yalnız görünür ±1 hücre kurulur, sayfa numarası, geçerli sayfa vurgulu, tıkla → o sayfa), `PropPanel` (çift tık → yazma kutusu, Enter/odak kaybı uygular, Escape bırakır; seçenek satırı tek tıkla `PopupWindow`; renk satırı çift tık → `FillColor`/`StrokeColor`), `Splitter` (sürükle; özellik 180–640, küçük resim 124–310 px; saklanmaz).
- `slintapp.rs`: `side_panels` (`thumbnails`: `StripState<Image>` + `thumbs::visible_rows`, geçerli sayfaya kayma `arrived`; `properties`: satırlar yalnız değişince yazılır, yazılırken kutu yeniden kurulmaz).
- **Elle denendi (pencere görüntüsüyle, debug exe):** Edit kipinde özellik listesi, Width çift tık → 200 Enter, Rotation seçeneği 90°, Escape, ayırıcı sürükleme, 40 sayfalık belgede küçük resimlerin kaydırılması ve Ctrl+End'de geçerli sayfaya kayması, F3 ile gizleme.
- Özellik grupları başlığa tıklayınca daralır/açılır (2026-10-25, `PropertyState::toggle`, `GroupId`; seçim değişse de daraltılmış kalır). Liste Python renklerinde (beyaz, dönüşümlü `#f6f6f6`, başlık `#ececec`, yazılan satır `#cce4f7`). Gözle denenmedi.
- **Kalanlar:** küçük resim çizimi bütçesiz (görünür hücrelerin hepsi bir seferde), renk penceresi S5'te.

### S5 durumu
- `dialogform.rs` (egui'siz, `tests/dialogform.rs`): soru pencereleri **veri** olarak (`Form`/`Field`/`Id`/`Kind`); `form_of(ctl)` ne gösterileceğini, `handle(ctl, Event)` kişinin yaptığını durumu bozmadan uygular (cevaplar yine `answer_*`). Uzun notlar `wrap_text` ile satırlara bölünür (Slint listede sarmalı metnin yüksekliğini bilemiyor).
- `ui/main.slint > FormDialog`: tek bileşen hepsini çizer (not, hata, grup, metin/parola/çok satır, açılır liste, radyo, onay kutusu, renk = örnek + hex + 10 hazır renk, düğme, resim). Esc iptal, tek satır kutuda Enter = OK. Kutuya yazılan metin yerinde güncellenir (kutu yeniden kurulmaz); düğme/renk olayları alanları yeniden kurar.
- Bitti: Password, Settings, Color, Add Text, Edit Object, tüm sayfa pencereleri (Delete/Rotate/Export/Layout/Insert/Move/Import + önizleme). **Elle denendi:** Settings, Add Text (yazı + Insert), Fill color (hazır renk + OK), Edit Text, Layout.
- Bilinçli sapma: renk seçici egui'deki tam seçici değil; hex + 10 hazır renk (Slint'te hazır seçici yok).
- **Print + Print Setup & Preview + ilerleme (bitti):** `printform.rs` (egui'siz, `tests/printform.rs`): iki sütunlu form (`Form.side`), sayfa resmi RGB tuvalde çizilir (kâğıt, yazdırılabilir alan, yerleşen sayfalar; sürükleyerek konum `Event::Drag`), sayfa adımları `Kind::Steps`, ilerleme penceresi `Kind::Progress` + 15 ms'lik zamanlayıcıyla sayfa sayfa (`step_print`). **Elle denendi:** Print penceresi (yazıcı, aralık, ölçek, 4'lü düzen, sayfa adımları, Esc). Gerçek yazdırma (Microsoft Print to PDF diyaloğu) elle denenmedi.
- **Kalanlar:** About/Shortcuts hâlâ düz bildirim penceresi (FatCow atfı About'ta var); sayfa önizlemesi sürükleme elle denenmedi (Auto-Center kapalıyken).

### Sürekli kaydırma kararı (2026-10-24, internet araştırması + Python `PageStrip`)
Genel kanı (pdf.js, Python sürümümüz): her sayfanın boyutu baştan bilinir, şerit sabit uzunlukta
kurulur; yalnızca görünür alanın yakınındaki sayfalar çizilir (pdf.js 10 sayfa önbelleği; bizde
`KEEP = 1.5` görünüm yüksekliği), uzaktakiler boş yer tutucu kalır. Slint'te `ListView` yalnızca
görünür öğeleri kurar; satır yüksekliği değişken sayfalarda davranışı **denenecek** (belgede yazmıyor).
Adımlar: (1) **bitti** `strip.rs` + `tests/strip.rs` (saf aritmetik); (2) `gesture`'ı çok sayfaya
genişlet (hangi sayfa); (3) Slint: sayfa başına `Image`, doku anahtarı `(belge, page_version, sayfa, zoom, ölçek)`;
(4) zoom'da `Place` koruma, geçerli sayfa ↔ küçük resim senkronu; (5) `Continuous` ayarı (varsayılan açık).
**Uygulama (2026-10-24, elle denendi):** `gesture.rs` değişmedi: yalnızca **geçerli sayfa etkileşimli**, öteki sayfalar resimdir;
başka sayfaya tıklamak onu geçerli yapar (seçim temizlenir — Python'da her sayfanın kendi seçimi vardı, bilinçli sapma). Kaydırma
nesne seçiliyken ya da fare meşgulken geçerli sayfayı değiştirmez. Sayfa boyutları sayfa sözlüklerinden (`fallback_layout`,
PDFium açmadan), geçerli sayfanınki PDFium'dan. Satırlar yerinde güncellenir (fare tutulan satır yeniden kurulmaz).
Görünür alanın dışına resim önceden çizilmez (prefetch yok; `KEEP` yalnızca bırakma ölçütü). **Dikkat:** Python'dan devralınan
`continuous=false` ayarı varsa sürekli kaydırma kapalı açılır (View > Continuous Scrolling).

## Kapsam: ne değişir, ne değişmez

Yalnızca **L4** (`pdftouch-app`). L0–L3 (çekirdek, pdf, doc, pdfium) ve yedi değişmez
dokunulmaz. Katman kuralı geçerli: `slint` yalnızca L4'te (`tests/layers.rs > CONFINED`'a eklenir).

Ölçü (2026-10-23, `pdftouch-app` toplam ~18.600 satır, testler dahil):

| Durum | Dosyalar | Satır |
|---|---|---|
| **Olduğu gibi kalır** (egui bilmez) | `action`, `menu`, `shell` + `shell/*`, `view`, `thumbs`, `tabs`, `store`, `sysclip`, `winprint`, `printjob`, `render`, `shellreg`, `password` (mantık), `colour`, `icons`/`icons_data` | ~6.500 |
| **Yeniden yazılır** (egui çizer) | `app.rs` 2691, `pageview.rs` 831, `printdialog.rs` 702, `dialogs.rs` 492, `panels.rs` 454, `theme.rs` (yalnız `apply/paint`) | ~5.200 |
| **Test** (egui'li olanlar uyarlanır) | `tests/pageview.rs`, `panels.rs`, `theme.rs`, `printing.rs` (kısmen) | ~1.400 |

Yani iş "her şeyi yeniden yaz" değil; ~5.200 satırlık çizim kabuğunu Slint'e çevirmek.
Davranış kararı veren kod zaten `shell`/`view`/`thumbs` içinde ve pencere-siz test ediliyor.

## Yöntem (hepsi için geçerli)

1. **Yan yana**: egui ikilisi (`pdftouch`) çalışır kalır. Slint ikilisi `pdftouch-slint`
   (aynı crate, ikinci `[[bin]]`) olarak büyür. Eşitlikte egui silinir, ad `pdftouch` olur.
2. **Önce mantığı ayır, sonra çiz.** Her aşamada egui'ye bağlı mantık önce egui'siz modüle
   çıkar (egui sürümü bozulmadan, testler yeşil), sonra Slint onu çizer.
3. **Komut verisi tek kaynak kalır**: menü, araç çubuğu, kısayol, Help > Shortcuts hâlâ
   `Action` listesinden okunur. `.slint` içine etiket/kısayol elle yazılmaz; Rust tarafı
   modeli doldurur.
4. **Her aşama sonu**: `Derle.bat` temiz, `tests/actions.rs` yeşil, program gerçekten açılıp
   denenir (AGENTS "bitti" ölçütü), yerel commit (Türkçe). Aşama satırı bu dosyada işaretlenir.
5. Çökmeme kuralları aynen: üretim kodunda `unwrap/expect/panic`, girdiye bağlı indeks yok.
   Slint geri çağrılarında (`callback`) hata `Result` ile durum çubuğuna/diyaloğa gider.
6. String anahtar yasağı: `.slint` ile Rust arasında ad ile bağlanan yerler (`in property`,
   `callback`) dışında davranış belirleyen string yok; seçimler `enum` (Slint `enum` ↔ Rust
   `enum` eşlemesi tek yerde).

## Aşamalar

### S0 — Dene-karar (go/no-go) · Durum: yapıldı (kısmen, aşağıdaki not)
Amaç: büyük yatırımdan önce Slint'in bu uygulamaya yettiğini **küçük, atılabilir** bir
denemeyle kanıtlamak. Çıktı `docs/` altında 10 satırlık bir karar notu (bu dosyanın sonuna).
Yapılacak (scratchpad'de ya da branch'te `spike/` dışında bir şey bırakmadan):
- `slint` + `slint-build` sürümünü seç; renderer: **software / femtovg / skia** arası
  ölçerek seç (GPU'suz makinede ve eski Windows 10'da açılış, kaydırma akıcılığı, exe boyutu).
- Menü çubuğu: Slint'in `MenuBar`'ı ile Foxit sırası; **dinamik** alt menü (Recent) ve
  simgeli/kısayollu satır gerçekten olabiliyor mu? Olamıyorsa kendi `Menu` bileşenimiz (popup).
- Kaydırılabilir sayfa görünümü: PDFium bitmap'i → `Image` (`SharedPixelBuffer`), üstünde
  seçim kutuları, `PointerEvent`/`scroll-event` ile sürükleme, tutamaç, Ctrl+tekerlek zoom.
- Sekme şeridi (yatay + dikey), kaydırmalı.
- Türkçe klavye, IME, metin kutusu seçimi; yüksek DPI; koyu/açık tema.
- Pencere kromu: **yerel başlık çubuğu** mu, kendi çizdiğimiz mi (şimdi kendi çiziyoruz; sekmeler
  başlıkta). Karar kullanıcıya (aşağıda).
- Ölç: açılış süresi, boş pencere RAM, exe boyutu, derleme süresi (egui ile karşılaştır → `DURUM.md > Maliyet`).
Çıkış ölçütü: yukarıdakilerden **hiçbiri** "yapılamıyor" çıkmaz; çıkarsa ya kendi bileşenimizle
çözülür ya da geçiş durdurulur (egui'de kalınır, bu branch silinir). Lisans notu eklenir.

### S1 — Mantığı egui'den ayır · Durum: **S1a bitti**, S1b kaldı
egui sürümü çalışır kalır; yalnızca refactor. `app.rs`'ten çıkacaklar (yeni egui'siz modül, ör. `ui_state/`):
- Diyalog durumları: `AddText`, `EditObjectState`, `ColorState`, `SettingsState` + `apply_settings`,
  `PageDialog`, `PrintDialog` içindeki hesap/doğrulama, `Answer`/`CloseTarget` akışı (`answer_unsaved`).
- `perform(Action)` içindeki karar mantığı (`enabled`, `open_dialog`, `save_outcome`, kapatma,
  parola sırası) — çizimden bağımsız bir `Controller`'a.
- Kısayol eşlemesi: `Chord` ↔ tuş (`gui_key`/`modifiers` egui'ye özgü kalır; eşleme tablosu Slint için ayrı).
- `PageView` içinden saf kısımlar (etkileşim durum makinesi: sürükle/boyutla/seçim kutusu) ayrılır;
  egui'ye yalnızca "fare olayı → durum" ve "durum → çizgi" katmanı kalır.
- `theme.rs`: `Palette/Metrics/Rgb` zaten saf; `apply/paint/bar_style` egui ucunda kalır.
Çıkış: testler aynen yeşil (+ ayrılan mantık için pencere-siz testler), egui davranışı değişmedi.
Bu aşama başlı başına değerli: egui'de de kalsak kod temizlenir.

### S2 — Slint kabuğu · Durum: bitti
`pdftouch-slint` ikilisi: `build.rs` (`slint-build` + mevcut `winresource`), ana pencere,
tema (açık/koyu `Palette` → Slint `global`), menü çubuğu + iki araç çubuğu + durum çubuğu
(hepsi `Action` listesinden), dosya aç/kaydet (`rfd`), çoklu belge durumu, pencere boyutunun
saklanması, komut satırı argümanları ("ile aç"), kapatırken kaydedilmemiş belge sorusu.
Çıkış: belge açılır/kaydedilir; `tests/actions.rs` Slint ucu için de "her Ready komut bir
yere bağlı" denetimi (menü modeli ↔ `Action`).

### S3 — Sekmeler ve sayfa görünümü · Durum: yarı (bkz. "S3 durumu")
En riskli aşama. Sekme şeridi (yatay/dikey, ayardan), sayfa bitmap'i (`page_version`
önbellek anahtarı **aynen**, 4. değişmez), zoom/sığdır, seçim, taşıma, tutamaçla boyutlandırma,
ekleme araçları (metin/çizgi/dikdörtgen), sağ tık menüsü, çift tık → Edit Object.
Kaydırma: önce tek sayfa (egui ile eşdeğer), sonra **sürekli kaydırma** (egui'de "hazır
kütüphane yok" diye ertelenmişti; Slint `Flickable` ile mümkün olabilir — S0 sonucuna bağlı).
Çıkış: `tests/pageview.rs` karşılığı (gerçek PDFium ile fare akışı) Slint modelinde geçer; 1. ve 2.
değişmez (nesne sırası, tek noktalı yol) yeniden doğrulanır.

### S4 — Paneller · Durum: bitti (bkz. "S4 durumu")
Küçük resimler (F3) ve özellik ağacı (F4): sürüklenebilir ayırıcı, satır düzenleme, seçim.
Çıkış: `tests/panels.rs` karşılığı.

### S5 — Diyaloglar · Durum: bitti (bkz. "S5 durumu"; About/Shortcuts düz bildirim)
Unsaved, About (FatCow atfı!), Shortcuts, Password, Settings, Color, Add Text, Edit Object,
Page diyalogları (sil, döndür, taşı, içe/dışa aktar, yerleşim, yeni sayfa), Print +
Print Setup & Preview (önizleme = `Image`), yazdırma ilerlemesi. Modal davranış ve odak
Slint'in `Dialog`/`PopupWindow` yetenekleriyle S0'da doğrulanan biçimde.
Çıkış: her diyalog tek geri alma adımı davranışını korur (B4/3 testleri).

### S6 — Pano, sürükle-bırak, kısayollar, cila · Durum: başladı (2026-10-24)
Yapıldı: dosya sürükle-bırak (winit `DroppedFile` → `Controller::drop_files`), Find/Go to Page kutularına odak (`focus-find`/`focus-page`). Pano/kısayol/tam ekran zaten bağlıydı. **Gözle denenmedi** (bırakma ve odak gerçek fareyle/klavyeyle bakılmalı). Kalan: hover/pasif durumlar, ikon tonlama, yüksek DPI, erişilebilirlik adları.
Pano tuşları (`keys.rs` + `sysclip.rs`, "yapıştırma sırası: PDFTouch nesneleri > görüntü > metin"),
dosya sürükle-bırak, arama kutusu (+ Regex), Ctrl+G/Ctrl+F odak, tam ekran, kısayol tablosu,
hover/pasif durumlar, ikon temaya göre tonlama (`Pixels::lifted`), yüksek DPI, erişilebilirlik adları.

### S7 — Kesme ve temizlik · Durum: yok
- Eşitlik listesi (aşağıda) tamamen işaretli.
- egui ikilisi, `eframe` bağımlılığı, egui'li kod ve testler silinir; `pdftouch-slint` → `pdftouch`.
- `tests/layers.rs`: `slint`, `slint-build`, `i-slint-*` → `CONFINED` (seviye 4); `eframe/egui/winit/wgpu/glow` kalır (artık kimse kullanmamalı).
- **AGENTS.md güncellemesi** (kullanıcı kararı 2): "Arayüz: saf Rust — Slint (`.slint` + Rust), dosya
  diyalogları `rfd`"; katman tablosu L4 satırı; "L4'ün içinde `app.rs` egui bilir" cümleleri; `lib.rs` belge yorumu.
- `DURUM.md`: aşama satırı, Maliyet satırı (satır, derleme süresi, exe boyutu, RAM — egui'ye karşı), Bilinen sapmalar.
- `Derle.bat` baştan sona, program elle denenir, `main`'e birleştirme **kullanıcı onayıyla**.

## Eşitlik listesi (S7 öncesi hepsi işaretli olmalı)

Foxit menü sırası ve tüm `Ready` komutlar · View/Edit kipi · çoklu belge + sekmeler (yatay/dikey) ·
zoom/sığdır/tam ekran · nesne seçme/taşıma/boyutlandırma/sil/öne-arkaya/renk/opaklık · metin,
çizgi, dikdörtgen, görüntü ekleme (dosya, pano) · sayfa işlemleri · geri al/yinele · küçük resimler ·
özellik ağacı · arama (+Regex) · pano (nesne/metin/görüntü) · yazdırma ve önizleme · ayarlar
(Explorer girdisi, PDF görüntüleyici, sekme yerleşimi) · parola · sürükle-bırak · açık/koyu tema ·
pencere boyutunun saklanması · exe ikonu · Help > About/Shortcuts.

## Riskler

| Risk | Önlem |
|---|---|
| Sayfa görünümü Slint'te yavaş/zor (bitmap + üst katman) | S0'da ölçülür; kötüyse geçiş durur |
| `MenuBar` simge/dinamik öğe desteği yetersiz | Kendi `PopupWindow` menümüz (veri yine `menu.rs`) |
| Kendi çizilen başlık çubuğu (sürükleme, kenar boyutlandırma) | Yerel başlık çubuğuna dön (karar aşağıda) |
| Lisans (GPLv3 / royalty-free masaüstü / ticari) | S0 notu; dağıtım düşünülüyorsa seçim yapılır, About'a atıf |
| Derleme süresi/exe boyutu artar | S0'da ölçülüp `DURUM.md > Maliyet`'e yazılır |
| Yeni bağımlılık indirme (`slint`) | Kullanıcı bu geçişi istedi; yalnızca crates.io, başka klasör/site yok |
| Egui'li testlerin kaybı | Mantık S1'de pencere-siz testlere taşınır; yalnız çizim testleri yeniden yazılır |

## Kullanıcıdan beklenen kararlar

1. **Başlık çubuğu**: yerel Windows başlık çubuğu (öneri: basit, sağlam; sekmeler altında ayrı satır)
   mı, şimdiki gibi kendi çizdiğimiz (sekmeler başlıkta) mı?
2. **Lisans**: Slint'in GPLv3 / royalty-free masaüstü lisansı arasında seçim (S0 sonunda).
3. S0 sonunda go/no-go onayı.

## S0 karar notu (2026-10-23)

Deneme scratchpad'de (projeye girmedi): Slint 1.18.1, yerel başlık çubuğu, `MenuBar`, sekme
şeridi, `ScrollView` içinde 1240×1754 `Image`, üstünde sürüklenen seçim kutusu, `LineEdit`.

| Ölçü | software | femtovg (GPU) |
|---|---|---|
| exe (release) | 13,5 MB | 13,0 MB |
| pencere kurulumu (Rust tarafı) | 27 ms | 187 ms |
| boş pencere RAM | ~33 MB | — |
| soğuk derleme (bağımlılıklarla) | 8 dk 46 sn | 8 dk 22 sn |

Karşılaştırma: egui exe'si 11,0 MB. **Renderer önerisi: software** — PDFium zaten bitmap
veriyor, GPU gerekmiyor, açılış hızlı, GPU sürücü sorunu yok.

Doğrulananlar: derleniyor ve açılıyor; yerel Windows başlığı + yerel görünümlü menü çubuğu
(File, View); `MenuBar` içinde `for` ile **dinamik** öğeler (Recent) ve `enabled:` derleniyor;
sekme şeridi ve kaydırılabilir `Image` çiziliyor; seçim kutusu üst katman olarak çiziliyor.

**Doğrulanmadı (elle denenmeli, S2/S3'te ilk iş):** fare sürükleme ve Ctrl+tekerlek hissi,
kaydırma akıcılığı, Türkçe klavye/IME, menü öğesinde simge ve kısayol yazısı, `PopupWindow`/
modal diyalog odağı, yüksek DPI, koyu tema. Bunlardan biri olmazsa kendi bileşenimiz yazılır
(veri yine `menu.rs`'te); geçişi durduracak sert engel şimdilik görülmedi.

**Karar önerisi: GO**, renderer = software. Lisans seçimi kullanıcıda.
