# DURUM — nerede kaldık (2026-10-21, B8 paketleme bitti; tüm aşamalar kapandı)

**Yeni oturuma yazılacak tek cümle:** «`docs/DURUM.md`'yi oku ve "Sıradaki adımlar"daki ilk
bitmemiş işten devam et.» (`.claude/CLAUDE.md` `AGENTS.md`'yi kendiliğinden yükler; kök dizinde
`README.md` yok ve AGENTS.md kuralı gereği eklenmez.) Okuma sırası:
**AGENTS.md** (kurallar, öncelik sırası, katmanlar, 7 değişmez; `.claude/CLAUDE.md` ona
işaret eder) → **bu dosya** (durum + açık kalemler)
→ **RUST_GECIS.md** (kalan aşamaların şartnamesi) → **tools/README.md** (doğrulama).
Paralel agent'lara verilebilecek küçük işler ve tarifleri: **avare.md** (AV-8…AV-17).

`docs/` yalnızca bu üç dosyayı tutar (+ iş panosu `avare.md`). 2026-10-18'de
`SONRAKI_OTURUM.md`, `AVARE_ISLER.md`, `TEST_ENVANTERI.md` ve `YAPILACAKLAR.md` bu
dosyaya katlanıp silindi; `RUST_GECIS.md`'den de biten aşamaların şartnamesi çıkarıldı.
Eski halleri `git log`'da. Biten işin anlatısı burada **tek satır**; ayrıntısı commit
mesajında ve testlerde.

## Tek paragrafta

Python/PySide6 PDF nesne düzenleyicisinin (`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch`,
~7.900 satır) Rust'a yeniden yazımı. Qt'siz çekirdek (lexer, interpreter, editor, fonts,
objinfo, truetype, insert, clipboard) **bitti** — A4 kapandı, hepsinin Python sürümüyle
davranış olarak birebir aynı olduğu karşılaştırmayla kanıtlandı. A5 ölçümü bitti; Yol B
başladı: **B0/1** nesne modelini `lopdf` üzerinden bağladı, **B0/2a** font gömmeyi
kapattı, **B0/3** belge katmanını (sayfa işlemleri, geri alma, sürüm sayaçları,
kaydetme) getirdi, **B0/4** ile de PDFium render'ı bağlandı — **B0 kapandı** (B0/2b
görüntü çözme B4/4'te, kullanıcının seçtiği dar kapsamla — yalnızca PNG + JPEG — yapıldı). **B1** ile arayüz kabuğu geldi:
`eframe`/`egui` penceresi, Foxit menü sırası, iki araç çubuğu, durum çubuğu, çoklu belge
ve gerçekten çalışan dosya/sayfa komutları. **B2** ile sayfanın kendisi geldi: PDFium
bitmap'i, zoom, seçim, taşıma ve tutamaçla boyutlandırma. **B4** düzenlemeyi getirdi (ekleme
araçları, nesne düzenleme, sayfa diyalogları), **B7** panoyu (nesne kopyala/kes/yapıştır, düz
metin, Python ile aynı pano biçimi), **B3** soldaki iki paneli (küçük resimler, özellik ağacı),
**B5** ayarları, **B6** yazdırmayı (GDI/winspool, Print ve Print Setup penceresi).
**579 test** geçiyor (2026-10-21) ve
**çalıştırılabilir bir program var** (`target/release/pdftouch.exe`). Python sürümü
çalışan yedek olarak duruyor ve **değiştirilmiyor** (tek istisna: istenerek eklenen rapor
dosyası, aşağıda).

## Kullanıcı kararları (tartışmaya kapalı)

1. Rust kodu **ayrı depoda** (`PDF Touch+`), Python projesi olduğu gibi kalır,
   yalnızca okunur. **A2 (PyO3 köprüsü) iptal.**
2. Arayüz **saf Rust**: `eframe` + `egui`, dosya diyalogları `rfd`.
3. **Aşamalı**: her aşama sonunda çalışan bir şey + yerel commit. Push yok.
4. **Tip güvenliği önemli**: string anahtar/sözlük yok, sabit küme → `enum`, çok değer
   → `struct`. Boş olabilen alan yığını yerine veri taşıyan `enum` varyantı.
5. Kullanıcı komut satırı kullanmak istemiyor: kökteki **`Derle.bat`** çift tıklanır.
6. Her şey tek seferde geçmek zorunda değil (2026-10-18): bir parça bilinçli olarak
   sonraya bırakılabilir — B0/2b böyle bekliyor.

## Aşama durumu

| Aşama | Durum | Commit | Doğrulama |
|---|---|---|---|
| A0 iskelet, lint'ler, `Derle.bat`, lokal git | **bitti** | `0d20414`, `788fc0c` | `Derle.bat` baştan sona denendi |
| A1 `lexer` (303 → 968 satır) | **bitti** | `5e5f883` | 3.863 vaka / 10.399 satır, 1 belgelenmiş sapma |
| A2 PyO3 köprüsü | **iptal** | — | kullanıcı kararı 2026-10-15 |
| A3 ön koşulları `matrix`, `kinds`, `fonts` (veri kısmı) | **bitti** | `788fc0c`, `121b61c` | yorumlayıcı karşılaştırmasıyla |
| A3/1 `interpreter` (244 satır) | **bitti** | `121b61c` | 4.069 vaka / 14.046 satır, **fark yok** |
| A3/2 `editor` (331 satır) | **bitti** | `f12911e` | 1.100 senaryo, **bayt birebir** |
| A4/1 `fonts` kalanı + `encodings` | **bitti** | `498f3e2` | 1.404 vaka / 24.588 satır, 1 sapma |
| A4/2 `objinfo` | **bitti** | `1223736` | 858 vaka, **fark yok** |
| A4/3 `truetype` | **bitti** | `7c067ca` | 46 font, **fark yok** |
| A4/4 `insert` | **bitti** | `b323081` | 1.560 ekleme, **bayt birebir** |
| A4/5 `clipboard` | **bitti** | `96cb360` | 198 vaka, **fark yok** — A4 kapandı |
| A5 ölçüm ve rapor | **bitti** | `cdd9461` | sentetik derlem; çözümleme 3,2×, düzenleme 9,1× |
| B0/1 nesne modeli (`pdftouch-pdf`) | **bitti** | `176e057` | 22 test; dosyalar testte kodla üretiliyor |
| B0/2a font gömme (`embed.rs`) | **bitti** | `e481a63` | `karsilastir_gomme.py`: 7 font + 11 vaka, 1 sapma |
| B0/2b görüntü çözme | **bitti (dar kapsam)** | `9471f88` | kullanıcı kararı 2026-10-20: yalnızca PNG + JPEG, yeni indirme yok; `imagedoc.py` yok |
| B0/3 belge katmanı (`pdftouch-doc`) | **bitti** | `660c03d` | `karsilastir_belge.py`: 17 vaka / 633 satır, 1 sapma |
| B0/4a tek sayfalık PDF | **bitti** | `0931546` | `single_page`: kaplamanın saf yarısı, 9 test |
| B0/4b PDFium (`pdftouch-pdfium`) | **bitti** | `e52fcc7` | 10 test + `karsilastir_render.py`: 14 vaka / 273 satır, **fark yok** |
| B1 arayüz kabuğu (`pdftouch-app`) | **bitti** | `029e42f` | 17 test; gerçek dosyada aç→kaydet→yeniden aç turu: 1 sayfa, 62 nesne, içerik akışları birebir |
| B2 sayfa görünümü | **bitti** | `1fd3a1b` | 17 geometri + 7 pencere-siz `egui` testi (gerçek PDFium ile fare akışı); sürekli kaydırma **yok** (aşağıda) |
| B2+ görünüm cilası ve menü davranışı | **bitti** | `198c5d2` | 6 tema + 1 menü + 1 ikon testi; pencere gözle denendi (açık/koyu tema, menü hover'ı, düğme hover/pasif) |
| B4/1 ekleme araçları (Metin, Çizgi, Dikdörtgen) | **bitti** | `39892ab` | 7 shell + 3 pencere-siz sayfa testi; font listesi, eksik glif uyarısı, tek geri alma adımı |
| B4/2 nesne düzenleme (sil, öne/arkaya, renkler, Edit Object, sağ tık menüsü) | **bitti** | `91667f3` | 8 nesne + 1 çift tık testi; opaklık metinde iki `gs` (3. değişmez) |
| B4/3 sayfa diyalogları (sil, döndür, taşı, içe/dışa aktar, yerleşim, yeni sayfa) | **bitti** | `2aa7f0d` | 8 sayfa testi; hepsi tek geri alma adımı |
| B4/4 görüntü ekleme (dosyadan, panodan) + B0/2b | **bitti** | `9471f88` | 8 JPEG-başlık/yerleştirme + 15 PNG/DIB/XObject + 6 shell testi; PDFium ile gerçekten çizildiği pikselle denendi |
| B7 pano ve kabuk (kopyala/kes/yapıştır, düz metin, "ile aç") | **bitti** | `72181bd` | `clip.rs` küçük-PDF turu (kesik girdiyle), 6 pano testi, gerçek Windows panosu turu elle (`--ignored`) |
| B3 paneller (küçük resimler F3, özellik ağacı F4) | **bitti** | `eaab398` | 21 panel testi (aritmetik, satırlar, satır düzenleme, çizim); pencere gözle denendi (3 sayfalık örnek) |
| B5 ayarlar (depolama, `QSettings` devralma, Recent Files, Settings penceresi) | **bitti** | `ccfb1c9` | 10 ayar testi; gerçek kayıt defterinden devralma denendi (anahtar adları basıldı, değerler değil) |
| B6 yazdırma (`winprint`, `printjob`, `printdialog`) | **bitti** | `ba853a6` | 20 yazdırma testi; Microsoft Print to PDF'e dosya olarak gerçek iş basıldı; pencere gözle denendi |
| Resim belgesi (PNG/JPEG açma, PNG kaydetme, özellikler) | **bitti (kalan: Devir planı)** | (bu commit) | 8 resim belgesi testi; pencerede gözle denendi |
| B8 paketleme | **bitti** | (bu commit) | `Derle.bat` `target\dist\PDFTouch\` üretir (exe + `pdfium.dll` + `LICENSES\`, 19 dosya, 15,9 MB); oradan açılıp denendi |
| Avare AV-1…AV-7 | **bitti** | `ff3fcea`, `95faa1a` | `pdftouch-print`, `pdftouch-settings`, `pagerange`, ikon iskeleti |

Ön koşul olarak sırası dışında taşınanlar: `matrix`, `kinds` (yorumlayıcı bunlara
bağlıydı) ve `fonts`'un veri kısmı.

## B0/4 bitti — PDFium

`crates/pdftouch-pdfium` `pdftouch-doc`'un `Viewer` trait'ini dolduruyor
(`pdfium-render 0.9.4`, `pdfium_7881` + `thread_safe`, varsayılan özellikler kapalı):

- **Kaplama (overlay).** Tek sayfa düzenlemesi o sayfanın kendi tek sayfalık belgesinden
  gösterilir (`PdfFile::single_page`), öteki sayfalar ellerindeki bitmap'i korur —
  4. değişmez işler halde. Sayfa işlemi bütün kaplamaları atıp dosyayı yeniden yükletir.
  `MAX_OVERLAYS = 40`; üstüne çıkınca kaplama kurulmaz. Form alanlı sayfa ya da bozuk
  bir `/Annots` da kaplanamaz, tüm dosya yeniden yüklenir (Python'un geri çekilmesi).
- **`editable()` 1. değişmezi karşılaştırma olarak uygular**: yorumlayıcının türleri ile
  PDFium'un türleri aynı sırada aynı liste değilse sayfa salt okunur gösterilir.
- **`PageLayout`**: boyut, aygıt matrisi (PDFium'a 100× büyük aygıtta üç nokta sorularak,
  Python'un yaptığı gibi), nesne türleri ve sınırları. PDFium'un açamadığı sayfa
  `fallback_layout` ile sayfa sözlüğünden boyutlanır, beyaz ve salt okunur gösterilir.
- `vendor/pdfium.dll` kullanıcı kararıyla (2026-10-19) Python sürümünün dağıtım
  klasöründeki pypdfium2 5.13.0 ikilisinden kopyalandı (pdfium derlemesi 7999, internet
  yok); lisans metinleri `vendor/BUILD_LICENSES/`'ta, atıf Help > About'a girecek.
  Depoya girmez. DLL yoksa testler atlanıp geçer, derleme kırılmaz.

Doğrulama: `tools/karsilastir_render.py` + `examples/dump_render.rs` — 14 vakada
(karışık sayfa, miras kutu, kırpma, üç dönme açısı, dönme+kırpma, boş sayfa, tek noktalı
yol, 29 yol, yalnızca metin, form XObject, geçiş) her sayfanın boyutu, aygıt matrisi,
nesne türleri, sınırları ve düzenlenebilirliği **ham bit** karşılaştırıldı, ayrıca
düzenlemeden sonra kaplamadan gelen aynı değerler: 273 satır, **fark yok**.

## B1 bitti — arayüz kabuğu

`crates/pdftouch-app` (`eframe`/`egui 0.33`, `rfd 0.16`; ikili adı `pdftouch`). Pencerenin
`egui` bilmeyen yarısı ayrı modüllerde ve penceresiz test ediliyor:

- **`action.rs`** — her komut veri olarak: etiketi, ipucu, tuşları, FatCow ikon adı ve
  **hangi aşamada geldiği** (`Availability`). Menü, araç çubuğu ve Help > Shortcuts aynı
  listeden okunur, birbirinden sapamaz.
- **`menu.rs`** — menü çubuğu veri olarak: Foxit sırası (File, Edit, Object, Document,
  View, Filter, Window, Help) ve iki araç çubuğu satırı.
- **`shell.rs`** — açık belgeler, geçerli sayfa, durum satırı; sayfa işlemleri ve
  kaydetme. `PageFacts` 1. değişmezi karşılaştırma olarak gösterir.
- **`render.rs`** — `Render`: PDFium varsa o, `pdfium.dll` yoksa **kör** bir görüntüleyici
  (program yine açılır, sayfalar salt okunur görünür). Kitaplık süreç başına bir kez
  bağlanır, `'static` tutulur.
- **`app.rs`** — yalnızca burası `egui` biliyor: menüleri çizer, komutları yürütür.

**Bu aşamada gerçekten çalışanlar:** New, Open (rfd, çoklu seçim), Close, Close All,
Save, Save As, Exit, Undo/Redo, ilk/önceki/sonraki/son sayfa, Go to Page (durum
çubuğundaki kutu), Insert Page, Delete Page, Duplicate Page, Rotate Left/Right, Full
Screen, Shortcuts, About. Geri kalan menü girdileri **gri** ve ipucunda hangi aşamada
geleceğini söylüyor ("comes with stage B4") — boş vaat yok. Kaydedilmemiş belge varken
kapatma sorusu (Save / Don't save / Cancel) var; `Derle.bat`'ın "programdaki soruyu
yanıtlayın" akışı bunun üstüne kurulu.

B1'de orta alanda sayfa yerine belgenin künyesi duruyordu; B2 onu sayfanın kendisiyle
değiştirdi (künyedeki bilgiler `Shell::facts()`'te duruyor, B3'te özellikler paneline gider).

Doğrulama: 17 yeni test (8 menü/komut verisi, 9 kabuk) + şartnamenin risk tablosunun
istediği **gerçek dosyayla aç → kaydet → yeniden aç** turu: 1 sayfa, 62 nesne,
içerik akışları **bayt birebir** aynı (dosya hash'i değil — 8. sapma). Tur geçici bir
örnek programla yapıldı, kişisel veriden hiçbir şey ekrana basılmadı; dosya depoya
girmedi.

İkonlar: `assets/icons/` hâlâ boş (kullanıcı onayıyla gelecek), bu yüzden araç çubuğu
şimdilik **kısa metin** düğmeleriyle çiziliyor; her komutun FatCow dosya adı
`Action::icon()`'da hazır duruyor. Atıf `assets/icons/LICENSE.txt`'ten okunup Help >
About'ta gösteriliyor (`include_str!`, ikinci bir kopya yok).

## B2 bitti — sayfa görünümü

- **`view.rs`** (saf, `egui` yok; `tests/view.rs`, 17 test) — Python `PageView`'un
  Qt'siz aritmetiği: `object_rect`, `hits` (tolerans `2/zoom`, **küçük nesne önce**, eşitlikte
  üstteki), `band_hits`, `Handle` (8 tutamaç, `enum`), `handle_at` (yassı kutuda kenar
  tutamaçları atlanır), `resize_scale` (en az 2 px, Shift oranı korur), `resized_rect`,
  `resize_matrix` (`dev · ölçek · dev⁻¹`), `drag_offset` (Shift tek eksen), zoom adımları ve
  Fit hesabı. Değerleri elle çıkarıldı; Python ile **ham bit** karşılaştırması (AV-16'nın
  betiği) henüz yok.
- **`pageview.rs`** — PDFium bitmap'i `egui` dokusu (anahtar: belge, `page_version`, sayfa,
  zoom, ppp — 4. değişmez), seçim kutuları, tutamaçlar, taşıma/boyutlandırma hayaleti,
  lastik bant, imleç şekilleri, ok tuşlarıyla itme (Shift: 10 pt), Ctrl+tekerlek zoom.
  Doku kenarı ekran kartının sınırını aşarsa sayfa daha küçük çizilip gerilir.
- **`shell.rs`** — belge başına zoom ve seçim (sayfa değişince/sayfa işleminde/geri almada
  temizlenir), Filter kümesi, `move_selection` / `resize_object` (**tek geri alma adımı**,
  çok nesnede de), Tab ile nesne gezme.
- Komutlar: Zoom In/Out/Actual/Fit Width/Fit Page, Select All, Next/Previous Object,
  Deselect, Filter (işaretli), Make All Selectable; durum çubuğunda yüzde düğmesi.
- **`pdftouch-pdfium::load_library`** artık `vendor/`'u program klasöründen **yukarı doğru**
  da arıyor. Bu, bir buluşa yol açtı: testler `vendor/pdfium.dll`'i **hiç bulamıyordu**,
  yani PDFium'lu testler B0/4'ten beri sessizce **atlanıp geçiyordu**. Bulunur bulunmaz bir
  test gerçekten kırıldı (`past_the_overlay_cap…` yanlış bir varsayım içeriyordu: sınır
  aşılınca dosya yeniden yüklenir, sonraki sayfalar yine kaplama alır) — test düzeltildi.
- **Pencere açmadan sınama:** `tests/pageview.rs` bir `egui::Context`'i kare kare
  koşturuyor ve gerçek fare olaylarını (tıkla, sürükle, bant, Shift, ok tuşu) gerçek
  PDFium üzerinde veriyor. İlk koşuda doku-boyutu çökmesini (2048 sınırı) ve Shift'in
  `RawInput.modifiers`'tan okunduğunu bu yakaladı.

**B2'de yapılmayan** (bilinçli; kapsam daraltıldı, kullanıcıya söylendi):

- **Sürekli kaydırma** (`PageStrip`, onay kutusu gri) ve zoom'da imlecin altındaki noktayı
  koruma. Şu an tek sayfa gösteriliyor; sayfalar arası geçiş ilk/önceki/sonraki ile. AV-17
  (şerit aritmetiği) bunun saf yarısı; B3 küçük resimleriyle birlikte ele alınmalı.
- Eklem araçları (Text/Line/Rectangle), çift tıkla metin düzenleme, sağ tık menüsü: B4.
- Pencereyi gözle sınamak (renkler, hayalet opaklığı, imleçler) — yalnızca davranış
  testleri var; ilk gerçek çalıştırmada göze bakılmalı.

## B3 bitti — paneller

- **`thumbs.rs`** (saf; `tests/panels.rs`) — küçük resim aritmetiği: `fit` (en uzun kenar 96 px,
  en az 1 px), `visible_rows`, `offset_to_show`. **`shell/props.rs`** (saf) — özellik satırları
  veri olarak: `Prop` (düzenlenebilir satır), `Edit` (nasıl), `Value`, `Row`, `Group`;
  `Shell::properties()` (hiçbiri seçili değil: Document + Page; bir nesne: Object, Position and
  transform, Image, Text, Appearance; çok nesne: Selection) ve `Shell::set_property()` (değişmeyen
  değer geri alma adımı değildir; saçma değer cümleyle reddedilir). Geometri Python'la aynı:
  `geometry_change` = `m⁻¹ · compose(değişmiş parçalar)`; sıfır ölçek ve 90° eğim reddedilir.
- **`panels.rs`** (`egui`) — `Thumbnails` (`show_rows`; kare başına en çok 3 küçük resim çizilir,
  anahtar `(belge, page_version)` — 4. değişmez; geçerli sayfa görünür kalacak şekilde kayar) ve
  `Properties` (`CollapsingHeader` grupları, çift tıkla satır düzenleme, Enter/odak kaybı uygular,
  Esc bırakır; seçim ya da sayfa değişince yarım kalan düzenleme atılır). Renk satırı çift tıkla
  mevcut renk penceresini açar (`FillColor`/`StrokeColor`). View > Property List (F4) ve Page
  Thumbnails (F3) işaretli komut; ikisi de açık başlar.
- Python'dan **sapmalar (bilinçli, küçük):** döndürme/metin kipi/font listesi satırı çift tık
  istemeden doğrudan açılır kutu; çift tık nesnede Edit Object penceresini açar (Python'da panelde
  Text satırını), spin düğmesi okları yok (yazılan sayı Enter ya da odak kaybıyla uygulanır).

**B3'te yapılmayan:** sürekli kaydırma (`PageStrip`, AV-17'nin geri kalanı), "Image file" grubu (`imagedoc.py` yok),
panel görünürlüğünün kalıcılığı (yalnızca küçük resim paneli kalıcı; özellik paneli Python'da da değil), küçük resim sürükle-bırak yok (Python'da da yok).

## B5 bitti — ayarlar

- **`store.rs`** (egui yok; `tests/settings.rs`) — `Store`: `%LOCALAPPDATA%\PDFTouch\settings.txt`,
  satır başına bir ayar (`ad<TAB>değer<TAB>değer…`, kaçışlı), geçici dosyaya yazıp yeniden
  adlandırma, bozuk dosya = boş depo, yazılamayan dosya sessiz (ayar hiçbir zaman çökme nedeni
  değil). Anahtar adları `pdftouch-settings`'ten (`Setting`'e `Theme` ve `Window` eklendi — Python'da
  yok). İlk çalışmada dosya yoksa `reg query HKCU\Software\PDFTouch\PDFTouch` çıktısından Python'un
  **ortak** ayarları devralınır: Recent, LastDir, HiddenKinds, Thumbnails, Continuous (Qt'nin ikili
  `geometry`/`splitter4`/`addText` değerleri okunamaz, alınmaz; `print/*` B6'nın işi).
- **`shell/prefs.rs`** — `Shell::with_store`; açılan/kaydedilen dosya `remember` ile son klasör +
  Recent (en çok 10, tekrarsız, olmayan dosya listelenmez); Filter ve son Add Text stili anında yazılır.
  Dosya pencereleri son klasörde açılır.
- **Arayüz:** File > Recent Files alt menüsü (`Action::OpenRecent(n)` + `ClearRecent`), File >
  Settings penceresi (Explorer "Edit with PDF Touch+" onay kutusu, `shellreg` + `reg.exe`),
  tema, küçük resim paneli ve pencere boyutu/büyütülmüş durumu kalıcı.
- **Bilinçli sınır:** Settings penceresi yalnızca Explorer kutusunu taşıyor (Python'daki gibi).
  Geliştirme sürümünde (`target\debug`) kutu o exe'yi kaydeder. Pencere konumu saklanmıyor, yalnızca boyut.
- **Gözle denendi:** Python'un `thumbnails=false` değeri devralındı ve küçük resim paneli kapalı
  açıldı. Settings penceresine ve Recent alt menüsüne pencerede elle tıklanmadı (yalnızca
  davranış testleri).

## B6 bitti — yazdırma

- **`winprint.rs`** (tek `unsafe` yeri; windows-sys 0.61, yeni crate yok) — `printers()`, `default_printer()`,
  `caps()` (kağıt, basılabilir alan, dpi — pt, kağıdın sol üstünden), `driver_dialog()` (sürücünün kendi
  penceresi: `DocumentPropertiesW`), `Job` (`StartDocW`/`StretchDIBits`/`EndDoc`; düşerse `AbortDoc`).
  Python Qt'nin `QPrinter`'ını `DEVMODE`'u Qt'ye çevirerek kullanıyordu; Rust **DEVMODE'u olduğu gibi
  `CreateDCW`'ye verir**, yani sürücünün her ayarı (çift taraflı, tepsi, kalite…) geçerli kalır.
- **`printjob.rs`** (egui ve pencere yok) — `DevMode` (ham baytlar, yalnızca ortak alanlar okunur),
  `Raster` (sayfa pikselleri, 90° döndürme, GDI için BGR + 4 bayta doldurulmuş satır), `Scaling`,
  `PrintForm` (formun tipli hali; ayar anahtarları Python'la aynı yazımla `FIT/NONE/SHRINK/yüzde`),
  `PrintRun` (iş **kare başına bir sayfa** basılır; ilerleme penceresi ve İptal çalışır).
- **`printdialog.rs`** — Print ve Print Setup & Preview: yazıcı + Properties, aralık, alt küme, kopya/harmanlama,
  ölçek (liste + yazılan yüzde), sayfa/yaprak, döndürme, otomatik döndür/ortala, konum (önizlemede sürüklenir),
  Print What; milimetre ölçülü önizleme (gerçek PDFium görüntüsüyle, `(belge, page_version)` anahtarlı).
  Yaprak aritmetiği `pdftouch-print`'in.
- **Sınırlar:** bir sayfa en çok 64 milyon piksel (`MAX_PIXELS`, daha büyükse çözünürlük düşer);
  PDFium yoksa Print "pdfium.dll yok" der. Kopyaları sürücüye bırakmaz, program kendisi dizer (`DEVMODE` kopya = 1).
- **Python'dan sapmalar (küçük):** Status/Type satırları yok; "Image" (görüntü dosyası dpi) grubu yok
  (`imagedoc.py` yok); `PrintOptions::dpi` formda sunulmuyor (otomatik: aygıt dpi'ı, en çok 300).

## Sıradaki adımlar

B0 kapandığı için sıra Yol B'nin arayüz yarısına geçti. Aşağıdaki sıra **ana oturumun**
yol haritası; "avare" yazanlar paralel bir agent'a verilebilir ve `docs/avare.md`'de
tarifleri duruyor (bir iş alınırken o dosyadaki satır `alındı` yapılıp commit edilir).

| # | Adım | Kim | Not |
|---|---|---|---|
| 1 | ~~B3 — paneller~~ | **bitti** | küçük resimler + özellik ağacı; sürekli kaydırma yapılmadı (aşağıda). |
| 2 | ~~B4~~ | **bitti** | B4/1–4. |
| 3 | ~~B5 — ayarlar~~ | **bitti** | `store.rs`, `shell/prefs.rs`, Settings penceresi (aşağıda). |
| 4 | ~~B6 — yazdırma~~ | **bitti** | GDI/winspool + Print/Print Setup penceresi (aşağıda). AV-9 (karşılaştırma betiği) hâlâ avare. |
| 5 | ~~B7~~ | **bitti** (görüntü nesnesini panoya piksel koymak hariç) | Explorer menüsü onay kutusu Settings'te. |
| 6 | ~~B8 — paketleme~~ | **bitti** | dağıtım klasörü + boyut; exe'ye gömülü ikon yok (aşağıda). |
| — | Doğrulama betikleri: AV-8 (sayfa aralığı), AV-9 (yazdırma), AV-10 (ayarlar), AV-14 (tek sayfalık PDF), AV-15 (bitmap) | **avare** | hepsi bağımsız; güvenlik ağını kalınlaştırır. |
| — | AV-11 (doğrulama turu + tablo), AV-13 (belge/kod sayı tutarlılığı) | **avare** | bakım işleri, aşamaya bağlı değil. |

**Ana oturumun yapması daha iyi olanlar** B2–B8'in kendisi: `egui` kodu tek elden
çıkmalı (kabuk, görünüm ve paneller birbirinin tipine bağlı), aşama sonunda çalışan bir
program ve tek bir commit gerekiyor, bir de kullanıcıya sorulacak kararlar (B0/2b
çözücüsü, yeni bağımlılık) oradan geçiyor. Avare işler ya **saf aritmetik** (AV-16,
AV-17, AV-12) ya **karşılaştırma betiği** (AV-8…AV-10, AV-14, AV-15) ya da **belge
bakımı** (AV-11, AV-13) — hiçbiri arayüz tipine dokunmuyor.

**B0/2b'nin kararı (2026-10-20, kullanıcı):** `image` crate'i alınmadı. JPEG olduğu gibi
`DCTDecode` ile gömülür (başlığı `imagefile.rs` okur: boyut, bileşen, JFIF/EXIF çözünürlüğü,
EXIF yönü), PNG `png` crate'iyle çözülür (alfa → `/SMask`), pano bitmap'i (`CF_DIB`, 24/32 bit)
elle okunur. EXIF yönü piksel çevrilerek değil **yerleştirme matrisiyle** giderilir
(`imagefile::oriented`; Python pikseli çevirir, sonuç görüntüde aynı). BMP/GIF/TIFF/WebP,
CMYK ve 8 bit dışı JPEG, 24/32 bit dışı pano bitmap'i reddedilir; mesaj nedenini söyler.

## Devir planı (yeni agent için; 2026-10-21'de yazıldı, 9 kalemin 4'ü bitmişti)

Kolaydan zora. Biten: çökmeme borcu, Document grubunda PDF version/Encrypted, şifreli PDF (parola
penceresi), resim belgesinin açılması/kaydı/özellikleri. Her kalem ayrı commit; `Derle.bat` temiz
olmadan bitmiş sayılmaz (AGENTS.md "Bir aşama ne zaman bitti sayılır").

| # | İş | Zorluk | Ne yapılacak / dokunulacak yer |
|---|---|---|---|
| 1 | ~~Resim belgesi kalanları~~ | **bitti** (2026-10-21) | Print'te "As in the file (N dpi)" çözünürlük listesi (`PrintForm::{file_dpi, resolution}`), Explorer "Edit with" kaydı `.png/.jpg/.jpeg` için (BMP/GIF/TIFF/WebP açılamadığı için eklenmedi; görüntüleyici kaydı yalnızca `.pdf`). Open filtresi `app.rs`'te düz liste, ayrı test yok. |
| 2 | ~~Import Page(s) kaynak önizlemesi~~ | **bitti** (2026-10-21) | `Shell::source_preview` (kaynak ayrı `Document` olarak açılıp PDFium ile çizilir), `dialogs.rs` "Preview page" kutusu + sayfa başına doku önbelleği. Pencerede gözle denenmedi. |
| 3 | ~~Exe ikonu~~ | **bitti** (2026-10-21) | Kullanıcı internetten ikon seçmemi ve crate eklememi onayladı: FatCow `file_extension_pdf` (resmi 3.9.2 ICO arşivinden, 16+32 px) `assets/app/pdftouch.ico`; `crates/pdftouch-app/build.rs` `winresource` ile gömer (katman tablosuna eklendi). Exe'den çıkarılan ikon gözle denendi. |
| 4 | ~~Resim biçimleri~~ | **bitti** (2026-10-21) | Kullanıcı onayıyla `image 0.25` (yalnızca bmp, gif, tiff, webp, jpeg özellikleri; yalnızca `pdftouch-pdf`'te). BMP/GIF(ilk kare)/TIFF(ilk sayfa)/WebP ve CMYK-JPEG açılır (RGB piksele çevrilir); resim belgesi PNG ya da JPEG (kalite 95) olarak kaydedilir. |
| 5 | ~~Resim nesnesini piksel olarak panoya koymak~~ | **bitti** (2026-10-21) | Tek resim nesnesi kopyalanınca ham pikselleri de `CF_DIB` olarak panoya girer (`PdfiumViewer::object_pixels`, `sysclip::dib_of_rgb`; saydamlık beyaz üzerine yayılır). Resim belgesinde seçim yokken Copy tüm resmi koyar (`Shell::copy_picture`). Gerçek Windows panosuna elle denenmedi (testler bellek içi). |
| 6 | Sürekli kaydırma (`PageStrip`) | **ertelendi** (2026-10-21, kullanıcı kararı) | İnternet araştırması: egui + pdfium-render için hazır sürekli kaydırma kütüphanesi **yok** (yalnızca genel amaçlı `egui_virtual_list`; zoom'da nokta koruma, `page_version` doku anahtarı gibi yük bizde kalır). Kullanıcı "kütüphane yoksa şimdilik yapma" dedi. Aşağıdaki plan yeniden istenirse geçerli: |
| 6a | (eski not) | **zor** | AV-17 şerit aritmetiği (saf, `egui`siz) önce; sonra `pageview.rs`'te çok sayfalı çizim, doku önbelleği anahtarı `(belge, page_version, sayfa, zoom, ppp)` (4. değişmez), zoom'da imleç altı noktayı koruma, küçük resim paneliyle senkron. Onay kutusu (`Continuous` ayarı) şimdi gri. Python `ui/page_view.py`. Önce bir plan yaz, kullanıcıyla kapsamı konuş. |

**Sekme şeridi + View/Edit kipi + arama (2026-10-21, kullanıcı isteği; kod bitti, gözle denenmedi):**
`tabs.rs` (`TabsLayout` Horizontal/Vertical, `tab_width`, `shortened`), Settings > "Open documents" (ayar `tabs`),
`shell/find.rs` (`Mode`, `Find`, `Hit`), `PdfiumViewer::find` (PDFium metin araması, sayfa başına en çok 500, belge başına 5000),
`Action::{EditMode (F2), Find (Ctrl+F), FindNext (Ctrl+K), FindPrevious (Ctrl+Shift+K)}`, `Action::edits()`, `VIEW_BAR`.
Pencere **View kipinde açılır** (çıplak `Shell::new()` Edit'tedir: testler); View'da `facts().editable` yanlış → seçim/araç yok,
`Action::edits()` olan komutlar gri, araç çubuğu `VIEW_BAR`; Edit düğmesi (ilk düğme) Edit kipine geçirir. Arama kutusu iki kipte de
araç çubuğunda (Enter ara/sonraki, Shift+Enter önceki, `<` `>`), bulunanlar sayfada sarı, geçerli olan turuncu. Menü çubuğundaki belge
açılır listesi kalktı (yerini sekmeler aldı). Test: `tests/tabs.rs` (5) + `viewer.rs` arama testi.
**Kalan (sıradaki agent):** (1) pencerede gözle dene: sekme şeridi çok sayıda belgeyle (yatay kaydırma, dikey liste, orta tık/×
kapatma, kirli belge noktası), Settings radyo düğmeleri, View/Edit geçişi, arama vurgusu; (2) `PDF Touch+` başlık çubuğu görünümü
referans görüntüdeki gibi (sekmeler menü satırıyla aynı yükseklikte) cila; (3) Python'da arama yok → karşılaştırma betiği yok;
(4) arama: **Regex** onay kutusu var (2026-10-21, `regex` crate'i yalnızca `pdftouch-pdfium`'da; `PdfiumViewer::find_regex` sayfa metnini karakter karakter okuyup eşler, harf büyüklüğü yok sayılır); büyük/küçük harf ve "tam sözcük" seçenekleri yok (`PdfSearchOptions` hazır); (5) araç çubuğunda "Page: [ ] / n" kutusu
yalnızca durum çubuğunda; (6) Find/Edit ikonu yok (`text_edit` yeniden kullanıldı), kullanıcı ikon koyarsa `Action::icon`.

**Python'a taşındı (2026-10-21, kullanıcı isteğiyle; Python deposunda commit edilmedi):** `main_window.py` — `DocTabBar` sekme şeridi (menü satırı yerine ayrı araç çubuğu satırı; PDF/resim ikonu, kirli belge noktası, × ve orta tık), `edit_mode` + `set_edit_mode` (F2, yeşil/amber mod düğmesi, View araç çubuğu, `edit_only` komutları gri, özellik paneli yalnızca Edit'te), `PageView.read_only`. Pencere kipi `run()`'da View'a alınır, çıplak `MainWindow` Edit'tedir. Arama (Find) taşınmadı. 134 Python testi geçiyor.

**PDF görüntüleyici olarak kayıt (2026-10-21):** Settings > "PDF viewer": `shellreg::register_viewer` (HKCU: ProgID, Applications, Capabilities,
RegisteredApplications) programı Windows "Varsayılan uygulamalar"da listeler; varsayılan seçimini Windows yalnızca kullanıcıya bırakır, bu yüzden
"Open Windows Default apps" düğmesi `ms-settings:defaultapps`'i açar. Gerçek kayıt defterine elle denenmedi (testler bellek içi). Kalan: Explorer'da
birden çok dosya seçince tek pencerede açılması (tek örnek / adlandırılmış boru) yok; her dosya ayrı süreç açar. Pencereye sürüklenen çoklu dosya zaten aynı pencerede açılır.

Ek: dizi indeksi ile girdiye bağlı erişim denetlenmedi (çökmeme kuralı); `Derle.bat`'taki "Çökmeme denetimi" yalnızca
`unwrap/expect/panic/unreachable` yakalar. Pencereyle elle denenmeyenler yukarıdaki "gözle denenmedi" kalemlerinde.

## Dosya düzeni

```
Derle.bat                       fmt + clippy + test + release; exe gelince kısayolları yeniler
Cargo.toml / Cargo.lock         workspace (edition 2024, resolver 3), lock commit edilir
AGENTS.md                       kurallar, öncelik, katmanlar, 7 değişmez (tek talimat kaynağı)
.claude/CLAUDE.md               yalnızca AGENTS.md'yi içe aktarır
docs/DURUM.md                   bu dosya: durum + açık kalemler + bilinen sapmalar
docs/RUST_GECIS.md              kalan aşamaların şartnamesi (B0/4–B8)
docs/avare.md                   paralel agent'lara verilebilecek küçük işler
tools/                          Python ile karşılaştırma betikleri (bkz. tools/README.md)
vendor/                         pdfium.dll + lisans metinleri (git dışı, elle konur)
crates/pdftouch-core/           (sıfır bağımlılık)
  src/lexer.rs                  bayt aralıklı tokenizasyon + serileştirme
  src/kinds.rs                  Kind enum'u (ayrımcıları FPDF_PAGEOBJ_* değerleri)
  src/matrix.rs                 Matrix / Decomposed
  src/fonts.rs                  FontInfo: sorgular + font sözlüğünden kurma, ToUnicode CMap
  src/encodings.rs              cp1252 / mac_roman tabloları, /Differences glif adları
  src/interpreter.rs            Operator / Paint / GState / PageObject + Resources trait'i
  src/editor.rs                 PageEditor, TextEdit, PathStyle, Rgb, PageModel trait'i
  src/objinfo.rs                ImageInfo / base_size / opacity, DictResources
  src/truetype.rs               TTF/TTC okuma, scan_file/scan_folder, Type0Embedding
  src/insert.rs                 yeni metin/görüntü/çizgi/dikdörtgen, Placement/Point
  src/clipboard.rs              kopyala/yapıştır: snippet, Clip, rewrite, to_front/to_back
  src/pagerange.rs              parse_page_range, PageSize, Anchor, InfoField
  src/imagefile.rs              JPEG başlığı (boyut, çözünürlük, EXIF yönü), `oriented` yerleştirme
  (pdftouch-pdf/src/clip.rs      kopyanın küçük PDF olarak yazılıp okunması — pano biçimi)
  (pdftouch-pdf/src/image.rs     PNG/JPEG/DIB → görüntü XObject'i, `PdfFile::embed_image`)
  examples/dump_*.rs            karşılaştırma dökümcüleri
  tests/*.rs                    testlerin çoğu
crates/pdftouch-pdf/            lopdf üzerine nesne modeli (convert, workspace, page, pages, file, embed)
crates/pdftouch-doc/            belge katmanı: geri alma, sayfa işlemleri, sürüm sayaçları
crates/pdftouch-pdfium/         render: PDFium, Viewer trait'inin arkası (B0/4)
crates/pdftouch-print/          Qt'siz yazdırma yerleşimi — B6'nın yarısı
crates/pdftouch-settings/       tipli ayar anahtarları, Python'daki saklanan adlar
crates/pdftouch-app/            arayüz (B1–B7): action, menu, shell (+tools, objects, pages, clip, props, printing), render, view, theme,
                                pageview, panels, thumbs, store, dialogs, colour, sysclip, keys, shellreg, winprint, printjob,
                                printdialog, app; ikili: pdftouch
assets/icons/                   FatCow atıf metni; ikon dosyaları kullanıcı onayıyla gelir
```

## Ne kadarı kaldı

Python tarafında program kodu ~8.075 satır (çekirdek 2.121 + arayüz 5.944 + giriş 10).

| Alan | Durum |
|---|---|
| Çekirdek (`core/`, 2.121 satır) | **%96 bitti** — yalnızca `imagedoc.py` (92 satır: görüntü dosyasını belge gibi açmak) yok |
| Belge katmanı (`ui/document.py`) | **bitti** — Qt'siz yarısı `pdftouch-doc`, PDFium yarısı `pdftouch-pdfium` |
| Yazdırma (`ui/printing.py`, `winprint.py`, `print_dialog.py`, ~980 satır) | **bitti** — B6 |
| Ayarlar (`ui/settings.py`, 88 satır) | **bitti** — adlar `pdftouch-settings`, depolama `store.rs` |
| Arayüz kabuğu (`main_window.py`'nin menü/eylem/çoklu belge yarısı) | **bitti** — B1 (`pdftouch-app`) |
| Sayfa görünümü (`ui/page_view.py`, 741 satır) | **bitti** — B2 (sürekli kaydırma hariç) |
| Arayüzün geri kalanı (`ui/`, ~4.200 satır) | düzenleme akışı, diyaloglar, pano **bitti** (B4, B7); paneller **bitti** (B3); yazdırma **bitti** (B6); paketleme **bitti** (B8) |
| **Toplam** | kabaca **%70** (tahmin) |

Satır sayısı yanıltıcı olabilir: çekirdek işin **zor** kısmıydı (içerik akışı cerrahisi,
font gömme, 7 değişmez), arayüz hacimli ama daha düz bir iş.

## Maliyet (geçişin ölçümü — her aşama sonunda güncelle)

Projenin amacı bir de Python → Rust maliyetini görmek. Rust satırları **boş satır ve
belge yorumu dahil**, `src/` içindeki `#[cfg(test)]` blokları dahil (`missing_docs`
uyarısı yorumu çoğaltır); bu yüzden Python ile satır satıra karşılaştırma kaba bir
göstergedir. Ölçüm 2026-10-21, B6 sonrası (hepsi yeniden sayıldı).

| Crate (katman) | `src/` | `tests/` | Python karşılığı |
|---|---:|---:|---|
| `pdftouch-core` (L0) | 7.239 | 4.495 | çekirdek ~2.121 |
| `pdftouch-print`, `-settings` (L0) | 560 | 370 | `printing.py` + `settings.py` ~286 |
| `pdftouch-pdf` (L1) | 2.831 | 1.971 | pikepdf'in yaptığı işin yerini alan nesne modeli (Python'da yok) |
| `pdftouch-doc` (L2) | 710 | 825 | `document.py` |
| `pdftouch-pdfium` (L3) | 455 | 378 | `document.py`'nin PDFium yarısı |
| `pdftouch-app` (L4) | 11.893 | 4.059 | `main_window.py` + `page_view.py` (+ ~4.200 satır arayüz henüz yok) |
| **Toplam** | **23.688** | **12.098** | Python ~8.075 satır program |

Dağıtım boyutu: Rust `pdftouch.exe` ~9,2 MB + `pdfium.dll` ~7,3 MB (≈15 MB);
Python `dist/PDFTouch` ~152 MB (PyInstaller, Qt dahil). Çözümleme 3,2×, düzenleme 9,1×
hızlı (A5). **Gözlem:** Rust'ta çekirdek ucuz ve doğrulanabilir çıktı, pahalı kalem
arayüz (egui'de her şey elle kurulur: ikon, tema, tuval, diyalog). B4+B7 (üç ekleme aracı,
nesne düzenleme, yedi sayfa penceresi, pano) app'e ~2.700 satır, 1.200 test satırı ekledi;
B3 (iki panel) ~1.050 satır `src/` + ~420 satır test; B6 (yazdırma) ~1.500 satır `src/` + ~460 satır test —
GDI sarmalayıcısı küçük, asıl yük form ve önizleme.

**Slint geçişi (2026-10-24, S5 sonu + yakınlık):** release `pdftouch-slint.exe` ~26,3 MB (S2'de ~22,1), release derlemesi 4 dk 45 sn.

- Slint görsel yakınlık (Python ölçütlü): `docs/SLINT_YAKINLIK.md` — başlık çubuğu/menü/ikon/Alt+harf/koordinat/Continuous kutusu bitti; S6 yarı (sürükle-bırak, arama odağı).

**Slint geçişi (2026-10-23, S2 yarı):** release `pdftouch-slint.exe` ~22,1 MB (egui `pdftouch.exe` ~12,7 MB;
ikisi aynı yapıda); `app` crate'inin release derlemesi (bağımlılıklar hazırken) ~234 sn.

## Açık kalemler

- ~~Görünüm cilası~~ **kapandı (2026-10-20):** `theme.rs` (renk tablosu + ölçüler, açık/koyu,
  View > Theme komutları), üst menüde hover ile geçiş, çerçevesiz düz araç çubuğu düğmeleri.
  Koyu temada FatCow ikonlarının koyu çizgileri kayboluyordu; ikonun arkasına plaka koymak
  "renkli kutu" şikâyetini geri getireceği için **ikon pikselleri beyaza doğru %55
  açılıyor** (`Pixels::lifted`). Gömülü egui fontu Türkçe harfleri ve menü işaretlerini
  taşıyor (testle kontrol edildi); `✓` yoktu, onay işareti `✔` oldu. Tema tercihi henüz
  kalıcı değil (B5). Pencere kenarındaki başlık çubuğu işletim sisteminin, koyu olmaz.
- **İkonlar (2026-10-20, kullanıcı onayıyla Python sürümünden kopyalandı):** 41 FatCow
  ikonu 16 ve 24 px olarak `assets/icons/`'ta; `icons_data.rs` onları `include_bytes!`
  ile programa gömüyor, `icons.rs` `png` ile çözüyor (`png 0.18` zaten kilit
  dosyasındaydı). Araç çubuğu 24 px, menüler 16 px ikon çiziyor; ikonu olmayan komut
  (`Action::icon() == None`) metin kalıyor. Yeni ikon eklenirse `icons_data.rs` listesi
  yenilenir; bir test her komutun ikonunun iki boyutta da var olduğunu kontrol ediyor.
- ~~Çökmeme borcu~~ **kapandı (2026-10-21):** üretim kodunda `unwrap/expect/panic/unreachable` kalmadı; `Derle.bat` "Çökmeme denetimi" adımı (clippy, `--lib --bins`) bunu zorlar. Dizi indeksi ile girdiye bağlı erişim ayrıca denetlenmedi.
- **Resim belgesi (2026-10-21, büyük kısmı bitti):** PNG/JPEG dosyası Open/sürükle-bırak/komut satırıyla tek
  sayfalık belge olarak açılır (`shell/imagedoc.rs`; sayfa = piksel × 72 / dpi, belge temiz), özellikler
  panelinde "Image file" grubu, sayfa ekle/sil/taşı/yerleşim komutları kapalı, Save As PNG (sayfa görüntüsü
  resim dpi'ında) ya da PDF. Açık düzenlenebilir PDF'e bırakılan resim sayfaya eklenir. **Kalan:** bkz.
  "Devir planı" (Print'te "As in the file dpi" seçeneği, JPEG yazma, Explorer'a resim uzantıları, çok
  kareli resim, BMP/GIF/TIFF/WebP/CMYK-JPEG, resim nesnesini piksel olarak panoya koymak).

- **B7 kalanı:** `shellreg.rs` (Explorer "Edit with PDF Touch+", HKCU, `reg.exe` ile) hazır ve
  sahte kayıtla testli ama **menüde yok** — Python'da Settings penceresindeki onay kutusu;
  B5 ile gelir. Ctrl+V `egui-winit`'in tuşu hiç bildirmemesi yüzünden `keys.rs`'te Windows'tan
  tuş durumu okunarak yakalanıyor (Ctrl+C/X olay olarak geliyor).
- **Gözle bulunan hata (2026-10-20, düzeltildi):** sayfa bitmap'inde kırmızı ile mavi yer
  değiştirmişti (B2'den beri). `pdfium-render` zaten R-G-B veriyor (`FPDF_REVERSE_BYTE_ORDER`
  varsayılan açık), `pageview.rs` bir de B-G-R sanıp çeviriyordu. `pdftouch-pdfium/tests/
  viewer.rs` artık mavi bir sayfanın pikselinin `0,0,255` olduğunu sınıyor. Pencere
  görüntüsü yalnızca uygulamanın penceresinden (`PrintWindow`) alındı.
- **B4 gözle denenmedi:** Add Text, Edit Object, renk ve sayfa pencereleri ile sağ tık
  menüsü yalnızca davranış testleriyle sınandı (pencereli ilk çalıştırmada göze bakılmalı).
- **Şifreli dosya (2026-10-21, kapandı):** Open ve Import Page(s) kilitli dosyada parola penceresi açar
  (`password.rs`; yanlış parola tekrar sorar). `PdfFile::open_with_password` lopdf'un sessizce
  çözülmemiş içerikle açmasını `FileError::Locked` ile yakalar — önceden şifreli PDF bozuk açılıyordu.
  Kaydedilen kopya Python (pikepdf) gibi şifresizdir. Pencere elle denenmedi (testler kabuk düzeyinde).
- **Python'daki ama Rust'ta olmayan (bilinçli, küçük):** Add Text'te
  panodan gelen metnin "görünür alanın ortasına" konması (şimdi sayfanın sol üst köşesi).
- ~~B5 ayarların depolaması~~ bitti (aşağıda, "B5 bitti"). Eskisi:   `pdftouch-settings` yalnızca anahtar adlarını ve tiplerini tutuyor.
- ~~B6~~ **bitti** (yukarıda "B6 bitti"). Gözle yalnızca Print penceresi denendi (Microsoft Print to PDF seçili);
  Properties (sürücü penceresi), önizlemede sürükleme ve gerçek kâğıt yazıcıya basma elle denenmedi —
  testler yalnızca dosyaya basar.
- ~~B8~~ **bitti (exe ikonu 2026-10-21 eklendi):** dağıtım `target\dist\PDFTouch\` (taşınabilir, kurulum yok). **Kalan:** exe'ye gömülü uygulama ikonu yok (kısayol varsayılan ikonu gösterir) — `.ico` + kaynak derleyici crate'i (`winres` vb.) gerekir, yeni bağımlılık kullanıcı kararıdır.

Çekirdekte henüz karşılığı olmayan tek şey `imagedoc.py` (B0/2b). `PageModel` ve
`Resources` trait'lerinin **her kalemi** B0/1–B0/3'te gerçek uygulamasına kavuştu.

## Python testlerinin Rust karşılıkları

Python testlerinin gerçek konumu `src/tests/`. Satır sayıları Python dosyalarından.

| Python testi | Satır | Rust karşılığı / bağlı aşama |
|---|---:|---|
| `test_clipboard.py` | 216 | `pdftouch-core/tests/clipboard.rs` |
| `test_image.py` | 186 | kısmi — `pdftouch-core/tests/imagefile.rs`, `pdftouch-pdf/tests/image.rs`, `pdftouch-app/tests/images.rs` (PNG/JPEG/DIB; Pillow karşılaştırması yok) |
| `test_insert.py` | 197 | `pdftouch-core/tests/insert.rs`, `tests/truetype.rs` |
| `test_lexer.py` | 51 | `pdftouch-core/tests/lexer.rs`, `tests/interpreter.rs` |
| `test_overlay.py` | 115 | `pdftouch-pdfium/tests/viewer.rs` |
| `test_pages.py` | 192 | `pdftouch-doc/tests/document.rs` + `tests/pagerange.rs` |
| `test_printing.py` | 253 | `pdftouch-print/tests/printing.rs` + `pdftouch-app/tests/printing.rs` (yazıcı dosyaya basılır) |
| `test_shell_integration.py` | 117 | yok — B8 (Windows kabuk/kayıt defteri) |
| `test_surgical.py` | 239 | `tests/editor.rs`, `tests/interpreter.rs` + `pdftouch-pdfium/tests/viewer.rs` (PDFium sırası) |
| `test_text_edit.py` | 104 | `pdftouch-core/tests/editor.rs` |
| `test_ui.py` | 1027 | **Rust karşılığı olmayacak** — şartname gereği |

## Bilinen sapmalar (bilinçli, test edilmiş)

1. **`i64`'ü aşan tamsayı** Python'da tam korunur, Rust'ta `f64`'e düşer. PDF'te
   tamsayılar 32 bit olduğu için böyle bir akış zaten geçersiz.
2. **Eğik çizgisi düşmüş sözlük değeri** (`<< /CS RGB >>`): Python'un `serialize`'ı
   `TypeError` ile çöküyor, Rust bunu ad olarak okuyup `/RGB` diye yazıyor.
   (Python tarafındaki hata raporlandı, bkz. aşağısı.)
3. **`PageObject` fontun kendisine referans tutmuyor**; font kaynak adından
   (`state.font`) yeniden sorulur. Davranış aynı, sahiplik daha basit.
4. **32 bitten geniş karakter kodu** (`/ToUnicode` içinde `<1000000000>`): Python
   haritasında tutar (oraya hiçbir gösterme işlemi ulaşamaz), Rust fontu hiç yüklemez.
   Yasal bir CMap'te kod en çok 4 bayt olduğu için böyle bir CMap zaten geçersiz.
   `karsilastir_fontlar.py` bunu bilinen sapma olarak ayrı sayar (42 vaka).
5. **`objinfo`'da sayı beklenen yerde sayı olmayan değer**: `/Width`, `/Height`,
   `/BitsPerComponent` için Python `int()` ile, `/ca`, `/CA` için `float()` ile
   `TypeError` atıp çöker. Rust bir görüntüleyicinin yaptığını yapar: ilk üçünü 0 sayar,
   son ikisini atlayıp önceki değeri korur. Yalnızca bozuk dosyalarda görülür;
   karşılaştırma derlemine konmadı.
6. **`/ColorSpace` ya da `/Filter`'da ad/tamsayı olmayan değer** (gerçek dosyada
   görülmez): Python `str()`'ini basar, Rust PDF sözdizimi olarak yazar — `true` ↔
   `True`, `(x)` ↔ `x`. Derlemde ad, ad dizisi ve tamsayı var; gerisi konmadı.
7. **`/ToUnicode` üretiminde tek başına vekil karakter** (bir cmap `0xD800`'ü bir glife
   eşlerse): Python `chr(cp).encode('utf-16-be')` ile `UnicodeEncodeError` atıp çöker,
   Rust o girdiyi atlar. Geçerli bir fontta vekil aralığı eşlenmez.
8. **Dosya düzeyinde bayt birebirlik B0'dan sonra yoktur** (yapısal, kabul edilmeli).
   Python pikepdf ile, Rust `lopdf` ile yazıyor; iki yazıcının nesne sırası, xref biçimi
   ve sıkıştırma kararları farklıdır. Bayt birebirlik **içerik akışında** korunuyor —
   onu zaten çekirdek cerrahi olarak üretiyor ve B0 yalnızca taşıyor. B0'ın güvenlik ağı
   bu yüzden "aç → kaydet → yeniden aç" turunda **içerik akışlarının ve nesne
   sayısının** değişmemesi; dosya hash'i değil (`objects.rs` iki testle bunu tutuyor).
9. **`lopdf` gerçel sayıyı `f32` tutar.** Nesne modelindeki sayılar (sayfa kutuları,
   `/BBox`, görüntü ölçüleri) bu hassasiyete iner. Genişletme en kısa ondalık gösterim
   üzerinden yapılıyor, yani dosyadaki `419.53` yine `419.53` okunuyor; 7 anlamlı
   haneden uzun bir sayı (`419.527559055`) kısalır. İçerik akışı sayıları **buradan
   geçmez** (editör baytla çalışır), 3 pt'nin yüz binde biri görsel fark yaratmaz.
   Tam sayı olan değer tam sayı olarak yazılır (`0`, `0.0` değil).
10. **Sıkıştırma bombası sınırı** (`MAX_STREAM`, 512 MiB): Python'da sınır yok, Rust
    hem dosya açılırken (nesne/xref akışları) hem içerik akışı okunurken sınır koyuyor.
    Gerçek bir belgenin çok üstünde; bu, Rust'ın bilinçli olarak **daha katı** olduğu
    tek yer.
11. **Sayfanın `/Font` kovasındaki dolaysız font sözlüğü** (indirekt olmayan): Python
    onu da kendi gömüsü sayıp yeniden kullanır, Rust atlar ve yeni bir gömü yazar. Kaynak
    tutamacı nesne numarasıdır (6. değişmez: `Copy` olmak zorunda), dolaysız bir sözlüğün
    numarası yoktur. Zararı gömünün bir kez daha yazılması; testle korunuyor.
12. **Birbirinin bayt birebir kopyası olan iki sayfanın yerini değiştirmek**: "hiçbir şey
    değişmedi" sınavı iki tarafta da kaydedilen dosya baytlarının karşılaştırılmasıdır,
    ama yazıcılar farklı. qpdf nesneleri sayfa sırasına göre yeniden numaralandırdığı
    için aynı iki sayfanın yeri değişince dosya aynı kalır (Python adım kaydetmez),
    `lopdf`'te kalmaz (Rust adım kaydeder). Kuralın kendisi aynı; yalnızca tam kopya
    sayfalarda görülür. `karsilastir_belge.py` bunu bilinen sapma olarak ayrı sayar.
13. **Boşluk kümesi farkı** (çok küçük, `parse_page_range`): Python'un `str.strip()`'i
    U+001C–U+001F'i boşluk sayıp kırpar, Rust'ın `trim`'i (Unicode White_Space) saymaz;
    o yüzden bu dört karakterle başlayan bir aralık Python'da çözülür, Rust'ta "Invalid
    page range" olur. Arayüzden böyle bir dizge gelmez. Unicode **rakamlar** (`'١٢'`)
    AV-7'de düzeltildi: `pagerange.rs` artık Python `int()`'in kabul ettiği 76 ondalık
    rakam tabanını da çözüyor (Unicode 16.0 ile tüm kod noktalarında karşılaştırıldı).

## A5'ten sonra düzeltilecek (şimdi bilinçli olarak Python'la aynı bırakıldı)

Bunlar Python'da da var; şimdi düzeltilse bayt birebir karşılaştırma bozulur ve
geçişin güvenlik ağı kaybolur. **İkisinde birlikte** düzeltilmeli:

- **`Name::to_pdf()` kaçış yapmıyor:** `/A#20B` okunup `Name("A B")` olur, geri
  yazılınca `/A B` — yani iki belirteç. Adında boşluk/sınırlayıcı/`#` olan bir kaynak
  adı yeniden yazılırsa içerik akışı bozulur.
- **`cm`/`Tm` eksik işlenenle kısmi matris kuruyor:** `1 2 3 cm` →
  `Matrix(1,2,3,1,0,0)`; bir görüntüleyici bozuk `cm`'i yok sayar. Yedi işlenende ise
  talimat atlanıyor, yani davranış tutarsız.
- **`fmt_num` çok küçük sayıları sıfıra yuvarlıyor** (`1e-9` → `0`): sıfır olmayan ama
  çok küçük bir matris ölçeği tekil matrise dönüşüp nesneyi yok edebilir.
- **TJ dizisinde `true` sayı sayılıyor** (Python'da `isinstance(True, int)`). Zararsız.
- **Bozuk bir `/W` ya da `bfrange` aralığı programı kilitleyebilir:** `[0 4000000000 500]`
  ya da `<0000> <ffffffff> <0041>` dört milyar kayıt üretmeye kalkar. İkisi de aynı
  şekilde davranıyor; sınır koymak ikisine birlikte eklenmeli.
- **Adı ad olmayan `/BaseFont`** (`/BaseFont (Arial)`): Python `str()` alıp ilk karakteri
  atıyor (`rial`), Rust adsız sayıyor. Yalnızca bozuk dosyalarda görülür.

## Python sürümünde bulunanlar

Kullanıcının isteğiyle Python projesine **tek bir dosya** eklendi (başka hiçbir şeye
dokunulmadı, commit edilmedi):
`C:\DEPO-1\FIXED\pl\Phyton\PDFTouch\src\docs\RUST_GECISINDE_BULUNANLAR.md`

İçinde 5 doğrulanmış hata (serialize çökmesi, ad kaçışı, `tokenize`'ın
`ContentSyntaxError` dışında hata fırlatması, sıfır yazı tipi boyutunda
`ZeroDivisionError`, `fmt_num` yuvarlama uçurumu), 3 belirsiz davranış ve küçük notlar
var; her biri tek satırlık yeniden üretme komutuyla.

## Nasıl doğrulanır

```
Derle.bat                                     (fmt + clippy -D warnings + test + release + programı açar)
python tools\karsilastir_lexer.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_yorumlayici.py %TEMP%\pdftouch-dogrulama
python tools\karsilastir_editor.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_fontlar.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_objinfo.py     %TEMP%\pdftouch-dogrulama
python tools\karsilastir_truetype.py    %TEMP%\pdftouch-dogrulama
python tools\karsilastir_insert.py      %TEMP%\pdftouch-dogrulama
python tools\karsilastir_clipboard.py   %TEMP%\pdftouch-dogrulama
python tools\karsilastir_gomme.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_belge.py       %TEMP%\pdftouch-dogrulama
python tools\karsilastir_render.py      %TEMP%\pdftouch-dogrulama
```
Her biri `FARK YOK` demeli; `lexer`, `fontlar`, `gomme` ve `belge` ek olarak
"bilinen sapma" satırı basar (2 / 1050 / 6 / 10 satır) ve `GERCEK FARK YOK` ile biter.
`cargo` PATH'te değilse: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
