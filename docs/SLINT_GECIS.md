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
  ok (`ToolItem.menu`), tıklanınca Recent Files listesi; 600 ms bekleyince de açılır (Python
  `HOVER_MENU_DELAY`). Ctrl+F, Edit kipinde seçili tek satırlık metin nesnesinin metnini arar
  (Python `show_find`, `Shell::find_seed`). Arama Python'la karşılaştırıldı
  (`tools/karsilastir_arama.py`, Türkçe i ve `a|ab` sözcük sınırı düzeltildi).
- **Gözle denendi (2026-10-25):** bul çubuğu + seçenekleri, Esc, koyu tema (başlık, sekme, menü,
  ikonlar, özellik listesi, bul çubuğu), özellik grubu daraltma + oklar, dönüşümlü satırlar;
  Ctrl+Tab, dikey sekme, Ctrl+F'nin seçili metni alması (çubuk zaten açıksa almaz, Python gibi),
  büyüt/geri al düğmesi. Bu turda düzeltilen: dikey sekmede başlıkta "PDF Touch+" iki kezdi;
  birlikte açılan belgelerden yalnızca sonuncusu genişliğe sığıyordu (`OpenDoc::fitted`);
  sığdırma sekme/panel yerleşmeden hesaplanıyordu (dikey sekmede sayfa taşıyordu); kayıtlı
  pencere boyutu çalışma alanına kırpılıyor (`WindowState::fit_into`, geri alınca ekrandan taşıyordu).

## Kalan işler (kolaydan zora)

1. ~~Pencerede gözle deneme turu~~ **bitti (2026-10-25, beşinci oturum)**: (a) Explorer'dan
   sürükle-bırak (OLE `DoDragDrop`) belgeyi açıyor; (b) önizlemede sürükleme (Auto-Center kapalı)
   sayfayı kâğıt içinde kenetleyerek taşıyor, Position X/Y güncelleniyor; (c) "Microsoft Print to
   PDF" ile gerçek yazdırma: tek sayfa, A4, sürüklenen konumda; (d) snap sağ/sol/geri ve Win+Up/Down
   (`SendInput` ile tutarlı; başlığı sağ kenara sürüklemek de oturtuyor). Bu turda düzeltilen: kayıt
   yokken ilk pencere Windows'un yerinde açılıp görev çubuğunun altına taşıyordu (artık Python'un
   1280×860'ı çalışma alanına kırpılır, `WindowState::FIRST`); "Printed 1 sheets." → "1 sheet".
2. **Yüksek DPI:** küçük resimler artık ekran ölçeğinde çiziliyor (`StripState::set_density`,
   `Shell::thumbnail_at`; 2026-10-25, testli, pencerede gözle denenmedi). Gizli öğenin yer kaplaması
   (`visible: false` ama `width` duruyor) başka yerde varsa `width: 0` düzeltmesi.
3. **Görsel kalanlar (Python ölçütü):** durum çubuğu kutularının biçimi (Slint `LineEdit`),
   başlık sekmelerinde klavye gezintisi, diyalogların Fusion görünümüyle karşılaştırılması.
   Segoe UI'da olmayan karakterler (▸ ▾ gibi) Slint software renderer'da **hiç çizilmez**: ok
   gerekiyorsa `Path` kullan (özellik ağacındakiler düzeltildi; başka yerde kaldıysa bakılmalı).
4. **Bilinen Slint kısıtları (sapma):** seçili nesne çizgisi kesikli değil (`Rectangle` kesik kenar
   bilmez); sekme sürükle-sırala yok (egui'de de yoktu).
5. **S7 kesme:** eşitlik listesi tamamsa egui ikilisi, `eframe` ve egui'li kod/testler silinir;
   `pdftouch-slint` → `pdftouch`; AGENTS.md (kullanıcı kararı 2, L4 satırı, "`app.rs` egui bilir"
   cümleleri), `lib.rs` belge yorumu; `DURUM.md` Maliyet (satır, derleme süresi, exe, RAM);
   `Derle.bat` baştan sona, program elle denenir; `main`'e birleştirme **kullanıcı onayıyla**.

**Devir notu (2026-10-25 gece, dördüncü oturum):** Kalan iş 1'in kalanı — kodla üretilen 60
sayfalık deneme PDF'i ile `PrintWindow`/`SetCursorPos`/`keybd_event` tabanlı bir pencere deneme
aracı yazıldı (scratchpad, oturuma özel). Doğrulananlar: küçült/geri yükle; kenardan boyutlandırma
(`MoveWindow`, düzen doğru tepki veriyor, menü dar genişlikte düzgün kırpılıyor); **başlığa çift
tıkla büyüt/geri yükle artık güvenilir** — önceki not ("senkron tıkla güvenilmez") pencere önce
`SW_RESTORE` ile düzgün geri yüklenip odak verilmeden denendiği için yanlış çıkmış; bu turda
restore + `SetForegroundWindow` sonrası çift tık iki yönde de (büyüt / eski boyut-konuma dön)
doğru çalıştı; Windows snap (Win+Sol) OS seviyesinde çalışıyor (pencere çerçevesiz ama
`WS_THICKFRAME` doğru tanınıyor); Win+Sağ sentetik `keybd_event` ile tutarsız sonuç verdi (iki
denemede de pencere taşınmadı) — bu olasılıkla sentetik klavye girdisinin DWM snap durum
makinesiyle zamanlama sorunu, uygulama hatası değil, **elle doğrulanmalı**; Go to Page (Ctrl+G)
durum çubuğu kutusunu odaklıyor ve sayfaya gidiyor; Open düğmesi hover'ı (600 ms) Recent Files
listesini doğru açıyor.
**Önemli bulgu:** Recent Files listesi gerçek kullanıcı ayarlarını okuyor/yazıyor (izole değil);
hover ekran görüntüsünde kullanıcının gerçek son dosya adları (kişisel veri dahil) göründü —
görüntü hemen silindi, sohbete yalnızca sorunun kendisi bildirildi. **Sonraki ajanlar: pencere
deneme turunda Open düğmesine 600 ms'den uzun hover yapmayın / ekran görüntüsü alıyorsanız önce
Esc ile kapatın**, Recent Files içeriğini ekrana basmayın. (Beşinci oturumda çözüldü: program
`LOCALAPPDATA` scratchpad'e çevrilerek açılır, ayarlar izole olur — aşağıdaki araç bölümü.)

**Önceki devir notu (ikinci 60 dk'lık oturum):** `12a3f73` Open bekleme listesi,
`750df90` arama karşılaştırması + Türkçe i + sözcük sınırı, `8d73e09` ağaç okları + koyu "No
matches", son commit Ctrl+F seçili metin. Yeni agent için önerilen sıra:
1. ~~Kalan iş 1~~ (bitti, beşinci oturum). Pencere deneme aracı aşağıda; ipucu: menüler ayrı OS
   penceresi, `Get-Process ... MainWindowHandle` menü açıkken menüyü döndürür (menüyü klavyeyle
   gez: `{UP}{RIGHT}{DOWN}{ENTER}`; View menüsünün son alt menüsü Theme: Light, Dark).
2. Kalan iş 2 (yüksek DPI gözle) ve 3 (görsel kalanlar).
3. Bul çubuğu ayrıntısı: Esc yalnızca bul çubuğu kutusu odaktayken kapatır (Python da öyle);
   "Whole words" vb. seçenekler program kapanınca unutulur (Python'da da saklanmıyor mu bakılmadı).
4. egui'de ayrı bul çubuğu yok; S7'de egui silineceği için yapılmaz. Sonra S7 (kullanıcı onayıyla).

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
- Program `$env:LOCALAPPDATA = "<scratchpad>\lad"` ile başlatılır: ayarlar ve Recent Files
  kullanıcınınkinden ayrı kalır (kişisel veri ekrana gelmez, ilk açılış da denenebilir).
- Sürükle-bırak: betikte bir WinForms penceresi `MouseDown`'da `DoDragDrop(FileDropList)` çağırır,
  ayrı bir runspace `SetCursorPos` + `mouse_event` ile basıp uygulamaya taşır ve bırakır.
- Snap: `keybd_event` yerine `SendInput` (Win + ok, genişletilmiş bayrak). Snap Assist açılınca
  sonraki tuşu yutar: her adımdan sonra Esc + `SetForegroundWindow`. Makinede iki ekran var
  (ikincisi solda, -1920): sağ yarıda Win+Sağ pencereyi öteki ekrana geçirir.
- Gerçek yazdırma: varsayılan yazıcı "Microsoft Print to PDF"; açılan "Save Print Output As"
  penceresinin ekran görüntüsü alınmaz, Alt+N ile scratchpad yolu yazılıp Enter.
- Deneme PDF'i kodla üretilir (ör. 60 sayfa, sayfa no + mavi çubuk); kişisel veri kullanılmaz.
- Python'la yan yana bakmak için: `pythonw -m pdfedit a.pdf` (çalışma dizini `Phyton\PDFTouch\src`,
  `PYTHONDONTWRITEBYTECODE=1`).
- Denemeden sonra açılan pencereler kapatılır.

## Ölçüm

S0: software renderer exe 13,5 MB, pencere kurulumu 27 ms, boş pencere ~33 MB RAM. Güncel değerler
`DURUM.md > Maliyet`'te.
